// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The native rows' and frames' places in the solve
//! (decisions/routing.md, "A gap between native rows is pinned,
//! ..." and "Frames side by side are placed in the one solve, ..."): what
//! moves with each row and frame (`anchored`, `shape_frames`) and the rows
//! whose offsets the solve decides (`free_rows`), which the reading reads;
//! the relations of the rows' gaps and of frames side by side in the
//! discovery problem (`discovered`), and the rows' span, which the
//! single-cut pass reads, its ties and what joins the solve after the
//! discovery (`rows_in_solve`, `later`): the statements' bounds on the
//! gaps, the rules between frames' shapes and the steps of the latch-up
//! limits; the gaps that a decide pass decided (`gaps_at`,
//! `frame_gaps_at`); what moves with the rows that a drawing request places
//! again (`moved_again`); and the gaps where a drawing stands the rows,
//! each with its statement, which a drawing reports (`gaps_taken`). Its
//! mappings keep their order of insertion (`exact::Ordered`), so that
//! nothing that iterates them depends on a hash's order (decisions.md,
//! "Results are reproducible, ...").

use constraints::{Chooses, Constraints};
use std::collections::{BTreeMap, BTreeSet};

use exact::{Ordered, floor_div_wide};
use geometry::Rect;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::Graph;
use least_gaps::held_alike;
use lowered_rows::{Object, Rows};
use metric::Solver;
use placed::facing::{self as rows_facing, Facing};
use placed::{Gap, Reach};
use placing::{Wide, um};
use results::{FrameGapTaken, GapTaken};
use shapes::Shape;
use tech::{LeastRows, Tech};

/// Why the rows' relations couldn't be stated: the Constraints' failure,
/// a refusal of the request among them (`metric::Error::Refused`, a
/// LayoutError, in its words); or the rules'.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    Metric(metric::Error),
    Rules(tech::Error),
}

impl From<metric::Error> for Error {
    fn from(error: metric::Error) -> Error {
        Error::Metric(error)
    }
}

impl From<tech::Error> for Error {
    fn from(error: tech::Error) -> Error {
        Error::Rules(error)
    }
}

/// The request's refusal, in its words (a LayoutError).
fn refused(text: String) -> Error {
    Error::Metric(metric::Error::Refused(text))
}

/// What moves with each of the native rows (`anchored`): the variable of
/// each row's offset (`$row.<name>`) with the offset, and where frames
/// stand side by side, of each frame's across (`$frame.<name>`) with its;
/// the variable of the row of each of the graph's pins, by its node, and
/// of each object, by name; and the variable of the frame of each, where
/// frames stand side by side.
#[derive(Clone, Debug, Default)]
pub struct Anchored {
    pub rows_at: Ordered<String, i64>,
    pub pin_rows: Ordered<String, String>,
    pub object_rows: Ordered<String, String>,
    pub pin_frames: Ordered<String, String>,
    pub object_frames: Ordered<String, String>,
}

/// What moves with each of the `placed` native rows (`anchored`); nothing
/// where the rows aren't native. Others stay where they are.
pub fn anchored(
    placed: Option<&Rows>,
    graph: &Graph,
    pins: &Ordered<String, Shape>,
    objects: &Ordered<String, Object>,
) -> Anchored {
    let mut found = Anchored::default();
    let Some(placed) = placed else {
        return found;
    };
    for r in &placed.rows {
        found.rows_at.insert(format!("$row.{}", r.name), r.offset);
    }
    for f in &placed.frames {
        found.rows_at.insert(format!("$frame.{}", f.name), f.offset);
    }
    let frame_of = frame_of(placed);
    let mut windows = Ordered::new();
    for (name, shape) in placed.pins.iter() {
        windows.insert(name.clone(), shape.rect);
    }
    for n in &graph.nodes {
        let Some(Kind::Pin(pin)) = &n.kind else {
            continue;
        };
        let Some(terminal) = pins.get(&pin.source) else {
            continue;
        };
        if let Some(row) = row_of(placed, &pin.source, &terminal.rect, &windows) {
            found
                .pin_rows
                .insert(pin.name.clone(), format!("$row.{row}"));
            if let Some(frame) = frame_of.get(row) {
                found.pin_frames.insert(pin.name.clone(), frame.clone());
            }
        }
    }
    let mut bounds = Ordered::new();
    for (name, o) in placed.objects.iter() {
        bounds.insert(name.clone(), o.rect);
    }
    for (name, o) in objects.iter() {
        if let Some(row) = row_of(placed, name, &o.rect, &bounds) {
            found
                .object_rows
                .insert(name.clone(), format!("$row.{row}"));
            if let Some(frame) = frame_of.get(row) {
                found.object_frames.insert(name.clone(), frame.clone());
            }
        }
    }
    found
}

/// The variable of each row's frame's offset across (`$frame.<name>`), by
/// the row's name, where frames stand side by side; else none.
fn frame_of(placed: &Rows) -> Ordered<String, String> {
    let mut found = Ordered::new();
    if !placed.frames.is_empty() {
        for r in &placed.rows {
            found.insert(r.name.clone(), format!("$frame.{}", r.frame));
        }
    }
    found
}

/// The variable of the frame of each of the rows' shapes, where frames
/// stand side by side (`shape_frames`). Panics where a shape's owner is no
/// row, which the request's decoding refuses.
pub fn shape_frames(placed: Option<&Rows>) -> Ordered<Shape, String> {
    let mut found = Ordered::new();
    let Some(placed) = placed.filter(|p| !p.frames.is_empty()) else {
        return found;
    };
    let frame_of = frame_of(placed);
    for (s, r) in placed.owners.iter() {
        let frame = frame_of.get(r).expect("an owner's row");
        found.insert(s.clone(), frame.clone());
    }
    found
}

/// The row that a pin's window or an object's bound moves with: `placed`'s
/// own, as placed there (`own`, by name); or a window or a bound of the
/// routing's own that lies within one row's envelope across the rows, and
/// where frames stand side by side, across them too.
fn row_of<'a>(
    placed: &'a Rows,
    name: &str,
    rect: &Rect,
    own: &Ordered<String, Rect>,
) -> Option<&'a str> {
    if own.get(name) == Some(rect)
        && let Some(row) = placed.anchors.get(name)
    {
        return Some(row);
    }
    let within: Vec<&str> = placed
        .rows
        .iter()
        .filter(|r| {
            r.envelope.y0 <= rect.y0
                && rect.y1 <= r.envelope.y1
                && (placed.frames.is_empty()
                    || (r.envelope.x0 <= rect.x0 && rect.x1 <= r.envelope.x1))
        })
        .map(|r| r.name.as_str())
        .collect();
    match within[..] {
        [row] => Some(row),
        _ => None,
    }
}

/// The native rows' offsets' variables, top to bottom, and where frames
/// stand side by side the frames' across, and of them those that the solve
/// decides with `free_gaps` (`free_rows`): every row's but the bottom
/// one's, which stays where it is, or with frames, as placing them again
/// keeps them; none where the rows aren't native or are one. With
/// `free_gaps`, refused where two rows, or two frames, are of one name, and
/// with frames where the first frame holds no row, whose bottom row would
/// stay where it is, or a frame's rows don't stand together.
pub fn free_rows(
    placed: Option<&Rows>,
    free_gaps: bool,
) -> Result<(Vec<String>, Vec<String>), String> {
    let Some(placed) = placed.filter(|p| p.rows.len() >= 2) else {
        return Ok((Vec::new(), Vec::new()));
    };
    if free_gaps {
        // The solve moves each row by its offset's variable, which the row's
        // name names ($row.<name>), and each frame across by its own
        // ($frame.<name>): two of one name would be one variable, which can't
        // stand in two places, a gap between them relating it to itself. A
        // request may name two rows alike (decisions/routing.md, "The
        // lowering's requests and its results, ..."), which a pass that moves
        // no row reads alike, each where it stands.
        if let Some(name) = repeated(placed.rows.iter().map(|r| r.name.as_str())) {
            return Err(format!(
                "row {name} comes twice, where the solve moves each row by its name"
            ));
        }
        if let Some(name) = repeated(placed.frames.iter().map(|f| f.name.as_str())) {
            return Err(format!(
                "frame {name} comes twice, where the solve moves each frame across by its name"
            ));
        }
    }
    let names: Vec<String> = placed
        .rows
        .iter()
        .map(|r| format!("$row.{}", r.name))
        .collect();
    if !placed.frames.is_empty() {
        return frames_free(placed, names, free_gaps);
    }
    let free = if free_gaps {
        names[..names.len() - 1].to_vec()
    } else {
        Vec::new()
    };
    Ok((names, free))
}

/// The first of `names` that comes again, at its second coming.
fn repeated<'a>(names: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let mut seen = std::collections::HashSet::new();
    names.into_iter().find(|n| !seen.insert(*n))
}

/// The first row of `rows`, top to bottom, that stands apart from the row
/// of its frame nearest above it, another frame's row between them
/// (`apart`): that row's place and its own, in `rows`; none where each
/// frame's rows stand together, in any order of the frames.
fn apart(rows: &[lowered_rows::Row]) -> Option<(usize, usize)> {
    let mut last: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for (i, r) in rows.iter().enumerate() {
        if let Some(&above) = last.get(r.frame.as_str())
            && above + 1 != i
        {
            return Some((above, i));
        }
        last.insert(r.frame.as_str(), i);
    }
    None
}

