// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The room that a lowering that can't hold reports. The sets of gaps
//! between the rows that the statements hold equal (`stated_alike`), which
//! the passes' preamble reads, and those gaps held equal in the solve
//! (`held_alike`), which the discovery states (decisions/
//! routing.md, "Gaps held equal are a statement by the rows'
//! names, ..."); and the least gaps between the native rows, and between
//! frames side by side, at which a lowering's constraints hold, by one
//! solve, the rows where no frames stand being one frame (`lowest_room`),
//! and the room that a failed lowering reports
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
use placed::{Align, Gap};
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
/// layout pins held, where `hold_pinned` holds (a lowering that was not
/// allowed to widen free gaps) and the layout lets some widen and that fits;
/// else with every gap free, which says what pinned gap to free; each set of
/// `alike` held equal either way.
pub fn reported<S: Solver + Clone>(
    found: &Made<'_, S>,
    placed: &Rows,
    conflict: &Conflict,
    alike: &[Vec<usize>],
    hold_pinned: bool,
) -> Result<Option<Room>, Failed> {
    reported_for(found, placed, conflict, alike, hold_pinned, false)
}

/// Like [`reported`], additionally offering a room when `allow_offsets` is set
/// (requests with `Placed.bound_lines`, which can constrain `$row.*` /
/// `$frame.*` offsets directly or produce an empty-terms all-pinned sum row).
pub fn reported_for<S: Solver + Clone>(
    found: &Made<'_, S>,
    placed: &Rows,
    conflict: &Conflict,
    alike: &[Vec<usize>],
    hold_pinned: bool,
    allow_offsets: bool,
) -> Result<Option<Room>, Failed> {
    if hold_pinned && placed.any_free() {
        let held = room(found, placed, conflict, true, alike, allow_offsets)?;
        if let Some(held) = held
            && held.widens()
        {
            return Ok(Some(held));
        }
    }
    room(found, placed, conflict, false, alike, allow_offsets)
}

/// What room between the `placed` rows the constraints need for their
/// `conflict`: none to report where the rows are fewer than two or the
/// conflict relates nothing across the rows (or row/frame offsets when
/// `allow_offsets` is set); else the least gaps at which they can hold
/// (`lowest_room`). With `hold`, the gaps that the layout pins stay as they
/// are.
fn room<S: Solver + Clone>(
    found: &Made<'_, S>,
    placed: &Rows,
    conflict: &Conflict,
    hold: bool,
    alike: &[Vec<usize>],
    allow_offsets: bool,
) -> Result<Option<Room>, Failed> {
    if placed.rows.len() < 2 {
        return Ok(None);
    }
    let framed = !placed.frames.is_empty();
    let eligible = if allow_offsets {
        room_asked(conflict, framed) || conflict.rows.iter().any(|row| row.terms.is_empty())
    } else {
        across_rows(conflict, framed)
    };
    if !eligible {
        return Ok(None);
    }
    lowest_room(found, placed, hold, alike)
}

