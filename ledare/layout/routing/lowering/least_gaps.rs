//! The room that a lowering that can't hold reports. The sets of gaps
//! between the rows that the statements hold equal (`stated_alike`), which
//! the passes' preamble reads, and those gaps held equal in the solve
//! (`held_alike`), which the discovery states (decisions/
//! routing.md, "Gaps held equal are a statement by the rows'
//! names, ..."); and the least gaps between the native rows, and between
//! frames side by side, at which a lowering's constraints hold
//! (`lowest_room`), and the room that a failed lowering reports
//! (`reported`), each solved by the Constraints that it is given, freed,
//! their accesses' bounds made again with the rows free ("A lowering that
//! can't hold on native rows says what room between them it needs"). A
//! gap that the room gives past the 64 bits in which its message holds it
//! is refused before the room holds it. The search answers a conflict of
//! its relations, and what leaves its gaps undetermined, with a room of
//! none; it ends at any other failure, a refusal of the request among them,
//! which is the room's entry's (`Failed`).

use std::collections::{BTreeSet, HashMap};

use conflicts::Conflict;
use constraints::Constraints;
use graph_rows::Lanes;
use lowered_rows::Rows;
use metric::{Error, Solver};
use placed::Align;
use results::{FrameGap, Room, RowGap, Undetermined};
use statements::Stated;

/// The sets of gaps between `placed`'s rows that `stated` holds equal
/// (`Alike`), each gap by its place in `Rows.adjacent`, the sets and the
/// gaps in each in the order stated: what `held_alike` and the rows'
/// places hold equal; none where the rows aren't native (`stated_alike`).
/// A LayoutError's words where a gap isn't two adjacent rows of one frame.
pub fn stated_alike(placed: Option<&Rows>, stated: &[Stated]) -> Result<Vec<Vec<usize>>, String> {
    let Some(placed) = placed else {
        return Ok(Vec::new());
    };
    let names: Vec<&str> = placed.rows.iter().map(|r| r.name.as_str()).collect();
    // Of a pair of rows' names that two gaps share, the later's place, as
    // a later entry replaces an earlier.
    let index: HashMap<(&str, &str), usize> = placed
        .adjacent()
        .into_iter()
        .enumerate()
        .map(|(k, (u, v))| ((names[u], names[v]), k))
        .collect();
    let mut found = Vec::new();
    for statement in stated {
        let Stated::Alike(alike) = statement else {
            continue;
        };
        let mut gaps = Vec::new();
        for (upper, lower) in &alike.gaps {
            let Some(&k) = index.get(&(upper.as_str(), lower.as_str())) else {
                return Err(format!(
                    "{alike}: {upper} and {lower} aren't two adjacent rows of one frame, the \
                     first above the second"
                ));
            };
            gaps.push(k);
        }
        found.push(gaps);
    }
    Ok(found)
}

/// Each set of `alike`'s gaps between `placed`'s rows (by their place in
/// `Rows.adjacent`) held equal in `freed`, whose variables `names` are the
/// rows' offsets (`held_alike`): a gap is the difference of its two rows'
/// offsets and what it was placed at beyond it, so two gaps equal are a
/// relation of four offsets, of the rows that no relation frees as of
/// those that it does. A pinned gap among them is held as placed, so the
/// others are held to it. Its constant exact, as the sums and differences
/// of the request's coordinates are held.
pub fn held_alike<S: Solver + Clone>(
    freed: &mut Constraints<S>,
    placed: &Rows,
    names: &[String],
    alike: &[Vec<usize>],
) -> Result<(), Error> {
    let rows = &placed.rows;
    let adjacent = placed.adjacent();
    let gap = |k: usize| {
        let (u, v) = adjacent[k];
        let (upper, lower) = (&rows[u], &rows[v]);
        let apart = i128::from(upper.envelope.y0) - i128::from(lower.envelope.y1);
        let named = format!("{} to {}", upper.name, lower.name);
        (
            u,
            v,
            apart - i128::from(upper.offset) + i128::from(lower.offset),
            named,
        )
    };
    for images in alike {
        let (u, v, c, named) = gap(images[0]);
        for &k in &images[1..] {
            let (u2, v2, c2, image) = gap(k);
            freed.summed(
                &[
                    (names[u].clone(), 1),
                    (names[v].clone(), -1),
                    (names[u2].clone(), -1),
                    (names[v2].clone(), 1),
                ],
                c2 - c,
                &format!(
                    "the gap {named} as wide as {image}, its image under the picture's symmetry"
                ),
                &[],
            )?;
        }
    }
    Ok(())
}