/// `free_rows` of frames side by side: the rows' offsets' variables, top to
/// bottom, then the frames' across, left to right, and of them, where
/// `free`, each but the first frame's bottom row's and the first frame's,
/// which stay where they are, as placing the frames again keeps them.
/// Refused, where `free`, where the first frame holds no row, and then
/// where a frame's rows don't stand together (`apart`).
fn frames_free(
    placed: &Rows,
    names: Vec<String>,
    free: bool,
) -> Result<(Vec<String>, Vec<String>), String> {
    let across: Vec<String> = placed
        .frames
        .iter()
        .map(|f| format!("$frame.{}", f.name))
        .collect();
    let every: Vec<String> = names.iter().chain(&across).cloned().collect();
    if !free {
        return Ok((every, Vec::new()));
    }
    let first = &placed.frames[0].name;
    let Some(bottom) = placed.rows.iter().rposition(|r| &r.frame == first) else {
        return Err(format!(
            "frame {first} holds no row, where the first frame's bottom row stays where it \
             stands as the rows are placed again"
        ));
    };
    // The rows stand frame by frame (placed.proto's `Rows.rows`): the
    // solve moves each frame's rows as a stack, which the frames' span
    // takes from the frame's top row to its bottom one, each two rows of it
    // a gap (`frames_span`), but whose gaps, which `least` and `stated`
    // list, pair only neighbours of one frame (`Rows::adjacent`). A frame's
    // rows that another's stand between would leave a row that no gap ties
    // to the rest of its frame, which the solve moves as far as its box and
    // a room's solve can't place. A pass that moves no row, as a drawing's,
    // reads each frame's rows where they stand.
    if let Some((above, below)) = apart(&placed.rows) {
        let rows = &placed.rows;
        let between = &rows[above + 1];
        return Err(format!(
            "frame {}'s rows {} and {} stand apart, row {} of frame {} between them, where the \
             solve moves each frame's rows as a stack, whose gaps pair neighbours of one frame",
            rows[below].frame, rows[above].name, rows[below].name, between.name, between.frame
        ));
    }
    let free = names
        .iter()
        .enumerate()
        .filter(|&(i, _)| i != bottom)
        .map(|(_, n)| n.clone())
        .chain(across[1..].iter().cloned())
        .collect();
    Ok((every, free))
}

/// `distance` rounded up to a multiple of `grid`: its negation floored,
/// then negated (`floor_div_wide`), which rounds alike on both sides of 0,
/// as a distance between two offsets may be below 0.
fn ceiling(distance: i128, grid: i128) -> i128 {
    -floor_div_wide(-distance, grid) * grid
}

/// The rows of `placed`, by their offsets' variables `names`, whose offsets
/// the solve decides: the first of `names`, one for each of `placed`'s
/// rows.
fn row_names<'a>(placed: &Rows, names: &'a [String]) -> &'a [String] {
    &names[..placed.rows.len()]
}

/// The relations of the native rows whose offsets the solve decides, in
/// the discovery problem (`discovered`), which the keep-off reads, as the
/// orders' candidates and the arrays' selection do: a stack's gaps, or each
/// frame's, at least their least (`gap_rows`), and frames side by side
/// related as `frame_rows` relates them; none where the solve decides no
/// row's offset (`placed` None). Refused where a bound beyond a neighbour is
/// given and the rows as placed don't hold every least, floor and bound
/// (`Rows::held_as_placed`), a fault of Ledare's.
pub fn discovered<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    placed: Option<&Rows>,
    names: &[String],
    alike: &[Vec<usize>],
) -> Result<(), Error> {
    let Some(placed) = placed else {
        return Ok(());
    };
    // The rows as placed a point of every floor and bound that it takes.
    placed.held_as_placed().map_err(refused)?;
    let rows = row_names(placed, names);
    if placed.frames.is_empty() {
        gap_rows(constraints, placed, rows, alike)
    } else {
        frame_rows(constraints, placed, rows, alike)
    }
}

/// The relations of frames side by side in the discovery problem: each
/// frame's rows as a stack's (`gap_rows`); each frame's aligned row level
/// with the first frame's, as placed; and each two neighbouring frames'
/// envelopes at least 0 apart.
fn frame_rows<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    placed: &Rows,
    names: &[String],
    alike: &[Vec<usize>],
) -> Result<(), Error> {
    gap_rows(constraints, placed, names, alike)?;
    let rows = &placed.rows;
    // Refused where the alignment can't be read (`Rows::align_links`), the
    // request's failure.
    let links = placed.align_links().map_err(refused)?;
    for (_, _, k, first) in links {
        let apart = i128::from(rows[k].offset) - i128::from(rows[first].offset);
        let why = format!(
            "frame {}'s {} aligned with frame {}'s {}",
            rows[k].frame, rows[k].name, rows[first].frame, rows[first].name
        );
        constraints.add(&names[first], &names[k], apart, &why, &[], "")?;
        constraints.add(&names[k], &names[first], -apart, &why, &[], "")?;
    }
    // Each frame right of the one before, its record naming the offset of
    // the frame that it moves, which a client places (diagram.py's
    // `variables`).
    for pair in placed.frames.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let moved = format!("$frame.{}", b.name);
        constraints.add(
            &format!("$frame.{}", a.name),
            &moved,
            (i128::from(a.envelope.x1) - i128::from(a.offset))
                - (i128::from(b.envelope.x0) - i128::from(b.offset)),
            &format!("frame {} right of frame {}", b.name, a.name),
            std::slice::from_ref(&moved),
            "",
        )?;
    }
    Ok(())
}

/// The relations between the rows' offsets, `names`, of a stack or of each
/// frame, in the discovery problem: each gap at least its least
/// (`Rows.least`), as placement places the rows with no statement, or as
/// placed where a row of cells keeps the rules from a row beyond its
/// neighbour, which no pass narrows, the single-cut one among them; each
/// bound that a passive row keeps beyond its neighbour, which the leasts
/// don't hold, between its two rows' offsets (`Rows.beyond`); each
/// transistor row within the latch-up distance of the tap rows that hold
/// it, measured with every gap at its least (`Rows.reaches`); each set of
/// `alike` equal (`held_alike`).
fn gap_rows<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    placed: &Rows,
    names: &[String],
    alike: &[Vec<usize>],
) -> Result<(), Error> {
    let rows = &placed.rows;
    let adjacent = placed.adjacent();
    assert_eq!(adjacent.len(), placed.least.len(), "a least of each gap");
    for (&(u, v), &least) in adjacent.iter().zip(&placed.least) {
        let between = format!("{} above {}", rows[u].name, rows[v].name);
        constraints.add(
            &names[v],
            &names[u],
            i128::from(least),
            &format!("{between} as far as the rules ask"),
            &[],
            "",
        )?;
    }
    for reach in &placed.reaches {
        constraints.add(
            &format!("$row.{}", reach.upper),
            &format!("$row.{}", reach.lower),
            -i128::from(reach.most),
            &reach.reason,
            &[],
            "",
        )?;
    }
    for apart in &placed.beyond {
        constraints.add(
            &format!("$row.{}", apart.lower),
            &format!("$row.{}", apart.upper),
            i128::from(apart.least),
            &apart.reason,
            &[],
            "",
        )?;
    }
    for apart in &placed.marker_bounds {
        constraints.add(
            &format!("$row.{}", apart.lower),
            &format!("$row.{}", apart.upper),
            i128::from(apart.least),
            &apart.reason,
            &[],
            "",
        )?;
    }
    Ok(held_alike(constraints, placed, names, alike)?)
}

/// What the solve takes of the native rows whose offsets it decides
/// (`rows_in_solve`): the rows' span, a stack's or frames' side by side
/// (`frames_span`), a level of the single-cut pass's before the wire length
/// that a decide pass's lengths replace (assembly.rs's `decide`), whose relations in the discovery problem are
/// `discovered`'s, its ties, and the variables of its own; none where the
/// solve decides no row's offset (`placed` None). What joins the solve
/// after the discovery is [`later`].
pub struct InSolve {
    pub spans: Vec<(String, Vec<(String, i64)>)>,
    pub between: Vec<(String, Vec<(String, i64)>)>,
    pub ties: Vec<String>,
    pub own: Vec<String>,
}

/// The levels of the objective that hold the rows between the two rows of
/// each bound that a passive row keeps beyond its neighbour (`Rows.beyond`)
/// as near each other as they can stand (`between`), the terms of `names`,
/// the rows' offsets: of each bound that the gaps' floors don't hold
/// (`Rows::needed`), where two rows or more stand between its two rows, the
/// offset of the row below its upper row less that of the row above its
/// lower row, one level each, the outermost bound's first, its upper row the
/// highest of those as far apart, then its lower row the highest; none
/// where no such bound is given. The bound is the passive rows' rule, so
/// their own gaps, its edge gaps, take what it asks beyond what the rows
/// between need, which the routing sets; the lengths after it, by which a
/// column that runs to a passive row would draw the bound's slack between
/// the rows between, can't trade it there. Where bounds overlap, the
/// outermost's level holds its interior first, so that its slack stands in
/// its own edge gaps, and an inner bound's then in its own, as near its rows
/// as the outer one leaves them (decisions/routing.md, "A passive row's
/// bound beyond its neighbour is the lowering's, ...").
fn between(placed: &Rows, names: &[String]) -> Vec<(String, Vec<(String, i64)>)> {
    let at = |name: &str| placed.rows.iter().position(|r| r.name == name);
    // Each needed bound's rows, top to bottom: its upper row's index below
    // its lower row's.
    let mut spans: Vec<(usize, usize)> = placed
        .needed()
        .iter()
        .filter_map(|b| Some((at(&b.upper)?, at(&b.lower)?)))
        .filter(|&(upper, lower)| upper + 2 < lower)
        .collect();
    spans.sort_by_key(|&(upper, lower)| (std::cmp::Reverse(lower - upper), upper, lower));
    spans.dedup();
    spans
        .into_iter()
        .map(|(upper, lower)| {
            (
                format!(
                    "the rows between {} and {}, a passive row's bound",
                    placed.rows[upper].name, placed.rows[lower].name
                ),
                vec![
                    (names[upper + 1].clone(), 1),
                    (names[lower - 1].clone(), -1),
                ],
            )
        })
        .collect()
}