/// Whether `conflict` relates coordinates across native rows (`across_rows`)
/// or directly names a row offset (`$row.`) or, where frames stand side by
/// side, a frame offset (`$frame.`), which widening gaps can move
/// (`room_asked`).
fn room_asked(conflict: &Conflict, framed: bool) -> bool {
    across_rows(conflict, framed)
        || conflict.rows.iter().any(|row| {
            row.terms
                .iter()
                .any(|(n, _)| n.starts_with("$row.") || (framed && n.starts_with("$frame.")))
        })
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

/// What the room's solve gives of `error`, in `lowest_room`, of frames side
/// by side (`framed`) or not: a conflict, the one failure that more room
/// could cure, the room of none, which says what can't hold whatever the
/// gaps; what leaves the gaps undetermined, the room of none that says
/// why; any other failure, a refusal of the request, a fault, a work limit
/// or the budget run out, raised, as the rules' failure is: none is the
/// room's to give, and a room or none given past it would say nothing of
/// it.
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
/// and each set of `alike` equal, of frames side by side as of the rows
/// where no frames stand, which are one frame (`framing`): every row's
/// offset freed but the first frame's bottom row, held where it stands, and
/// each frame's offset across freed but the first's; each gap between the
/// rows and between the frames at least as wide as placed, but a free gap
/// between a passive row's bound's two rows at least its least and its
/// stated least, the bound itself held (`Rows.beyond`), and, with `hold`,
/// those that the layout pins as they are; and each transistor row within
/// the latch-up distance of the tap rows that hold it. The least
/// gaps: the frames' span the least, then their width, then each frame's
/// gaps from the bottom up, then each frame as far left as it can be; of
/// one stack, its top row as low as it can be, then each row in turn from
/// the bottom up. None where no frames stand and the rows are fewer than
/// two, which no gap parts.
pub fn lowest_room<S: Solver + Clone>(
    found: &Made<'_, S>,
    placed: &Rows,
    hold: bool,
    alike: &[Vec<usize>],
) -> Result<Option<Room>, Failed> {
    let framed = !placed.frames.is_empty();
    if !framed && placed.rows.len() < 2 {
        return Ok(None);
    }
    let free = room_free(placed)?;
    let Some(mut freed) = freed(found, &free)? else {
        return Ok(None);
    };
    least_room(&mut freed, placed, hold, alike, Some(&found.lanes))
}

/// The variables of the rows' and the frames' offsets that the room's
/// solve frees (`room_free`), as `lowest_room` frees them: each row's but
/// the first frame's bottom row (matching `row_places::frames_free` and
/// `place_frames`), and each frame's across but the first's. Refused as
/// `framing` refuses the rows.
pub fn room_free(placed: &Rows) -> Result<Vec<String>, Failed> {
    let framing = framing(placed)?;
    let kept = kept_rows(&framing);
    let mut free: Vec<String> = placed
        .rows
        .iter()
        .enumerate()
        .filter(|(i, _)| !kept.contains(i))
        .map(|(_, r)| format!("$row.{}", r.name))
        .collect();
    free.extend(
        placed
            .frames
            .iter()
            .skip(1)
            .map(|f| format!("$frame.{}", f.name)),
    );
    Ok(free)
}

/// The rows that the room's solve holds where they stand, by their place
/// (`kept_rows`): always the first frame's bottom row (the single stack's
/// bottom row where no frames stand), matching `row_places::frames_free`
/// so that absolute y coordinates live in the same coordinate frame across
/// single-cut, decide, draw, and room discovery.
fn kept_rows(framing: &Framing<'_>) -> BTreeSet<usize> {
    framing
        .stacks
        .first()
        .and_then(|s| s.rows.last().copied())
        .into_iter()
        .collect()
}

/// `lowest_room` of relations whose rows' and frames' offsets `room_free`
/// already frees (`least_room`): the gaps held as `lowest_room` holds them,
/// with `hold` those that the layout pins as they are, the frames' links,
/// span and width, each set of `alike` equal, and, where `lanes` gives
/// them, the accesses' bounds made again with the rows free; then the least
/// gaps at which they hold. A graph of sites' room gives no `lanes`, as its
/// build made its accesses' bounds with those rows free already
/// (site_decide.rs's `built`). `freed` keeps what the room added to it, so
/// that a conflict of it can be explained on the rows that it was found on.
pub fn least_room<S: Solver + Clone>(
    freed: &mut Constraints<S>,
    placed: &Rows,
    hold: bool,
    alike: &[Vec<usize>],
    lanes: Option<&Lanes<'_>>,
) -> Result<Option<Room>, Failed> {
    let framed = !placed.frames.is_empty();
    if !framed && placed.rows.len() < 2 {
        return Ok(None);
    }
    let framing = framing(placed)?;
    let rows = &placed.rows;
    let names: Vec<String> = rows.iter().map(|r| format!("$row.{}", r.name)).collect();
    let kept = kept_rows(&framing);
    let frames: Vec<String> = placed
        .frames
        .iter()
        .map(|f| format!("$frame.{}", f.name))
        .collect();
    gaps_held(freed, placed, &names, &kept, hold)?;
    if framed {
        let links = placed.align_links().map_err(Failed::Layout)?;
        for (_, _, k, reference) in links {
            let apart = i128::from(rows[k].offset) - i128::from(rows[reference].offset);
            let why = format!(
                "frame {}'s {} aligned with frame {}'s {}",
                rows[k].frame, rows[k].name, rows[reference].frame, rows[reference].name
            );
            if let Err(error) = freed
                .add(&names[reference], &names[k], apart, &why, &[], "")
                .and_then(|()| freed.add(&names[k], &names[reference], -apart, &why, &[], ""))
            {
                return unsolved(error, framed);
            }
        }
    }
    let (span, extent, ties) = span_least(freed, placed, &framing, &names, &frames)?;
    if let Err(error) = held_alike(freed, placed, &names, alike) {
        return unsolved(error, framed);
    }
    if let Some(lanes) = lanes {
        let found = match graph_rows::access_lanes(lanes, freed, None, None) {
            Ok(found) => found,
            Err(error) => return unbounded(error, framed),
        };
        for e in &found.edges {
            if let Err(error) = freed.add(&e.before, &e.after, e.distance, &e.reason, &e.names, "")
            {
                return unsolved(error, framed);
            }
        }
        for choice in &found.choices {
            let options: Vec<_> = choice.options.iter().map(|o| o.edges.clone()).collect();
            let reason = format!(
                "{}: escape lane on a maximal rectangle of its nonrectangular site",
                choice.access
            );
            let names = vec![
                choice.access.clone(),
                choice.pin.clone(),
                choice.landing.clone(),
            ];
            let name = format!("access_lane.{}:{}", choice.access.len(), choice.access);
            if let Err(error) = freed.one_of(
                &name,
                constraints::Chooses::SiteRect,
                &options,
                &reason,
                &names,
                choice.big,
                None,
            ) {
                return unsolved(error, framed);
            }
        }
    }
    let least = match freed.least(&span, &extent, &ties) {
        Ok(found) => found,
        Err(error) => return unsolved(error, framed),
    };
    let mut values: HashMap<String, i128> = least.into_iter().collect();
    for &i in &kept {
        values.insert(names[i].clone(), i128::from(rows[i].offset));
    }
    if let (Some(first), Some(frame)) = (frames.first(), placed.frames.first()) {
        values.insert(first.clone(), i128::from(frame.offset));
    }
    let (gaps, between) = gaps_found(placed, &framing, &names, &values)?;
    Ok(Some(Room {
        gaps: Some(gaps),
        of: String::new(),
        conflict: None,
        frames: between,
        framed,
        undetermined: None,
    }))
}

/// Whether a room's request of a graph of sites asks for room
/// (`site_room_asked`): where `conflict` relates coordinates across the
/// rows (`across_rows`), names a row's or a frame's offset, or holds a
/// row that rules out a site's alternative by its own geometry
/// (`conflicts::SITE_GEOMETRY`), whose sites more room may let draw
/// (decisions/routing.md, "A room of a graph of sites keeps its sites and
/// their cuts open, ..."). A row that rules an alternative out for any
/// other reason, a statement's or a refusal of its graph's, asks for none.
pub fn site_room_asked(conflict: &Conflict, framed: bool) -> bool {
    room_asked(conflict, framed)
        || conflict
            .rows
            .iter()
            .any(|row| row.source == conflicts::SITE_GEOMETRY)
}

/// A frame of the rows as the room's solve takes it (`Stack`): its name;
/// its rows, by their index in `rows`, top to bottom; and how far the
/// frames' span reaches above its top row's offset and below its bottom
/// row's.
struct Stack<'a> {
    name: &'a str,
    rows: Vec<usize>,
    aligned: usize,
    above: i128,
    below: i128,
}