/// Why the room couldn't be found, out of its entry: a refusal of the
/// request in its words (a `LayoutError`), as a value of the request's past
/// the 64 bits in which a message holds it, the frames' alignment that
/// can't be read or an access's bound that can't be made; the metric's
/// failure where it isn't the room's to give, a refusal of the request
/// among them, a fault, a work limit or the budget run out, or a relation
/// of the rows contradicted outside the room's solve; or the rules'. No
/// search goes on past one, as more room can't cure it
/// (decisions/routing.md, "A room's search and its builds go on
/// only past a conflict of the constraints, ...").
#[derive(Clone, Debug, PartialEq)]
pub enum Failed {
    Layout(String),
    Metric(Error),
    Rules(tech::Error),
}

impl From<Error> for Failed {
    fn from(error: Error) -> Failed {
        Failed::Metric(error)
    }
}

/// A lowering's constraints as the room reads them: the constraints, how
/// many of what they were given came before the accesses' bounds, and what
/// those bounds read, which are made again with the rows free.
pub struct Made<'a, S: Solver + Clone> {
    pub constraints: &'a Constraints<S>,
    pub given: usize,
    pub lanes: Lanes<'a>,
}

/// The room that an error reports (`reported`): with the gaps that the
/// layout pins held, where it lets some widen and that fits; else with
/// every gap free, which says what pinned gap to free; each set of `alike`
/// held equal either way.
pub fn reported<S: Solver + Clone>(
    found: &Made<'_, S>,
    placed: &Rows,
    conflict: &Conflict,
    alike: &[Vec<usize>],
) -> Result<Option<Room>, Failed> {
    if placed.any_free() {
        let held = room(found, placed, conflict, true, alike)?;
        if let Some(held) = held
            && held.widens()
        {
            return Ok(Some(held));
        }
    }
    room(found, placed, conflict, false, alike)
}

/// What room between the `placed` rows the constraints need for their
/// `conflict`: none to report where the rows are fewer than two or the
/// conflict relates nothing across the rows; else the least gaps at which
/// they can hold (`lowest_room`). With `hold`, the gaps that the layout
/// pins stay as they are.
fn room<S: Solver + Clone>(
    found: &Made<'_, S>,
    placed: &Rows,
    conflict: &Conflict,
    hold: bool,
    alike: &[Vec<usize>],
) -> Result<Option<Room>, Failed> {
    if placed.rows.len() < 2 {
        return Ok(None);
    }
    if !across_rows(conflict, !placed.frames.is_empty()) {
        return Ok(None);
    }
    lowest_room(found, placed, hold, alike)
}

/// Whether `conflict` relates coordinates across native rows, which the
/// gaps between them change (`across_rows`): a y, or the cell's top or
/// bottom edge; and where frames stand side by side (`framed`), an x, or
/// the cell's left or right edge. It reads each term's axis and edge, not
/// its variable's name.
pub fn across_rows(conflict: &Conflict, framed: bool) -> bool {
    conflict.rows.iter().any(|row| {
        row.axes().into_iter().zip(row.edges()).any(|(axis, edge)| {
            axis == "y"
                || edge == "top"
                || edge == "bottom"
                || (framed && (axis == "x" || edge == "left" || edge == "right"))
        })
    })
}