/// The value of each level of the rows between a passive row's bound that
/// the solve takes of `first`'s rows (`between`), the outermost bound's
/// first, where the rows stand as `drawn_on` places them, which may be the
/// same rows (`between_at`): each the offset of the row below the bound's
/// upper row less that of the row above its lower row, by their names, what
/// the drawing reports of the level (results.rs's `Objective.rows_between`).
/// A row that `drawn_on` doesn't hold counts at 0, as no drawing stands a
/// first request's row elsewhere than among its own.
pub fn between_at(first: &Rows, drawn_on: &Rows) -> Vec<i64> {
    let names: Vec<String> = first
        .rows
        .iter()
        .map(|r| format!("$row.{}", r.name))
        .collect();
    let offset = |name: &str| {
        drawn_on
            .rows
            .iter()
            .find(|r| format!("$row.{}", r.name) == name)
            .map_or(0, |r| r.offset)
    };
    between(first, &names)
        .iter()
        .map(|(_, terms)| terms.iter().map(|(n, k)| k * offset(n)).sum())
        .collect()
}

/// The rows' span in the solve, its ties and its own variables; what joins
/// the solve after the discovery is [`later`]'s.
pub fn rows_in_solve<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    placed: Option<&Rows>,
    names: &[String],
) -> Result<InSolve, Error> {
    let Some(placed) = placed else {
        return Ok(InSolve {
            spans: Vec::new(),
            between: Vec::new(),
            ties: Vec::new(),
            own: Vec::new(),
        });
    };
    let rows = row_names(placed, names);
    if !placed.frames.is_empty() {
        return frames_span(constraints, placed, rows);
    }
    // Every name but the first and the last, from the second last back.
    let ties = if names.len() > 2 {
        names[1..names.len() - 1].iter().rev().cloned().collect()
    } else {
        Vec::new()
    };
    Ok(InSolve {
        spans: vec![("the rows' span".into(), vec![(names[0].clone(), 1)])],
        between: between(placed, rows),
        ties,
        own: Vec::new(),
    })
}

/// Whether the solve can hold the rows' span that `rows_in_solve` gives of
/// `placed` (`span_held`), which a pass optimizes (assembly.rs's
/// `decide`): refused, the request's failure, where the span's terms would
/// name what no relation holds. Where no frames stand, the span is one
/// stack's, which rows of two frames aren't (`Rows::one_stack`). Where one
/// frame stands alone, the frames' width is its offset across, which stays
/// where it stands and which only a relation between two frames names.
/// Placement gives neither: one frame's rows are of one frame, "", and
/// frames side by side are two or more. A build that never optimizes the
/// span, as a room's completion, and a pass that moves no row, as a
/// drawing's, take both; a room's solve, which frees the rows of a stack
/// as one, refuses rows of two frames too (`least_gaps::lowest_room`).
pub fn span_held(placed: &Rows) -> Result<(), Error> {
    if let [only] = placed.frames.as_slice() {
        return Err(refused(format!(
            "frame {} is the only frame, where frames side by side are two or more; one \
             frame's rows are given with no frames",
            only.name
        )));
    }
    if placed.frames.is_empty() {
        placed.one_stack().map_err(refused)?;
    }
    Ok(())
}

/// What joins the solve after the discovery, which the lowering calls once
/// it has found the orders that a picture leaves open: the bounds that
/// statements give, but in the single-cut pass (`dry`), which frees every
/// gap (`stated_gaps`), the steps of the rows' latch-up limits
/// (`stepped_limits`), and the rules between frames' shapes
/// (`frames_later`); none where the solve decides no row's offset.
pub fn later<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    tech: &Tech,
    placed: Option<&Rows>,
    names: &[String],
    big: i128,
    dry: bool,
) -> Result<(), Error> {
    let Some(placed) = placed else {
        return Ok(());
    };
    let rows = row_names(placed, names);
    if !placed.frames.is_empty() {
        return frames_later(constraints, tech, placed, rows, big, dry);
    }
    stated_gaps(constraints, placed, rows, dry)?;
    stepped_limits(constraints, placed, big)
}

/// Each transistor row whose latch-up limit steps as the rows move apart
/// (`Rows.stepped`) at one of its steps, a choice of the solve's: the
/// step's reach, and the spaces from an n-well that it needs, each a
/// difference of rows' offsets. The rows whose steps need the same spaces,
/// each held by the same rows at every step, share one choice's binaries.
fn stepped_limits<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    placed: &Rows,
    big: i128,
) -> Result<(), Error> {
    // A step's need: its limit, and of each space from an n-well, the rows
    // and the least.
    type Need = (i64, Vec<(String, String, i64)>);
    // The key of a set of rows that share a choice: the steps' needs where
    // every step is held by the same rows, else the row alone.
    #[derive(PartialEq, Eq, Hash, Clone, Debug)]
    enum Shared {
        Needs(Vec<Need>),
        Row(String),
    }
    let mut shared: Ordered<Shared, Vec<&placed::Stepped>> = Ordered::new();
    for stepped in &placed.stepped {
        let mut held: Vec<(&str, &str)> = stepped
            .steps
            .iter()
            .map(|s| (s.reach.lower.as_str(), s.reach.upper.as_str()))
            .collect();
        held.sort_unstable();
        held.dedup();
        let needs: Vec<Need> = stepped
            .steps
            .iter()
            .map(|s| {
                (
                    s.limit,
                    s.apart
                        .iter()
                        .map(|a| (a.lower.clone(), a.upper.clone(), a.least))
                        .collect(),
                )
            })
            .collect();
        let key = if held.len() == 1 {
            Shared::Needs(needs)
        } else {
            Shared::Row(stepped.row.clone())
        };
        shared.setdefault(key, Vec::new).push(stepped);
    }
    for (_, rows) in shared.iter() {
        let which: Vec<&str> = rows.iter().map(|r| r.row.as_str()).collect();
        let steps = rows[0].steps.len();
        if let Some(short) = rows.iter().find(|r| r.steps.len() < steps) {
            // A row whose limit is stated twice shares one choice: each
            // option holds every one of its statements at that step.
            return Err(refused(format!(
                "rows {} at a step of their latch-up distance: row {}'s limit is stated with \
                 {steps} steps and with {}, which one choice of a step can't hold",
                which.join(", "),
                short.row,
                short.steps.len()
            )));
        }
        let options: Vec<Vec<Wide>> = (0..steps)
            .map(|k| {
                let mut option: Vec<Wide> =
                    rows.iter().map(|r| reached(&r.steps[k].reach)).collect();
                option.extend(rows[0].steps[k].apart.iter().map(|a| Wide {
                    before: format!("$row.{}", a.lower),
                    after: format!("$row.{}", a.upper),
                    distance: i128::from(a.least),
                    reason: a.reason.clone(),
                    names: Vec::new(),
                }));
                option
            })
            .collect();
        constraints.one_of(
            &format!("limit.{}", rows[0].row),
            Chooses::LatchUpStep,
            &options,
            &format!(
                "rows {} at a step of their latch-up distance",
                which.join(", ")
            ),
            &[],
            big,
            None,
        )?;
    }
    Ok(())
}

/// `reach` as a difference: row `upper` at most `most` above row `lower`.
fn reached(reach: &Reach) -> Wide {
    Wide {
        before: format!("$row.{}", reach.upper),
        after: format!("$row.{}", reach.lower),
        distance: -i128::from(reach.most),
        reason: reach.reason.clone(),
        names: Vec::new(),
    }
}

/// The bounds that the layout's statements give the gaps between the rows'
/// offsets, `names`, after the discovery: each gap at least as placed,
/// which holds its stated least, but a free gap between the two rows of a
/// bound that a passive row keeps beyond its neighbour at least its least
/// and its stated least (`Rows::floor`), so that the gaps between them may
/// trade where the bound itself holds their sum (`gap_rows`); and as placed
/// where the layout pins it; none in the single-cut pass (`dry`), which
/// frees every gap.
fn stated_gaps<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    placed: &Rows,
    names: &[String],
    dry: bool,
) -> Result<(), Error> {
    if dry {
        return Ok(());
    }
    let rows = &placed.rows;
    let adjacent = placed.adjacent();
    let mut free = placed.free();
    if free.is_empty() {
        free = vec![false; adjacent.len()];
    }
    assert_eq!(adjacent.len(), free.len(), "a statement of each gap");
    let floors = placed.floors();
    for (k, (&(u, v), &loose)) in adjacent.iter().zip(&free).enumerate() {
        let apart = i128::from(rows[u].offset) - i128::from(rows[v].offset);
        let between = format!("{} above {}", rows[u].name, rows[v].name);
        let floor = floors[k];
        let why = if floor == apart {
            format!("{between} at least as far as placed")
        } else {
            format!("{between} at least as far as the rules and its statement ask")
        };
        constraints.add(&names[v], &names[u], floor, &why, &[], "")?;
        if !loose {
            let gap = i128::from(rows[u].envelope.y0) - i128::from(rows[v].envelope.y1);
            let why = match placed.stated.get(k) {
                Some(Gap::Pinned(stated)) if i128::from(*stated) != gap => {
                    format!("{between} as placed ({gap} nm, stated {stated} nm), pinned")
                }
                _ => format!("{between} as placed ({gap} nm), pinned"),
            };
            let frame = if placed.frames.is_empty() {
                ""
            } else {
                rows[u].frame.as_str()
            };
            let source = conflicts::row_gap_source(frame, &rows[u].name, &rows[v].name);
            constraints.add(&names[u], &names[v], -apart, &why, &[], &source)?;
        }
    }
    Ok(())
}