/// The frames as the room's solve takes them (`Framing`), left to right,
/// and whether every frame's bottom row stays fixed (`bottom`: a single
/// stack, or frames aligned at their bottoms, where the span holds from
/// above alone).
struct Framing<'a> {
    stacks: Vec<Stack<'a>>,
    bottom: bool,
}

/// The frames of `placed` as the room's solve takes them (`framing`): each
/// frame side by side, validating its alignment (`Rows::align_links`),
/// its span reaching to its envelope; where no frames stand, the rows as
/// one frame of no name, aligned at its bottom row, which the solve keeps
/// where it stands (row_places.rs's `free_rows`), its span its top row's
/// offset, as the solve takes it (`rows_in_solve`). Refused, in their
/// words, where the alignment can't be read, and where no frames stand and
/// the rows are of two frames (`Rows::one_stack`): the rows' gaps, which
/// `stated` lists, pair only neighbours of one frame, so a stack of rows
/// of two frames would take a gap's statement for another pair's and leave
/// pairs out, or, where it lists none, report a gap between two frames'
/// rows, which no statement of the layout's gives.
fn framing(placed: &Rows) -> Result<Framing<'_>, Failed> {
    let rows = &placed.rows;
    if placed.frames.is_empty() {
        placed.one_stack().map_err(Failed::Layout)?;
        return Ok(Framing {
            stacks: vec![Stack {
                name: "",
                rows: (0..rows.len()).collect(),
                aligned: rows.len() - 1,
                above: 0,
                below: 0,
            }],
            bottom: true,
        });
    }
    let mut own: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, r) in rows.iter().enumerate() {
        own.entry(r.frame.as_str()).or_default().push(i);
    }
    // Validates that every frame holds a row and its alignment is well-formed.
    let aligned = placed.aligned().map_err(Failed::Layout)?;
    let _ = placed.align_links().map_err(Failed::Layout)?;
    let stacks = placed
        .frames
        .iter()
        .zip(aligned)
        .map(|(f, aligned)| {
            // Every frame holds a row and its aligned one, which `aligned`
            // refused otherwise (`Rows::aligned`).
            let within = own[f.name.as_str()].clone();
            let (upper, lowest) = (&rows[within[0]], &rows[within[within.len() - 1]]);
            Stack {
                name: f.name.as_str(),
                above: i128::from(f.envelope.y1) - i128::from(upper.offset),
                below: i128::from(lowest.offset) - i128::from(f.envelope.y0),
                rows: within,
                aligned,
            }
        })
        .collect();
    Ok(Framing {
        stacks,
        bottom: matches!(placed.align, Some(Align::Bottom)),
    })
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