/// What the room's solve gives of `error`, in `lowest_room` and
/// `frames_room`: a conflict, the one failure that more room could cure,
/// the room of none, which says what can't hold whatever the gaps; what
/// leaves the gaps undetermined, the room of none that says why; any other
/// failure, a refusal of the request, a fault, a work limit or the budget
/// run out, raised, as the rules' failure is: none is the room's to give,
/// and a room or none given past it would say nothing of it.
fn unsolved(error: Error, framed: bool) -> Result<Option<Room>, Failed> {
    let none = |conflict: Option<Conflict>, undetermined: Option<Undetermined>| Room {
        gaps: None,
        of: String::new(),
        conflict,
        frames: Vec::new(),
        framed,
        undetermined,
    };
    match error {
        Error::Constraint { conflict, .. } => Ok(Some(none(conflict.map(|c| *c), None))),
        Error::Unanchored(names) => Ok(Some(none(None, Some(Undetermined { names: Some(names) })))),
        Error::BoxDependent(_) => Ok(Some(none(None, Some(Undetermined { names: None })))),
        error => Err(Failed::Metric(error)),
    }
}

/// What the room's solve gives of the accesses' bounds' `error`, as
/// `unsolved` gives the solve's: native metal that obstructs an access's
/// lane with the rows free, an UnspecifiedGeometry, the room of none, as no
/// gaps prove the lane clear; a refusal of theirs, raised, as the rules'
/// failure is.
fn unbounded(error: graph_rows::Error, framed: bool) -> Result<Option<Room>, Failed> {
    match error {
        graph_rows::Error::Geometry(_) => Ok(Some(Room {
            gaps: None,
            of: String::new(),
            conflict: None,
            frames: Vec::new(),
            framed,
            undetermined: None,
        })),
        graph_rows::Error::Layout(text) => Err(Failed::Layout(text)),
        graph_rows::Error::Constraint(error) => unsolved(error, framed),
        graph_rows::Error::Rules(error) => Err(Failed::Rules(error)),
    }
}

/// The relations of `found` that the room solves, with the variables
/// `free` free (`Constraints::freed`): none where they contradict each
/// other freed, as they didn't pinned, a conflict that gives no room; any
/// other failure raised, as `unsolved` raises it, a refusal of a value that
/// freeing them takes past 64 bits among them.
fn freed<S: Solver + Clone>(
    found: &Made<'_, S>,
    free: &[String],
) -> Result<Option<Constraints<S>>, Failed> {
    match found.constraints.freed(free, Some(found.given)) {
        Ok(freed) => Ok(Some(freed)),
        Err(Error::Constraint { .. }) => Ok(None),
        Err(error) => Err(Failed::Metric(error)),
    }
}

/// `value`, a gap of the room's, where its message holds it, in 64 bits:
/// refused past them, before a `RowGap` or a `FrameGap` holds it, a value
/// derived from the request that the lowering doesn't take.
fn gap_held(between: &str, value: i128) -> Result<i64, Failed> {
    i64::try_from(value).map_err(|_| {
        Failed::Layout(format!(
            "the gap {between}: {value} nm, past the 64 bits in which its message holds it"
        ))
    })
}