/// What joins the solve of frames side by side after the discovery: the
/// statements' bounds on the gaps (`stated_gaps`, `between_frames`), but in
/// the single-cut pass (`dry`); the rules between the frames' shapes
/// (`frames_apart`); and the rows' latch-up steps (`stepped_limits`).
fn frames_later<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    tech: &Tech,
    placed: &Rows,
    names: &[String],
    big: i128,
    dry: bool,
) -> Result<(), Error> {
    stated_gaps(constraints, placed, names, dry)?;
    let pinned = if dry {
        Ordered::new()
    } else {
        between_frames(constraints, placed)?
    };
    frames_apart(constraints, tech, placed, big, &pinned)?;
    stepped_limits(constraints, placed, big)
}

/// The rules of `placed` that a room of a graph of sites keeps beside the
/// gaps that its own solve holds (`room_rules`, site_decide.rs's `built`,
/// `least_gaps::least_room`): for frames side by side, each stated gap's
/// least between their envelopes (`between_frames`, with no gap pinned) and
/// the rules between their shapes (`frames_apart`); and the rows' latch-up
/// steps (`stepped_limits`). None where the solve decides no row's offset.
pub fn room_rules<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    tech: &Tech,
    placed: Option<&Rows>,
    big: i128,
) -> Result<(), Error> {
    let Some(placed) = placed else {
        return Ok(());
    };
    if !placed.frames.is_empty() {
        between_frames(constraints, placed)?;
        frames_apart(constraints, tech, placed, big, &Ordered::new())?;
    }
    stepped_limits(constraints, placed, big)
}

/// Each gap between the frames at least its stated least, between their
/// envelopes; and of the gaps that the layout pins, by the later frame's
/// place, the least distance between the frames' offsets that the stated
/// gap asks, on the grid, rounded up once.
fn between_frames<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    placed: &Rows,
) -> Result<Ordered<usize, i128>, Error> {
    let frames = &placed.frames;
    let free = placed.frames_free();
    let mut pinned = Ordered::new();
    let pairs = frames.windows(2);
    assert_eq!(
        pairs.len(),
        placed.frame_gaps.len(),
        "a statement of each gap"
    );
    assert_eq!(pairs.len(), free.len(), "a statement of each gap");
    for (k, ((pair, gap), &loose)) in pairs.zip(&placed.frame_gaps).zip(&free).enumerate() {
        let (a, b) = (&pair[0], &pair[1]);
        let least = match gap {
            Gap::AtLeast(nm) | Gap::Pinned(nm) => i128::from(*nm),
        };
        let distance = (i128::from(a.envelope.x1) - i128::from(a.offset))
            - (i128::from(b.envelope.x0) - i128::from(b.offset))
            + least;
        let distance = ceiling(distance, i128::from(constraints.grid));
        constraints.add(
            &format!("$frame.{}", a.name),
            &format!("$frame.{}", b.name),
            distance,
            &format!(
                "frame {} at least {} um right of frame {}",
                b.name,
                um(least),
                a.name
            ),
            &[],
            "",
        )?;
        if !loose {
            pinned.insert(k + 1, distance);
        }
    }
    Ok(pinned)
}

/// Each frame of `placed` as `rows_facing::facing` reads it: its rows, of
/// which its rows of cells, its shapes, their cells' among them, and of each
/// shape the row that owns it and its edges, as `placed`'s mappings give
/// them, and of each fill marker of a cell of an `exclude_fill` group, its
/// stated areas among them, its group, as the placement gives them
/// (`Frame.fill_markers`); then the boxes that its groups' statements draw
/// over its cells' stated areas within one row (`Frame.bridges`), each
/// owned by its row of cells, with its group (rows/native/frames.rs,
/// `facing_frame`). The facing keeps a group's areas in two rows of a frame
/// as a band across, which the other frames' fill exclusions keep their
/// space from whatever the rows' heights, as the placement and its replay
/// do (`rows_facing::facing`'s bands).
fn facing_frame<'a>(placed: &'a Rows, frame: &'a lowered_rows::Frame) -> rows_facing::Frame<'a> {
    let own = || placed.rows.iter().filter(|r| r.frame == frame.name);
    // A mixed frame's rows' markers and its unowned shapes' rows, as the
    // placement gives them (proposals/done/mosfet_classes.md, "Step 6 design").
    let mixed = own()
        .any(|r| !r.markers.is_empty())
        .then(|| rows_facing::MixedViews {
            rows: own()
                .map(|r| {
                    (
                        r.name.as_str(),
                        r.markers.iter().map(String::as_str).collect(),
                    )
                })
                .collect(),
            viewed: (frame.shapes.iter())
                .map(|s| {
                    (placed.viewed.get(s)).map(|rows| rows.iter().map(String::as_str).collect())
                })
                .chain(frame.bridges.iter().map(|_| None))
                .collect(),
        });
    let rows = placed
        .rows
        .iter()
        .filter(|r| r.frame == frame.name)
        .map(|r| rows_facing::Row {
            name: &r.name,
            offset: r.offset,
            envelope: r.envelope,
            clearance: r.clearance,
            cells: frame.cells.contains(&r.name),
        })
        .collect();
    let mut groups: Vec<Option<usize>> = (frame.shapes.iter())
        .map(|s| {
            (frame.fill_markers.iter())
                .find(|(layer, rect, _)| *layer == s.layer && *rect == s.rect)
                .map(|&(_, _, group)| group as usize)
        })
        .collect();
    groups.extend(frame.bridges.iter().map(|b| Some(b.group as usize)));
    let bridges = frame.bridges.iter();
    rows_facing::Frame {
        rows,
        shapes: (frame.shapes.iter())
            .map(|s| spacing::Shape {
                layer: &s.layer,
                rect: s.rect,
                net: &s.net,
            })
            .chain(bridges.clone().map(|b| spacing::Shape {
                layer: &b.layer,
                rect: b.rect,
                net: "",
            }))
            .collect(),
        owners: (frame.shapes.iter())
            .map(|s| placed.owners.get(s).map(String::as_str))
            .chain(bridges.clone().map(|b| Some(b.row.as_str())))
            .collect(),
        edges: (frame.shapes.iter())
            .map(|s| placed.edges.get(s).cloned())
            .chain(bridges.map(|_| None))
            .collect(),
        groups,
        device_class: (!frame.device_class.is_empty()).then_some(frame.device_class.as_str()),
        mixed,
    }
}

/// Each two shapes of two frames that placement's rules keep apart
/// (`facing`), apart across, up and down, or, a top plate's projection,
/// enclosed by the metal: a choice of the solve's, its options that the
/// differences rule out dropped, a pair with one left a row; only those
/// whose need across exceeds the least that the differences let the frames
/// stand apart. Each gap between frames that the layout pins (`pinned`) is
/// the larger of the stated gap and the required gap, a choice too
/// (`facing_at`).
fn frames_apart<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    tech: &Tech,
    placed: &Rows,
    big: i128,
    pinned: &Ordered<usize, i128>,
) -> Result<(), Error> {
    let frames = &placed.frames;
    let views: Vec<rows_facing::Frame<'_>> =
        frames.iter().map(|f| facing_frame(placed, f)).collect();
    let mut widest: Ordered<usize, Vec<Vec<Wide>>> = Ordered::new();
    for (&k, _) in pinned.iter() {
        widest.insert(k, Vec::new());
    }
    let grid = i128::from(constraints.grid);
    let mut n = 0;
    for k in 1..frames.len() {
        for i in 0..k {
            let a = format!("$frame.{}", frames[i].name);
            let b = format!("$frame.{}", frames[k].name);
            let shift = i128::from(frames[k].offset) - i128::from(frames[i].offset);
            let (low, _) = constraints.between(&a, &b)?;
            let nearer = low.unwrap_or(-big) - shift;
            let why = format!(
                "frames {} and {}: their shapes apart by the rules between them",
                frames[i].name, frames[k].name
            );
            // The rules take a distance in 64 bits: refused before they
            // take it.
            let Ok(nearer) = i64::try_from(nearer) else {
                return Err(refused(format!(
                    "{why}: {nearer} nm nearer than placed, past the 64 bits in which the \
                     rules take a distance"
                )));
            };
            for f in [&frames[k], &frames[i]] {
                readable(placed, f, &why)?;
            }
            within_reach(tech, placed, &frames[i], &frames[k], nearer, &why)?;
            let found = match rows_facing::facing(
                tech,
                LeastRows::default(),
                std::slice::from_ref(&views[i]),
                &views[k],
                nearer,
            ) {
                Ok(found) => found,
                Err(rows_facing::Error::Tech(error)) => return Err(Error::Rules(error)),
                // Refused before, shape by shape (`readable`).
                Err(error) => unreachable!("a frame's shape that facing reads: {error:?}"),
            };
            for f in &found {
                // Its need across, exact: a sum of 64-bit edges and a space
                // may pass 64 bits.
                let need = i128::from(f.left.x1) + i128::from(f.space) - i128::from(f.right.x0);
                let across = ceiling(need + shift, grid);
                let options = sides_apart(f, &a, &b, shift, across, &why);
                let mut kept = vec![options[0].clone()];
                for o in &options[1..] {
                    let mut holds = true;
                    for d in o {
                        let (_, high) = constraints.between(&d.before, &d.after)?;
                        if high.is_some_and(|high| high < d.distance) {
                            holds = false;
                            break;
                        }
                    }
                    if holds {
                        kept.push(o.clone());
                    }
                }
                if kept.len() == 1 {
                    for d in &kept[0] {
                        constraints
                            .add(&d.before, &d.after, d.distance, &d.reason, &d.names, "")?;
                    }
                } else {
                    constraints.one_of(
                        &format!("frames.{n}"),
                        Chooses::FrameSide,
                        &kept,
                        &why,
                        &[],
                        big,
                        None,
                    )?;
                    n += 1;
                }
                if let Some(wide) = widest.get_mut(&k) {
                    wide.push(facing_at(f, &a, &b, across, grid, &why));
                }
            }
        }
    }
    for (&k, &distance) in pinned.iter() {
        let a = format!("$frame.{}", frames[k - 1].name);
        let b = format!("$frame.{}", frames[k].name);
        let stated = match placed.frame_gaps.get(k - 1) {
            Some(Gap::Pinned(nm)) => format!(" ({nm} nm)"),
            _ => String::new(),
        };
        let why = format!(
            "frame {} as stated{stated} from frame {}, or as the rules between their shapes ask",
            frames[k].name,
            frames[k - 1].name
        );
        let source = conflicts::frame_gap_source(&frames[k - 1].name, &frames[k].name);
        let mut options = vec![vec![Wide {
            before: b.clone(),
            after: a.clone(),
            distance: -distance,
            reason: why.clone(),
            names: vec![source.clone()],
        }]];
        options.extend(widest.get(&k).cloned().unwrap_or_default());
        if options.len() == 1 {
            let d = &options[0][0];
            constraints.add(&d.before, &d.after, d.distance, &d.reason, &[], &source)?;
        } else {
            constraints.one_of(
                &format!("frames.pinned.{k}"),
                Chooses::FrameSide,
                &options,
                &why,
                std::slice::from_ref(&source),
                big,
                None,
            )?;
        }
    }
    Ok(())
}