/// `freed`, the relations with the rows' and frames' offsets freed, with
/// the first frame's bottom row held where it stands (`kept`), each gap
/// between the rows and between the frames at least as wide as placed
/// and, with `hold`, those that the layout pins as they are, a gap of rows
/// that the layout states none of pinned, and the rows' latch-up reaches.
fn gaps_held<S: Solver + Clone>(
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
    let floors = placed.floors();
    for (k, (&(u, v), &loose)) in adjacent.iter().zip(&free).enumerate() {
        let (upper, lower) = (&rows[u], &rows[v]);
        let apart = i128::from(upper.offset) - i128::from(lower.offset);
        let between = format!("{} above {}", upper.name, lower.name);
        // As the solve floors it (row_places.rs's `stated_gaps`): as
        // placed, but a free gap between a passive row's bound's two rows,
        // whose bound itself holds below.
        let floor = floors[k];
        let why = if floor == apart {
            format!("{between} at least as far as placed")
        } else {
            format!("{between} at least as far as the rules and its statement ask")
        };
        freed.add(&names[v], &names[u], floor, &why, &[], "")?;
        if hold && !loose {
            let gap = i128::from(upper.envelope.y0) - i128::from(lower.envelope.y1);
            let why = match placed.stated.get(k) {
                Some(Gap::Pinned(stated)) if i128::from(*stated) != gap => {
                    format!("{between} as placed ({gap} nm, stated {stated} nm), pinned")
                }
                _ => format!("{between} as placed ({gap} nm), pinned"),
            };
            let frame = if placed.frames.is_empty() {
                ""
            } else {
                upper.frame.as_str()
            };
            let source = conflicts::row_gap_source(frame, &upper.name, &lower.name);
            freed.add(&names[u], &names[v], -apart, &why, &[], &source)?;
        }
    }
    // Rows where no frames stand may carry frame gaps that nothing reads, as
    // both decoders keep the field and the stack's room ignored it, so only
    // frames' gaps are held to a gap of each two frames.
    let frames_free = if placed.frames.is_empty() {
        Vec::new()
    } else {
        placed.frames_free()
    };
    assert_eq!(
        placed.frames.len().saturating_sub(1),
        frames_free.len(),
        "a gap of each two frames"
    );
    for (k, (pair, &loose)) in placed.frames.windows(2).zip(&frames_free).enumerate() {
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
            let gap = i128::from(b.envelope.x0) - i128::from(a.envelope.x1);
            let why = match placed.frame_gaps.get(k) {
                Some(Gap::Pinned(stated)) if i128::from(*stated) != gap => {
                    format!("{between} ({gap} nm, stated {stated} nm), pinned")
                }
                _ => format!("{between} ({gap} nm), pinned"),
            };
            let source = conflicts::frame_gap_source(&a.name, &b.name);
            freed.add(&fb, &fa, -apart, &why, std::slice::from_ref(&fb), &source)?;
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
    // The bounds that passive rows keep beyond their neighbours, which
    // the floors above don't hold (row_places.rs's `gap_rows`).
    for apart in &placed.beyond {
        freed.add(
            &format!("$row.{}", apart.lower),
            &format!("$row.{}", apart.upper),
            i128::from(apart.least),
            &apart.reason,
            &[],
            "",
        )?;
    }
    for apart in &placed.marker_bounds {
        freed.add(
            &format!("$row.{}", apart.lower),
            &format!("$row.{}", apart.upper),
            i128::from(apart.least),
            &apart.reason,
            &[],
            "",
        )?;
    }
    Ok(())
}

/// A level of the room's least, each term a variable's name and its
/// coefficient: the frames' span, or their width.
type Terms = Vec<(String, i64)>;

/// `freed` with the frames' span, from the lowest frame envelope to the
/// highest (`Stack`), and where frames stand side by side, their width, to
/// the last frame's envelope; and what the least gaps are taken by: the
/// span, the width, and the ties, each frame's gaps from the bottom up
/// (matching `row_places::frames_span`; or a single stack's row offsets
/// directly from the bottom up so pure-difference rooms keep the fast
/// `least_point` path), then each frame but the first.
fn span_least<S: Solver + Clone>(
    freed: &mut Constraints<S>,
    placed: &Rows,
    framing: &Framing<'_>,
    names: &[String],
    frames: &[String],
) -> Result<(Terms, Terms, Vec<String>), Failed> {
    let rows = &placed.rows;
    let framed = !placed.frames.is_empty();
    let mut ties: Vec<String> = Vec::new();
    for stack in &framing.stacks {
        let indices = &stack.rows;
        if !framing.bottom {
            let lowest = indices.last().expect("a frame's row");
            freed.add(
                "$floor",
                &names[*lowest],
                stack.below,
                "the frames' span",
                &[],
                "",
            )?;
        }
        freed.add(
            &names[indices[0]],
            "$ceiling",
            stack.above,
            "the frames' span",
            &[],
            "",
        )?;
        if framed {
            // Translation-invariant distance of each row from its frame's
            // aligned row, ordered outward from `aligned` (below it top-down,
            // then above it bottom-up): preserves the exact room tie-break
            // order of every alignment mode (`Top`, `Bottom`, `Named`, `Links`)
            // while remaining invariant as `aligned` moves relative to the
            // first frame's anchored bottom row.
            let at = indices
                .iter()
                .position(|&i| i == stack.aligned)
                .expect("the frame's aligned row");
            let anchor = &names[stack.aligned];
            for &i in &indices[at + 1..] {
                let dist = format!("$dist.{}", rows[i].name);
                freed.summed(
                    &[
                        (dist.clone(), 1),
                        (anchor.clone(), -1),
                        (names[i].clone(), 1),
                    ],
                    0,
                    &format!("{} below {}", rows[i].name, rows[stack.aligned].name),
                    &[],
                )?;
                ties.push(dist);
            }
            for &i in indices[..at].iter().rev() {
                let dist = format!("$dist.{}", rows[i].name);
                freed.summed(
                    &[
                        (dist.clone(), 1),
                        (names[i].clone(), -1),
                        (anchor.clone(), 1),
                    ],
                    0,
                    &format!("{} above {}", rows[i].name, rows[stack.aligned].name),
                    &[],
                )?;
                ties.push(dist);
            }
        } else {
            ties.extend(
                indices[..indices.len() - 1]
                    .iter()
                    .rev()
                    .map(|&i| names[i].clone()),
            );
        }
    }
    let span: Terms = if framing.bottom {
        vec![("$ceiling".into(), 1)]
    } else {
        vec![("$ceiling".into(), 1), ("$floor".into(), -1)]
    };
    let mut extent: Terms = Vec::new();
    if let (Some(last), Some(across)) = (placed.frames.last(), frames.last()) {
        freed.add(
            across,
            "$width",
            i128::from(last.envelope.x1) - i128::from(last.offset),
            "the frames' width",
            &[],
            "",
        )?;
        extent.push(("$width".into(), 1));
    }
    ties.extend(frames.iter().skip(1).cloned());
    Ok((span, extent, ties))
}

/// The gaps between each frame's rows, named by their frame as `framing`
/// takes it, and between the frames, left to right, as placed and where
/// `values`, the least room's, put them, each refused past the 64 bits in
/// which its message holds it.
fn gaps_found(
    placed: &Rows,
    framing: &Framing<'_>,
    names: &[String],
    values: &HashMap<String, i128>,
) -> Result<(Vec<RowGap>, Vec<FrameGap>), Failed> {
    let rows = &placed.rows;
    let mut frame_of = vec![""; rows.len()];
    for stack in &framing.stacks {
        for &i in &stack.rows {
            frame_of[i] = stack.name;
        }
    }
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
            frame: frame_of[u].to_string(),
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