/// The least gaps at which the constraints of `found` hold (`lowest_room`),
/// as `room` finds them, whether or not they hold as the rows are placed,
/// and each set of `alike` equal: the rows' offsets freed, the bottom row's
/// kept where it is, each gap at least as wide as placed and, with `hold`,
/// those that the layout pins as they are, and each transistor row within
/// the latch-up distance of the tap rows that hold it; the top row as low
/// as it can be, then each row in turn from the bottom up. Where frames
/// stand side by side, `frames_room`'s. Refused where no frames stand and
/// the rows are of two frames, which aren't one stack (`Rows::one_stack`).
pub fn lowest_room<S: Solver + Clone>(
    found: &Made<'_, S>,
    placed: &Rows,
    hold: bool,
    alike: &[Vec<usize>],
) -> Result<Option<Room>, Failed> {
    if !placed.frames.is_empty() {
        return frames_room(found, placed, hold, alike);
    }
    if placed.rows.len() < 2 {
        return Ok(None);
    }
    // The room frees the rows as one stack, each two neighbours a gap, each
    // with its statement; but the rows' gaps, which `stated` lists, pair
    // only neighbours of one frame, so rows of two frames would take a
    // gap's statement for another pair's and leave pairs out, or, where it
    // lists none, report a gap between two frames' rows, which no statement
    // of the layout's gives.
    placed.one_stack().map_err(Failed::Layout)?;
    let rows = &placed.rows;
    let names: Vec<String> = rows.iter().map(|r| format!("$row.{}", r.name)).collect();
    let Some(mut freed) = freed(found, &names[..names.len() - 1])? else {
        return Ok(None);
    };
    let mut free = placed.free();
    if free.is_empty() {
        free = vec![false; rows.len() - 1];
    }
    let pairs = || {
        rows.iter()
            .zip(&rows[1..])
            .zip(names.iter().zip(&names[1..]))
            .zip(&free)
            .map(|(((upper, lower), (u, v)), loose)| (upper, lower, u, v, *loose))
    };
    for (upper, lower, u, v, loose) in pairs() {
        let apart = i128::from(upper.offset) - i128::from(lower.offset);
        let between = format!("{} above {}", upper.name, lower.name);
        freed.add(
            v,
            u,
            apart,
            &format!("{between} at least as far as placed"),
            &[],
            "",
        )?;
        if hold && !loose {
            freed.add(
                u,
                v,
                -apart,
                &format!("{between} as placed, pinned"),
                &[],
                "",
            )?;
        }
    }
    for reach in &placed.reaches {
        freed.add(
            &format!("$row.{}", reach.upper),
            &format!("$row.{}", reach.lower),
            -i128::from(reach.most),
            &reach.reason,
            &[],
            "",
        )?;
    }
    if let Err(error) = held_alike(&mut freed, placed, &names, alike) {
        return unsolved(error, false);
    }
    let edges = match graph_rows::access_bounds(&found.lanes, &mut freed, None, None) {
        Ok((edges, _)) => edges,
        Err(error) => return unbounded(error, false),
    };
    for e in &edges {
        if let Err(error) = freed.add(&e.before, &e.after, e.distance, &e.reason, &e.names, "") {
            return unsolved(error, false);
        }
    }
    let bottom_up: Vec<String> = names[..names.len() - 1].iter().rev().cloned().collect();
    let lowest = match freed.lowest(&bottom_up, true) {
        Ok(found) => found,
        Err(error) => return unsolved(error, false),
    };
    let mut at: HashMap<&str, i128> = lowest.iter().map(|(n, v)| (n.as_str(), *v)).collect();
    let last = rows.last().expect("two rows");
    at.insert(names[names.len() - 1].as_str(), i128::from(last.offset));
    // `lowest` returns each named row but the last, placed explicitly above.
    let value = |name: &str| {
        *at.get(name)
            .unwrap_or_else(|| panic!("the least room omits row or frame variable {name}"))
    };
    let mut gaps = Vec::new();
    for (upper, lower, u, v, loose) in pairs() {
        let between = format!("{} to {}", upper.name, lower.name);
        let apart = i128::from(upper.envelope.y0) - i128::from(lower.envelope.y1);
        let least =
            apart + (value(u) - i128::from(upper.offset)) - (value(v) - i128::from(lower.offset));
        gaps.push(RowGap {
            upper: upper.name.clone(),
            lower: lower.name.clone(),
            placed: gap_held(&between, apart)?,
            least: gap_held(&between, least)?,
            free: loose,
            frame: String::new(),
        });
    }
    Ok(Some(Room {
        gaps: Some(gaps),
        of: String::new(),
        conflict: None,
        frames: Vec::new(),
        framed: false,
        undetermined: None,
    }))
}