/// Refuse a shape of `frame` that the crate's `facing` can't read, as it
/// reads them, shape by shape: one owned by a row that isn't the frame's,
/// one of no row with no edges, one whose edges `facing` would compute past
/// the 64 bits in which it takes them, and one whose edges leave it empty
/// where the rows stand; then a row that keeps a clearance whose envelope
/// `facing` would read from its offset past 64 bits. A shape's edges are
/// each a row, the last of its name, and how far above its offset; a row
/// that the frame doesn't hold stands at 0. A shape that a row owns stands
/// from its row's offset, the first row of that name's, as `facing` reads
/// it. Exact, as a sum of 64-bit figures may pass 64 bits.
fn readable(placed: &Rows, frame: &lowered_rows::Frame, why: &str) -> Result<(), Error> {
    let rows: Vec<&lowered_rows::Row> = placed
        .rows
        .iter()
        .filter(|r| r.frame == frame.name)
        .collect();
    let offset = |name: &str| {
        rows.iter()
            .rev()
            .find(|r| r.name == name)
            .map_or(0, |r| i128::from(r.offset))
    };
    let beyond = "past the 64 bits in which the rules take a coordinate";
    let in_64_bits = |value: i128| i64::try_from(value).is_ok();
    for (j, s) in frame.shapes.iter().enumerate() {
        let shape = format!("{why}: frame {}'s shape {j}, on {},", frame.name, s.layer);
        let owner = placed.owners.get(s);
        let edges = match owner {
            Some(owner) => {
                let Some(own) = rows.iter().find(|r| &r.name == owner) else {
                    return Err(refused(format!(
                        "{shape} is of row {owner}, which isn't the frame's"
                    )));
                };
                let own = i128::from(own.offset);
                let [bottom, top] = [s.rect.y0, s.rect.y1].map(|y| i128::from(y) - own);
                for edge in [bottom, top] {
                    if !in_64_bits(edge) {
                        return Err(refused(format!(
                            "{shape} has an edge {edge} nm above its row, {beyond}"
                        )));
                    }
                }
                ((owner.as_str(), bottom), (owner.as_str(), top))
            }
            None => {
                let Some(((low, bottom), (high, top))) = placed.edges.get(s) else {
                    return Err(refused(format!("{shape} is of no row and has no edges")));
                };
                (
                    (low.as_str(), i128::from(*bottom)),
                    (high.as_str(), i128::from(*top)),
                )
            }
        };
        let ((low, bottom), (high, top)) = edges;
        let (at_bottom, at_top) = (offset(low) + bottom, offset(high) + top);
        for at in [at_bottom, at_top] {
            if !in_64_bits(at) {
                return Err(refused(format!(
                    "{shape} has an edge at {at} nm where the rows stand, {beyond}"
                )));
            }
        }
        if owner.is_none() && at_bottom >= at_top {
            return Err(refused(format!(
                "{shape} is empty between its edges where the rows stand"
            )));
        }
    }
    // A fill exclusion that the frame holds, which moves with its row.
    for (j, b) in frame.bridges.iter().enumerate() {
        let what = format!(
            "{why}: frame {}'s fill exclusion {j}, on {},",
            frame.name, b.layer
        );
        let Some(own) = rows.iter().find(|r| r.name == b.row) else {
            return Err(refused(format!(
                "{what} is of row {}, which isn't the frame's",
                b.row
            )));
        };
        for y in [b.rect.y0, b.rect.y1] {
            let edge = i128::from(y) - i128::from(own.offset);
            if !in_64_bits(edge) {
                return Err(refused(format!(
                    "{what} has an edge {edge} nm above its row, {beyond}"
                )));
            }
        }
    }
    for r in &rows {
        if r.clearance == 0 {
            continue;
        }
        for y in [r.envelope.y0, r.envelope.y1] {
            let edge = i128::from(y) - i128::from(r.offset);
            if !in_64_bits(edge) {
                return Err(refused(format!(
                    "{why}: frame {}'s row {}'s envelope has an edge {edge} nm above its \
                     offset, {beyond}",
                    frame.name, r.name
                )));
            }
        }
    }
    Ok(())
}