/// `lowest_room` where frames stand side by side: each frame's rows'
/// offsets freed but its aligned row's, held where it stands, and each
/// frame's offset across freed but the first's, each gap between the
/// frames at least as wide as placed; with `hold`, the gaps that the
/// layout pins stay as they are. The least gaps: the frames' span the
/// least, then their width, then each row in turn, from the aligned row
/// on, as near it as it can be, then each frame as far left as it can be.
fn frames_room<S: Solver + Clone>(
    found: &Made<'_, S>,
    placed: &Rows,
    hold: bool,
    alike: &[Vec<usize>],
) -> Result<Option<Room>, Failed> {
    let rows = &placed.rows;
    let names: Vec<String> = rows.iter().map(|r| format!("$row.{}", r.name)).collect();
    let top = matches!(placed.align, Some(Align::Top));
    let bottom = matches!(placed.align, Some(Align::Bottom));
    let mut own: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, r) in rows.iter().enumerate() {
        own.entry(r.frame.as_str()).or_default().push(i);
    }
    let aligned_rows = placed.aligned().map_err(Failed::Layout)?;
    let aligned: HashMap<&str, usize> = placed
        .frames
        .iter()
        .map(|f| f.name.as_str())
        .zip(aligned_rows.iter().copied())
        .collect();
    let kept: BTreeSet<usize> = aligned_rows.iter().copied().collect();
    let frames: Vec<String> = placed
        .frames
        .iter()
        .map(|f| format!("$frame.{}", f.name))
        .collect();
    let mut free: Vec<String> = names
        .iter()
        .enumerate()
        .filter(|(i, _)| !kept.contains(i))
        .map(|(_, n)| n.clone())
        .collect();
    free.extend(frames[1..].iter().cloned());
    let Some(mut freed) = freed(found, &free)? else {
        return Ok(None);
    };
    frames_held(&mut freed, placed, &names, &kept, hold)?;
    let ties = frames_span_least(&mut freed, placed, &own, &aligned, &names, &frames)?;
    let span: Vec<(String, i64)> = if top {
        vec![("$floor".into(), -1)]
    } else if bottom {
        vec![("$ceiling".into(), 1)]
    } else {
        vec![("$ceiling".into(), 1), ("$floor".into(), -1)]
    };
    if let Err(error) = held_alike(&mut freed, placed, &names, alike) {
        return unsolved(error, true);
    }
    let edges = match graph_rows::access_bounds(&found.lanes, &mut freed, None, None) {
        Ok((edges, _)) => edges,
        Err(error) => return unbounded(error, true),
    };
    for e in &edges {
        if let Err(error) = freed.add(&e.before, &e.after, e.distance, &e.reason, &e.names, "") {
            return unsolved(error, true);
        }
    }
    let least = match freed.least(&span, &[("$width".into(), 1)], &ties) {
        Ok(found) => found,
        Err(error) => return unsolved(error, true),
    };
    let mut values: HashMap<String, i128> = least.into_iter().collect();
    for &i in &kept {
        values.insert(names[i].clone(), i128::from(rows[i].offset));
    }
    values.insert(frames[0].clone(), i128::from(placed.frames[0].offset));
    let (gaps, between) = frames_gaps(placed, &names, &values)?;
    Ok(Some(Room {
        gaps: Some(gaps),
        of: String::new(),
        conflict: None,
        frames: between,
        framed: true,
        undetermined: None,
    }))
}

/// Which gaps between the rows a lowering may widen, each gap of rows
/// that the layout states none of pinned, as the decoding and the passes
/// read it: where the list is empty, each gap of `Rows.adjacent` is
/// pinned. The decoding refuses a stated list of another length.
fn stated_free(placed: &Rows) -> Vec<bool> {
    let free = placed.free();
    if free.is_empty() {
        vec![false; placed.adjacent().len()]
    } else {
        free
    }
}

/// `freed`, the relations of frames side by side with their rows' and
/// frames' offsets freed, with each frame's aligned row held where it
/// stands (`kept`), each gap between the rows and between the frames at
/// least as wide as placed and, with `hold`, those that the layout pins as
/// they are, a gap of rows that the layout states none of pinned, and the
/// rows' latch-up reaches.
fn frames_held<S: Solver + Clone>(
    freed: &mut Constraints<S>,
    placed: &Rows,
    names: &[String],
    kept: &BTreeSet<usize>,
    hold: bool,
) -> Result<(), Failed> {
    let rows = &placed.rows;
    // In the rows' order, which the room's rows keep: frame by frame.
    for &i in kept {
        let why = "the alignment, where it stands";
        let at = i128::from(rows[i].offset);
        freed.add("$zero", &names[i], at, why, &[], "")?;
        freed.add(&names[i], "$zero", -at, why, &[], "")?;
    }
    let adjacent = placed.adjacent();
    let free = stated_free(placed);
    for (&(u, v), &loose) in adjacent.iter().zip(&free) {
        let (upper, lower) = (&rows[u], &rows[v]);
        let apart = i128::from(upper.offset) - i128::from(lower.offset);
        let between = format!("{} above {}", upper.name, lower.name);
        freed.add(
            &names[v],
            &names[u],
            apart,
            &format!("{between} at least as far as placed"),
            &[],
            "",
        )?;
        if hold && !loose {
            freed.add(
                &names[u],
                &names[v],
                -apart,
                &format!("{between} as placed, pinned"),
                &[],
                "",
            )?;
        }
    }
    let frames_free = placed.frames_free();
    assert_eq!(
        placed.frames.len() - 1,
        frames_free.len(),
        "a gap of each two frames"
    );
    for (pair, &loose) in placed.frames.windows(2).zip(&frames_free) {
        let (a, b) = (&pair[0], &pair[1]);
        let apart = i128::from(b.offset) - i128::from(a.offset);
        let between = format!("frame {} right of frame {}", b.name, a.name);
        let (fa, fb) = (format!("$frame.{}", a.name), format!("$frame.{}", b.name));
        // Each record names the offset of the frame that it moves, which a
        // client places (diagram.py's `variables`).
        freed.add(
            &fa,
            &fb,
            apart,
            &format!("{between} at least as far as placed"),
            std::slice::from_ref(&fb),
            "",
        )?;
        if hold && !loose {
            freed.add(
                &fb,
                &fa,
                -apart,
                &format!("{between}, pinned"),
                std::slice::from_ref(&fb),
                "",
            )?;
        }
    }
    for reach in &placed.reaches {
        freed.add(
            &format!("$row.{}", reach.upper),
            &format!("$row.{}", reach.lower),
            -i128::from(reach.most),
            &reach.reason,
            &[],
            "",
        )?;
    }
    Ok(())
}