/// Refuse two frames side by side, `left` and `right`, the earlier and the
/// later, whose sums across the crate's `facing` could take past the 64
/// bits in which it takes them, before it takes them: a bound that covers
/// each of them, from the frames' extremes, rather than `facing`'s own
/// pairs, which it would copy. Each sum is a right side of the earlier
/// frame's, of a shape or of the envelope of a row that keeps a clearance,
/// widened by a space that `facing` adds (the rules' between the two
/// frames' layers, a shape's own as placement keeps it, a row's clearance)
/// or narrowed by a clearance below 0, less a left side of the later
/// frame's, or less `nearer`. A rule's failure is the one that `facing`
/// would raise, which reads every figure that this does.
fn within_reach(
    tech: &Tech,
    placed: &Rows,
    left: &lowered_rows::Frame,
    right: &lowered_rows::Frame,
    nearer: i64,
    why: &str,
) -> Result<(), Error> {
    let rows_of = |frame: &lowered_rows::Frame| -> Vec<&lowered_rows::Row> {
        placed
            .rows
            .iter()
            .filter(|r| r.frame == frame.name)
            .collect()
    };
    let (left_rows, right_rows) = (rows_of(left), rows_of(right));
    // The frames' shapes, and the fill exclusions that they hold, which
    // `facing` reads as their shapes (`facing_frame`).
    let held = |frame: &lowered_rows::Frame| -> Vec<Shape> {
        (frame.shapes.iter().cloned())
            .chain((frame.bridges.iter()).map(|b| Shape::new(&b.layer, b.rect, "")))
            .collect()
    };
    let (left_shapes, right_shapes) = (held(left), held(right));
    let mut lefts: Vec<i64> = left_shapes.iter().map(|s| s.rect.x1).collect();
    // A row that keeps a clearance from its envelope, and a row of cells,
    // whose box a row's implants and wells keep out of.
    lefts.extend(
        left_rows
            .iter()
            .filter(|r| r.clearance != 0 || left.cells.contains(&r.name))
            .map(|r| r.envelope.x1),
    );
    let mut rights: Vec<i64> = right_shapes.iter().map(|s| s.rect.x0).collect();
    rights.extend(
        right_rows
            .iter()
            .filter(|r| r.clearance != 0 || right.cells.contains(&r.name))
            .map(|r| r.envelope.x0),
    );
    let (Some(&most_left), Some(&least_left), Some(&least_right), Some(&most_right)) = (
        lefts.iter().max(),
        lefts.iter().min(),
        rights.iter().min(),
        rights.iter().max(),
    ) else {
        return Ok(());
    };
    // Each frame's views, and of each of its shapes the views that read it
    // (`frame_views`), the base view among them only for a shape under no
    // marker or of a layer that no marker changes, as its shapes' spaces
    // reach no further than the largest of them
    // (proposals/done/mosfet_classes.md, "Step 6 design").
    let views_of = |frame: &lowered_rows::Frame| -> Result<(Vec<Tech>, Vec<Vec<usize>>), Error> {
        Ok(rows_facing::frame_views(
            tech,
            &facing_frame(placed, frame),
        )?)
    };
    let (left_views, left_held) = views_of(left)?;
    let (right_views, right_held) = views_of(right)?;
    let held_by = |held: &[Vec<usize>], k: usize| -> Vec<usize> {
        held.get(k).cloned().unwrap_or_else(|| vec![0])
    };
    let mut spaces: Vec<i64> = Vec::new();
    for (views, held, frame) in [
        (&left_views, &left_held, &left_shapes),
        (&right_views, &right_held, &right_shapes),
    ] {
        // Each view's own spaces of the shapes that it reads, together.
        for (v, view) in views.iter().enumerate() {
            let shapes: Vec<spacing::Shape<'_>> = (frame.iter().enumerate())
                .filter(|(k, _)| held_by(held, *k).contains(&v))
                .map(|(_, s)| spacing::Shape {
                    layer: &s.layer,
                    rect: s.rect,
                    net: &s.net,
                })
                .collect();
            if shapes.is_empty() {
                continue;
            }
            for o in spacing::obstacles_of(view, &shapes, LeastRows::default())? {
                spaces.push(o.space);
            }
        }
    }
    // Of each layer of a frame, the views that read its shapes, each once.
    let layer_views = |views: &[Tech], held: &[Vec<usize>], frame: &[Shape]| {
        let mut found: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
        for (k, s) in frame.iter().enumerate() {
            found
                .entry(s.layer.clone())
                .or_default()
                .extend(held_by(held, k));
        }
        found
            .into_iter()
            .map(|(layer, at)| {
                (
                    layer,
                    at.into_iter().map(|v| v.min(views.len() - 1)).collect(),
                )
            })
            .collect::<BTreeMap<String, Vec<usize>>>()
    };
    let left_layers = layer_views(&left_views, &left_held, &left_shapes);
    let right_layers = layer_views(&right_views, &right_held, &right_shapes);
    // Where a frame holds rows of cells, their shapes keep the seam's table
    // between layers and a bottom plate's piece's space too
    // (`placed::cell_rules`), which reach no further than these: the table
    // with every layer that either frame draws present, as a `when` of it
    // only adds.
    let cells = !left.cells.is_empty() || !right.cells.is_empty();
    let present: BTreeSet<&str> = (left_shapes.iter())
        .chain(&right_shapes)
        .map(|s| s.layer.as_str())
        .collect();
    for (a, left_at) in &left_layers {
        let left_refs: Vec<&Tech> = left_at.iter().map(|&v| &left_views[v]).collect();
        for (b, right_at) in &right_layers {
            let right_refs: Vec<&Tech> = right_at.iter().map(|&v| &right_views[v]).collect();
            spaces.push(rows_facing::frame_layer_space_by(
                tech,
                &left_refs,
                &right_refs,
                a,
                b,
            )?);
            if cells {
                spaces.push(placed::cell_rules::space(
                    tech,
                    LeastRows::default(),
                    a,
                    b,
                    &present,
                )?);
                if a == b {
                    spaces.extend(placed::cell_rules::array_keep_of(tech, a));
                }
            }
        }
    }
    if cells {
        for frame in [&left_shapes, &right_shapes] {
            let layers: Vec<&str> = frame.iter().map(|s| s.layer.as_str()).collect();
            let rects: Vec<Rect> = frame.iter().map(|s| s.rect).collect();
            spaces.extend(placed::cell_rules::bottom_plates(tech, &layers, &rects));
        }
    }
    // A band of an `exclude_fill` group's areas in two rows of either frame,
    // which keeps the other's fill exclusions the fill exclusion's space.
    let grouped = |f: &lowered_rows::Frame| !f.fill_markers.is_empty() || !f.bridges.is_empty();
    if grouped(left) || grouped(right) {
        spaces.extend(placed::cell_rules::fill_exclusion(tech).map(|(_, _, space)| space));
    }
    let clearances: Vec<i64> = left_rows
        .iter()
        .chain(&right_rows)
        .map(|r| r.clearance)
        .collect();
    let widest = spaces.iter().chain(&clearances).fold(0, |a, &b| a.max(b));
    let narrowest = clearances.iter().fold(0, |a, &b| a.min(b));
    let high = i128::from(most_left) + i128::from(widest);
    let low = i128::from(least_left) + i128::from(narrowest);
    for value in [
        high,
        low,
        high - i128::from(least_right.min(nearer)),
        low - i128::from(most_right.max(nearer)),
    ] {
        if i64::try_from(value).is_err() {
            return Err(refused(format!(
                "{why}: {value} nm across, as far as the rules between their shapes reach, \
                 past the 64 bits in which the rules take a distance"
            )));
        }
    }
    Ok(())
}

/// A difference of `why`, `distance` from `before` to `after`.
fn difference(before: &str, after: &str, distance: i128, why: &str) -> Wide {
    Wide {
        before: before.into(),
        after: after.into(),
        distance,
        reason: why.into(),
        names: Vec::new(),
    }
}

/// The ways that `f`'s two shapes keep apart, each the differences that it
/// holds between the frames' offsets across (`a`, `b`, `b`'s frame `shift`
/// right of `a`'s as placed) and the rows' offsets that the shapes' edges
/// move with: across, the later right of the earlier by `across`; the
/// later's shape above the earlier's, or below it; and a top plate's
/// projection enclosed by the metal. A pair kept apart across alone
/// (`Facing::across`, a band of an `exclude_fill` group's areas in two rows)
/// keeps the first alone, whatever the rows' heights.
fn sides_apart(
    f: &Facing,
    a: &str,
    b: &str,
    shift: i128,
    across: i128,
    why: &str,
) -> Vec<Vec<Wide>> {
    let ((a_low, a_bottom), (a_high, a_top)) = &f.left_edges;
    let ((b_low, b_bottom), (b_high, b_top)) = &f.right_edges;
    let (a_bottom, a_top, b_bottom, b_top) = (
        i128::from(*a_bottom),
        i128::from(*a_top),
        i128::from(*b_bottom),
        i128::from(*b_top),
    );
    // The row `upper` at least `distance` above the row `lower`.
    let rows = |lower: &str, upper: &str, distance: i128| {
        difference(
            &format!("$row.{lower}"),
            &format!("$row.{upper}"),
            distance,
            why,
        )
    };
    let space = i128::from(f.space);
    let above = vec![rows(a_high, b_low, a_top + space - b_bottom)];
    let below = vec![rows(b_high, a_low, b_top + space - a_bottom)];
    let apart = vec![difference(a, b, across, why)];
    if f.across {
        return vec![apart];
    }
    if f.plate.is_empty() {
        return vec![apart, above, below];
    }
    let (l, r) = (&f.left, &f.right);
    let (lx0, lx1, rx0, rx1) = (
        i128::from(l.x0),
        i128::from(l.x1),
        i128::from(r.x0),
        i128::from(r.x1),
    );
    let enclosed = if f.plate == "left" {
        vec![
            difference(b, a, rx0 - lx0 - shift, why),
            difference(a, b, lx1 - rx1 + shift, why),
            rows(b_low, a_low, b_bottom - a_bottom),
            rows(a_high, b_high, a_top - b_top),
        ]
    } else {
        vec![
            difference(a, b, lx0 - rx0 + shift, why),
            difference(b, a, rx1 - lx1 - shift, why),
            rows(a_low, b_low, a_bottom - b_bottom),
            rows(b_high, a_high, b_top - a_top),
        ]
    };
    vec![apart, above, below, enclosed]
}

/// Where `f`'s two shapes face each other, nearer than their space across
/// y, and the later frame stands no further right of the earlier than they
/// ask (`across`): a pinned gap's width that the rules set. Each strict
/// bound is the least on the grid above what it exceeds. A pair kept apart
/// across alone (`Facing::across`) faces whatever the rows' heights.
fn facing_at(f: &Facing, a: &str, b: &str, across: i128, grid: i128, why: &str) -> Vec<Wide> {
    if f.across {
        return vec![difference(b, a, -across, why)];
    }
    let ((a_low, a_bottom), (a_high, a_top)) = &f.left_edges;
    let ((b_low, b_bottom), (b_high, b_top)) = &f.right_edges;
    let space = i128::from(f.space);
    let above = |d: i128| (floor_div_wide(d, grid) + 1) * grid;
    vec![
        difference(b, a, -across, why),
        // The later's bottom below the earlier's top plus the space, and the
        // earlier's bottom below the later's top plus the space.
        difference(
            &format!("$row.{b_low}"),
            &format!("$row.{a_high}"),
            above(i128::from(*b_bottom) - i128::from(*a_top) - space),
            why,
        ),
        difference(
            &format!("$row.{a_low}"),
            &format!("$row.{b_high}"),
            above(i128::from(*a_bottom) - i128::from(*b_top) - space),
            why,
        ),
    ]
}

/// The span of frames side by side, their height and their width, which
/// the single-cut pass reads (`rows_in_solve`), its floor held within the
/// cell's box where a decide pass reads the box instead; the ties of their gaps, between the frames from left to right and
/// then each frame's rows' from the bottom up, each a variable of its own
/// ($gap.<row>, the gap below the row); and the variables that it adds.
/// A lone frame's width names its offset across, which no relation does:
/// `span_held` refuses it where a pass optimizes the span.
fn frames_span<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    placed: &Rows,
    names: &[String],
) -> Result<InSolve, Error> {
    let rows = &placed.rows;
    let mut own: Ordered<&str, Vec<usize>> = Ordered::new();
    for (i, r) in rows.iter().enumerate() {
        own.setdefault(r.frame.as_str(), Vec::new).push(i);
    }
    let mut ties: Vec<String> = placed.frames[1..]
        .iter()
        .map(|f| format!("$frame.{}", f.name))
        .collect();
    let mut extra: Vec<String> = vec!["$ceiling".into(), "$floor".into()];
    for f in &placed.frames {
        // A frame of no row is refused before, by the discovery's alignment
        // of the same rows (`frame_rows`).
        let within = own
            .get(&f.name.as_str())
            .expect("a frame's rows, which the alignment refuses it without");
        let (top, bottom) = (within[0], within[within.len() - 1]);
        constraints.add(
            &names[top],
            "$ceiling",
            i128::from(rows[top].envelope.y1) - i128::from(rows[top].offset),
            "the frames' span",
            &[],
            "",
        )?;
        constraints.add(
            "$floor",
            &names[bottom],
            i128::from(rows[bottom].offset) - i128::from(rows[bottom].envelope.y0),
            "the frames' span",
            &[],
            "",
        )?;
        for pair in within.windows(2).rev() {
            let (u, v) = (pair[0], pair[1]);
            let gap = format!("$gap.{}", rows[u].name);
            constraints.summed(
                &[
                    (gap.clone(), 1),
                    (names[u].clone(), -1),
                    (names[v].clone(), 1),
                ],
                0,
                &format!("the gap below {}", rows[u].name),
                &[],
            )?;
            ties.push(gap.clone());
            extra.push(gap);
        }
    }
    let last = placed.frames.last().expect("frames side by side");
    Ok(InSolve {
        spans: vec![
            (
                "the rows' span".into(),
                vec![("$ceiling".into(), 1), ("$floor".into(), -1)],
            ),
            (
                "the frames' width".into(),
                vec![(format!("$frame.{}", last.name), 1)],
            ),
        ],
        between: between(placed, names),
        ties,
        own: extra,
    })
}

/// The gaps where a drawing stands the native rows, `drawn_on`, as it
/// reports them (`gaps_taken`, the crate `results`' `GapTaken` and
/// `FrameGapTaken`): between each frame's neighbouring rows in turn, top to
/// bottom (`Rows::adjacent`), from the lower row's envelope's top to the
/// upper's bottom, and between neighbouring frames side by side, left to
/// right, from the left one's envelope's right edge to the right one's left
/// edge; each with its statement as the rows of the first request, `first`,
/// give it, the layout's, which the rows that a caller placed again for a
/// drawing request need not keep: a gap between rows, the statement of the
/// first request's gap between the same two rows, by their places, which
/// `drawn_on` holds in `first`'s order, as a drawing request's decoding
/// holds its rows' names to them, and where `first` gives none, the gap
/// pinned where `first` stands its rows, as the lowering reads an empty
/// list (`stated_gaps`), refused past the 64 bits in which a gap's message
/// holds it though the drawing's gap fits; and a gap between frames, the
/// first request's statement of the gap at its place, as the decoding holds
/// the frames' names to the first request's too. Refused where the drawing
/// stands two rows neighbours in a frame where the first request doesn't,
/// as a drawing request whose rows' frames aren't its first request's may,
/// whose gap no statement of the layout's gives; and each gap past the 64
/// bits in which the drawing's message holds it, in the words of the
/// decision's refusal of its gaps (`frame_gaps_at`).
pub fn gaps_taken(
    first: &Rows,
    drawn_on: &Rows,
) -> Result<(Vec<GapTaken>, Vec<FrameGapTaken>), Error> {
    let between_rows = |rows: &[lowered_rows::Row], (u, v): (usize, usize)| {
        let (upper, lower) = (&rows[u], &rows[v]);
        gap_held(
            &format!("{} to {}", upper.name, lower.name),
            i128::from(upper.envelope.y0) - i128::from(lower.envelope.y1),
        )
    };
    let stood = first.adjacent();
    let mut gaps = Vec::new();
    for pair in drawn_on.adjacent() {
        let (upper, lower) = (&drawn_on.rows[pair.0], &drawn_on.rows[pair.1]);
        let Some(k) = stood.iter().position(|p| *p == pair) else {
            return Err(refused(format!(
                "the gap {} to {}: the drawing stands them neighbours in frame {}, where its \
                 first request's rows, which state each gap that a drawing reports, don't",
                upper.name, lower.name, upper.frame
            )));
        };
        let stated = match first.stated.get(k) {
            Some(gap) => *gap,
            None => Gap::Pinned(between_rows(&first.rows, pair)?),
        };
        gaps.push(GapTaken {
            upper: upper.name.clone(),
            lower: lower.name.clone(),
            frame: upper.frame.clone(),
            nm: between_rows(&drawn_on.rows, pair)?,
            stated,
        });
    }
    let mut frame_gaps = Vec::new();
    for (pair, stated) in drawn_on.frames.windows(2).zip(&first.frame_gaps) {
        let (left, right) = (&pair[0], &pair[1]);
        frame_gaps.push(FrameGapTaken {
            left: left.name.clone(),
            right: right.name.clone(),
            nm: gap_held(
                &format!("frame {} to frame {}", left.name, right.name),
                i128::from(right.envelope.x0) - i128::from(left.envelope.x1),
            )?,
            stated: *stated,
        });
    }
    Ok((gaps, frame_gaps))
}

/// `value`, a gap `between` two rows or frames where the solve put them,
/// which the decision's message holds in 64 bits: refused past them, before
/// the decision holds it, a value derived from the request that the
/// lowering doesn't take, in the words of the room's refusal of its own
/// gaps (`least_gaps`' `gap_held`).
fn gap_held(between: &str, value: i128) -> Result<i64, Error> {
    i64::try_from(value).map_err(|_| {
        refused(format!(
            "the gap {between}: {value} nm, past the 64 bits in which its message holds it"
        ))
    })
}

/// The gaps between `placed`'s rows, top to bottom, where `at` puts the
/// rows whose offsets' variables `names` give, top to bottom, each that it
/// doesn't name where it stands (`rows_at`); None where it puts every row
/// where it stands (`gaps_at`). Each refused past the 64 bits in which the
/// decision holds it.
pub fn gaps_at(
    placed: &Rows,
    names: &[String],
    rows_at: &Ordered<String, i64>,
    at: &std::collections::HashMap<String, i128>,
) -> Result<Option<Vec<i64>>, Error> {
    let mut moved: Ordered<&str, i128> = Ordered::new();
    // `names` and `rows_at` are made together from the placed rows.
    for n in names {
        if let Some(&value) = at.get(n) {
            let placed_at = rows_at
                .get(n.as_str())
                .unwrap_or_else(|| panic!("row variable {n} has no placed offset"));
            moved.insert(n.as_str(), value - i128::from(*placed_at));
        }
    }
    if moved.iter().all(|(_, &by)| by == 0) {
        return Ok(None);
    }
    let by = |n: &str| moved.get(n).copied().unwrap_or(0);
    let mut gaps = Vec::new();
    for ((upper, lower), (u, v)) in placed
        .rows
        .iter()
        .zip(&placed.rows[1..])
        .zip(names.iter().zip(names.iter().skip(1)))
    {
        let gap = i128::from(upper.envelope.y0) - i128::from(lower.envelope.y1) + by(u) - by(v);
        gaps.push(gap_held(&format!("{} to {}", upper.name, lower.name), gap)?);
    }
    Ok(Some(gaps))
}

/// The gaps between each frame's rows (`Rows::adjacent`) and between the
/// frames, left to right, where `at` puts the rows' and the frames'
/// offsets; None where it puts every one where it stands
/// (`frame_gaps_at`). Each refused past the 64 bits in which the decision
/// holds it.
#[allow(clippy::type_complexity)]
pub fn frame_gaps_at(
    placed: &Rows,
    at: &std::collections::HashMap<String, i128>,
) -> Result<Option<(Vec<i64>, Vec<i64>)>, Error> {
    let rows = &placed.rows;
    let y = |r: &lowered_rows::Row| {
        at.get(&format!("$row.{}", r.name))
            .copied()
            .unwrap_or(i128::from(r.offset))
            - i128::from(r.offset)
    };
    let x = |f: &lowered_rows::Frame| {
        at.get(&format!("$frame.{}", f.name))
            .copied()
            .unwrap_or(i128::from(f.offset))
            - i128::from(f.offset)
    };
    if rows.iter().all(|r| y(r) == 0) && placed.frames.iter().all(|f| x(f) == 0) {
        return Ok(None);
    }
    let mut gaps = Vec::new();
    for (u, v) in placed.adjacent() {
        let gap = i128::from(rows[u].envelope.y0) - i128::from(rows[v].envelope.y1) + y(&rows[u])
            - y(&rows[v]);
        gaps.push(gap_held(
            &format!("{} to {}", rows[u].name, rows[v].name),
            gap,
        )?);
    }
    let mut apart = Vec::new();
    for pair in placed.frames.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let gap = i128::from(b.envelope.x0) - i128::from(a.envelope.x1) + x(b) - x(a);
        apart.push(gap_held(
            &format!("frame {} to frame {}", a.name, b.name),
            gap,
        )?);
    }
    Ok(Some((gaps, apart)))
}

/// `rect` moved by `(dx, dy)`, refused where it passes the 64 bits in which
/// a shape holds its rectangle, `what` a pin or an object, in the words of
/// the single-cut pass's refusal (`assembly`'s `moved_rect`).
fn moved_rect(rect: &Rect, (dx, dy): (i128, i128), what: &str) -> Result<Rect, Error> {
    let [x0, y0, x1, y1] = [(rect.x0, dx), (rect.y0, dy), (rect.x1, dx), (rect.y1, dy)]
        .map(|(edge, by)| i128::from(edge) + by);
    match [x0, y0, x1, y1].map(|v| i64::try_from(v).ok()) {
        [Some(x0), Some(y0), Some(x1), Some(y1)] => Ok(Rect::new(x0, y0, x1, y1)),
        _ => Err(refused(format!(
            "{what}: moved with its row to ({}, {})-({}, {}) um, past the 64 bits in which a \
             shape holds its rectangle",
            um(x0),
            um(y0),
            um(x1),
            um(y1)
        ))),
    }
}