/// `freed` with the frames' span, from the aligned rows to the furthest of
/// the others' envelopes, below them and above them, and their width, to
/// the last frame's envelope; and the ties by which their least gaps are
/// taken: each row from its frame's aligned one on, as near it as it can
/// be, then each frame but the first.
fn frames_span_least<S: Solver + Clone>(
    freed: &mut Constraints<S>,
    placed: &Rows,
    own: &HashMap<&str, Vec<usize>>,
    aligned: &HashMap<&str, usize>,
    names: &[String],
    frames: &[String],
) -> Result<Vec<String>, Failed> {
    let rows = &placed.rows;
    let top = matches!(placed.align, Some(Align::Top));
    let bottom = matches!(placed.align, Some(Align::Bottom));
    let mut ties: Vec<String> = Vec::new();
    for f in &placed.frames {
        // Every frame holds a row and its aligned one, which the alignment
        // refused otherwise (`Rows::aligned`).
        let indices = &own[f.name.as_str()];
        if !bottom {
            let lowest = &rows[*indices.last().expect("a frame's row")];
            freed.add(
                "$floor",
                &format!("$row.{}", lowest.name),
                i128::from(lowest.offset) - i128::from(f.envelope.y0),
                "the frames' span",
                &[],
                "",
            )?;
        }
        if !top {
            let upper = &rows[indices[0]];
            freed.add(
                &format!("$row.{}", upper.name),
                "$ceiling",
                i128::from(f.envelope.y1) - i128::from(upper.offset),
                "the frames' span",
                &[],
                "",
            )?;
        }
        // Each row as near the aligned one as it can be, from it on: below
        // it, as high as it can be, its image as low; above it, as low.
        let at = indices
            .iter()
            .position(|&i| i == aligned[f.name.as_str()])
            .expect("the frame's aligned row");
        for &i in &indices[at + 1..] {
            let high = format!("$high.{}", rows[i].name);
            freed.reflected(&high, &names[i], 0, "a row's height", &[], &[], "")?;
            ties.push(high);
        }
        if at > 0 {
            ties.extend(indices[..at].iter().rev().map(|&i| names[i].clone()));
        }
    }
    let last = placed.frames.last().expect("frames side by side");
    freed.add(
        &frames[frames.len() - 1],
        "$width",
        i128::from(last.envelope.x1) - i128::from(last.offset),
        "the frames' width",
        &[],
        "",
    )?;
    ties.extend(frames[1..].iter().cloned());
    Ok(ties)
}

/// The gaps between each frame's rows and between the frames, left to
/// right, as placed and where `values`, the least room's, put them, each
/// refused past the 64 bits in which its message holds it.
fn frames_gaps(
    placed: &Rows,
    names: &[String],
    values: &HashMap<String, i128>,
) -> Result<(Vec<RowGap>, Vec<FrameGap>), Failed> {
    let rows = &placed.rows;
    // The room's solve registers every row and frame variable in `names`.
    let value = |name: &str| {
        *values
            .get(name)
            .unwrap_or_else(|| panic!("the least room omits row or frame variable {name}"))
    };
    let mut gaps = Vec::new();
    for (&(u, v), loose) in placed.adjacent().iter().zip(stated_free(placed)) {
        let (upper, lower) = (&rows[u], &rows[v]);
        let between = format!("{} to {}", upper.name, lower.name);
        let apart = i128::from(upper.envelope.y0) - i128::from(lower.envelope.y1);
        let least = apart + (value(&names[u]) - i128::from(upper.offset))
            - (value(&names[v]) - i128::from(lower.offset));
        gaps.push(RowGap {
            upper: upper.name.clone(),
            lower: lower.name.clone(),
            placed: gap_held(&between, apart)?,
            least: gap_held(&between, least)?,
            free: loose,
            frame: upper.frame.clone(),
        });
    }
    let mut between = Vec::new();
    for (pair, loose) in placed.frames.windows(2).zip(placed.frames_free()) {
        let (a, b) = (&pair[0], &pair[1]);
        let named = format!("frame {} to frame {}", a.name, b.name);
        let apart = i128::from(b.envelope.x0) - i128::from(a.envelope.x1);
        let least = apart + (value(&format!("$frame.{}", b.name)) - i128::from(b.offset))
            - (value(&format!("$frame.{}", a.name)) - i128::from(a.offset));
        between.push(FrameGap {
            left: a.name.clone(),
            right: b.name.clone(),
            placed: gap_held(&named, apart)?,
            least: gap_held(&named, least)?,
            free: loose,
        });
    }
    Ok((gaps, between))
}

#[cfg(test)]
#[path = "least_gaps_tests.rs"]
mod tests;