/// `pins` and `objects` where the rows `placed` stand `moved`: each that
/// moves with a row by as much as the row, and across by as much as its
/// frame, each refused where it moves past 64 bits. The rows and the frames
/// are paired by their places.
#[allow(clippy::type_complexity)]
fn moved(
    placed: &Rows,
    moved: &Rows,
    pins: &Ordered<String, Shape>,
    objects: &Ordered<String, Object>,
) -> Result<(Ordered<String, Shape>, Ordered<String, Object>), Error> {
    let mut across: Ordered<&str, i128> = Ordered::new();
    for (f, m) in placed.frames.iter().zip(&moved.frames) {
        across.insert(f.name.as_str(), i128::from(m.offset) - i128::from(f.offset));
    }
    let mut by: Ordered<&str, (i128, i128)> = Ordered::new();
    for (r, m) in placed.rows.iter().zip(&moved.rows) {
        by.insert(
            r.name.as_str(),
            (
                across.get(r.frame.as_str()).copied().unwrap_or(0),
                i128::from(m.offset) - i128::from(r.offset),
            ),
        );
    }
    // `row_of` returns a placed row or an anchor's row; decoding checks
    // every anchor against those rows and pairs both placements by name.
    let shift = |row: Option<&str>| {
        row.map_or((0, 0), |r| {
            *by.get(r)
                .unwrap_or_else(|| panic!("moving row {r} has no displacement"))
        })
    };
    let mut windows: Ordered<String, Rect> = Ordered::new();
    for (n, s) in placed.pins.iter() {
        windows.insert(n.clone(), s.rect);
    }
    let mut new_pins = Ordered::new();
    for (name, shape) in pins.iter() {
        let row = row_of(placed, name, &shape.rect, &windows);
        let mut s = shape.clone();
        s.rect = moved_rect(&shape.rect, shift(row), &format!("pin {name}"))?;
        new_pins.insert(name.clone(), s);
    }
    let mut bounds: Ordered<String, Rect> = Ordered::new();
    for (n, o) in placed.objects.iter() {
        bounds.insert(n.clone(), o.rect);
    }
    let mut new_objects = Ordered::new();
    for (name, o) in objects.iter() {
        let row = row_of(placed, name, &o.rect, &bounds);
        let mut moved_object = o.clone();
        moved_object.rect = moved_rect(&o.rect, shift(row), &format!("object {name}"))?;
        new_objects.insert(name.clone(), moved_object);
    }
    Ok((new_pins, new_objects))
}

/// `pins` and `objects` of the rows `given` where `again`, the rows placed
/// again at the gaps that the solve chose, stands them (`moved_again`):
/// each that moves with a row by as much as the row, and across by as much as its
/// frame (`moved`), the rows and the frames paired by their places,
/// which the decoding holds to the first request's, by name. Refused, for
/// the cell `name`, where a row or a frame of `again` stands elsewhere than
/// the solve put it, by `offsets`, the rows' and the frames' by their names
/// (`strays`); and where a pin or an object moves past 64 bits.
#[allow(clippy::type_complexity)]
pub fn moved_again(
    given: &Rows,
    again: &Rows,
    offsets: (&Ordered<String, i64>, &Ordered<String, i64>),
    pins: &Ordered<String, Shape>,
    objects: &Ordered<String, Object>,
    name: &str,
) -> Result<(Ordered<String, Shape>, Ordered<String, Object>), Error> {
    let stray = strays(again, offsets);
    if !stray.is_empty() {
        return Err(refused(format!(
            "{name}: rows {} placed again at the gaps that the solve chose stand elsewhere than \
             it put them, which placing them again moves as a whole",
            stray.join(", ")
        )));
    }
    moved(given, again, pins, objects)
}

/// The rows and the frames of `again`, the rows placed again, that stand
/// elsewhere than the solve put them: the rows' offsets and the frames'
/// across, each by its name, of those whose offsets it decided (`rows`,
/// `frames`); of a row or a frame whose offset they don't give, none.
fn strays(
    again: &Rows,
    (rows, frames): (&Ordered<String, i64>, &Ordered<String, i64>),
) -> Vec<String> {
    let moved = |offsets: &Ordered<String, i64>, name: &String, offset: i64| {
        offsets.get(name).is_some_and(|&at| at != offset)
    };
    let mut found: Vec<String> = again
        .rows
        .iter()
        .filter(|r| moved(rows, &r.name, r.offset))
        .map(|r| r.name.clone())
        .collect();
    found.extend(
        again
            .frames
            .iter()
            .filter(|f| moved(frames, &f.name, f.offset))
            .map(|f| format!("frame {}", f.name)),
    );
    found
}

/// Fixed-offset equivalence classes for row (`y`) and frame (`x`) bases in a
/// solve (`fixed_bases`), distinguishing pairs whose relative translation is
/// fixed (same row/frame, aligned frame rows, or non-free pass) from pairs
/// separated by free row or frame gaps.
#[derive(Clone, Debug, Default)]
pub struct FixedBases {
    x_groups: BTreeMap<String, (usize, i128)>,
    y_groups: BTreeMap<String, (usize, i128)>,
}

impl FixedBases {
    /// Returns `Some(offset_b - offset_a)` when `base_a` and `base_b` have a
    /// fixed relative translation along `axis` (`"x"` or `"y"`), or `None` when
    /// their relative offset is still free to move in the solve.
    pub fn fixed_delta(&self, axis: &str, base_a: &str, base_b: &str) -> Option<i128> {
        if base_a == base_b {
            return Some(0);
        }
        let map = if axis == "x" {
            &self.x_groups
        } else {
            &self.y_groups
        };
        let (ga, oa) = map.get(base_a)?;
        let (gb, ob) = map.get(base_b)?;
        if ga == gb { Some(*ob - *oa) } else { None }
    }
}

/// Computes fixed-offset equivalence classes for row (`y`) and frame (`x`)
/// base variables given `placed` rows and the solve's `free_rows` variables.
///
/// Two bases belong to the same fixed group when:
/// - they are identical (including `"$zero"`),
/// - `free_rows` is empty (every row and frame is fixed at its placed offset),
/// - neither variable is in `free_rows`, or
/// - they are coupled by a frame vertical alignment link (`Rows::align_links`).
pub fn fixed_bases(placed: Option<&Rows>, free_rows: &[String]) -> Result<FixedBases, String> {
    let free: BTreeSet<&str> = free_rows.iter().map(String::as_str).collect();
    let mut x_groups: BTreeMap<String, (usize, i128)> = BTreeMap::new();
    let mut y_groups: BTreeMap<String, (usize, i128)> = BTreeMap::new();
    x_groups.insert("$zero".to_string(), (0, 0));
    y_groups.insert("$zero".to_string(), (0, 0));

    let Some(placed) = placed else {
        return Ok(FixedBases { x_groups, y_groups });
    };

    // Frame x bases: non-free frames stay fixed to `$zero`; free frames get their own group.
    let mut next_x_group = 1usize;
    for f in &placed.frames {
        let var = format!("$frame.{}", f.name);
        if free.is_empty() || !free.contains(var.as_str()) {
            x_groups.insert(var, (0, i128::from(f.offset)));
        } else {
            x_groups.insert(var, (next_x_group, i128::from(f.offset)));
            next_x_group += 1;
        }
    }

    // Row y bases: build connected components from non-free rows (anchored to `$zero`)
    // and frame vertical alignment links (`align_links`).
    let mut adj: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut offsets: BTreeMap<String, i128> = BTreeMap::new();
    offsets.insert("$zero".to_string(), 0);
    for r in &placed.rows {
        let var = format!("$row.{}", r.name);
        offsets.insert(var.clone(), i128::from(r.offset));
        if free.is_empty() || !free.contains(var.as_str()) {
            adj.entry("$zero".to_string())
                .or_default()
                .push(var.clone());
            adj.entry(var).or_default().push("$zero".to_string());
        }
    }
    if !placed.frames.is_empty() {
        for (_, _, k, first) in placed.align_links()? {
            let a = format!("$row.{}", placed.rows[first].name);
            let b = format!("$row.{}", placed.rows[k].name);
            adj.entry(a.clone()).or_default().push(b.clone());
            adj.entry(b).or_default().push(a);
        }
    }

    let mut next_y_group = 0usize;
    let all_y: Vec<String> = std::iter::once("$zero".to_string())
        .chain(placed.rows.iter().map(|r| format!("$row.{}", r.name)))
        .collect();
    for start in all_y {
        if y_groups.contains_key(&start) {
            continue;
        }
        let group = next_y_group;
        next_y_group += 1;
        let mut stack = vec![start];
        while let Some(cur) = stack.pop() {
            if y_groups.contains_key(&cur) {
                continue;
            }
            let off = offsets.get(&cur).copied().unwrap_or(0);
            y_groups.insert(cur.clone(), (group, off));
            if let Some(neighbors) = adj.get(&cur) {
                for nxt in neighbors {
                    if !y_groups.contains_key(nxt) {
                        stack.push(nxt.clone());
                    }
                }
            }
        }
    }
    Ok(FixedBases { x_groups, y_groups })
}

#[cfg(test)]
#[path = "row_places_tests.rs"]
mod tests;
