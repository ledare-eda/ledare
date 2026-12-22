// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Frames side by side: what they are refused for as declared, each frame
//! placed as one frame's rows are, and how far apart the rules between their
//! shapes keep them.

use std::collections::{BTreeMap, BTreeSet};

use devices::{Rect, Shape};
use ledare_literals::quoted;
use physical_interface::format_quarter_nm;
use placed::{Align, AlignLink, Gap};
use tech::Tech;

use super::alignment::{named_anchors, named_rows, resolve_anchor, validate_align_links};
use super::finish::finish_frame;
use super::merged::{merged, shifted};
use super::passive_rows::units_missing;
use super::prepare::{PreparedFrame, placed_once, prepare_frame};
use super::tap_rows::tap_nets;
use super::transistor_rows::check_frame_widths;
use super::{
    Bridge, DeclaredAlignLink, Failure, FillGroup, Frame, FrameProblems, Given, Native, Placement,
    Placing, Row, StatedGap, refused, wrong_frame_gap,
};
use crate::declarations::{CellRow, LineUp, Meet, line_up_repr, located, meet_repr};
use crate::stacking;
use crate::text::Value;
use crate::{Error, Result, uncontacted};

/// Validate and place frames side by side (native.py's `_place_frames`),
/// refusing a meet that joins rows of two frames, and a line-up that names
/// them.
#[allow(clippy::too_many_arguments)]
pub(super) fn frames_placed(
    given: &Given<'_>,
    frames: &[Option<Frame>],
    gaps: &[StatedGap],
    align: &Value,
    align_links: &[DeclaredAlignLink],
    rail_widths: &[(String, Value)],
    at: Option<&[Vec<i64>]>,
    apart: Option<&[i64]>,
    meets: &[Meet],
    line_ups: &[LineUp],
) -> Placing<Placement> {
    let tech = given.tech;
    let Some(frames) = frames.iter().cloned().collect::<Option<Vec<Frame>>>() else {
        return refused("place_frames accepts only frame(...) declarations");
    };
    if frames.len() < 2 {
        return refused(
            "place_frames places two frames or more side by side; one frame's rows are \
             place_rows's",
        );
    }
    let names: Vec<&str> = frames.iter().map(|f| f.name.as_str()).collect();
    let twice: BTreeSet<&str> = names
        .iter()
        .copied()
        .filter(|n| names.iter().filter(|m| *m == n).count() > 1)
        .collect();
    if let Some(first) = twice.iter().next() {
        return refused(format!("place_frames repeats frame name {}", quoted(first)));
    }
    // Each meet joins two rows of one frame, edge to edge across a gap
    // pinned at 0, and is that frame's; frames side by side stand by the
    // rules between their shapes, their rows of cells' cells' among them,
    // so that no row meets another frame's, nor does a cell abut another
    // frame's cell. A meet that names no frame's row is the first frame's,
    // whose placement refuses it.
    let frame_of = |row: &str| {
        frames
            .iter()
            .position(|f| f.rows.iter().any(|r| r.name_value().str() == Some(row)))
    };
    let mut own_meets: Vec<Vec<Meet>> = vec![Vec::new(); frames.len()];
    for meet in meets {
        let (a, b) = (frame_of(&meet.a.row), frame_of(&meet.b.row));
        if let (Some(a), Some(b)) = (a, b)
            && a != b
        {
            return refused(format!(
                "{}: it joins row {} of frame {} to row {} of frame {}, but a meet joins two \
                 rows of one frame: frames side by side stand as far apart as the rules \
                 between their shapes ask, their cells' among them, so that no cell abuts \
                 another frame's; join the two by the routing, or place both rows in one frame",
                located(&meet.source, &meet_repr(meet)),
                quoted(&meet.a.row),
                quoted(&frames[a].name),
                quoted(&meet.b.row),
                quoted(&frames[b].name)
            ));
        }
        own_meets[a.or(b).unwrap_or(0)].push(meet.clone());
    }
    // Each line-up places a row within one frame, and is that frame's: a
    // frame's place beside another is its gaps' and its alignment's. One
    // that names no frame's row is the first frame's, whose placement
    // refuses it, as a meet's.
    let mut own_line_ups: Vec<Vec<LineUp>> = vec![Vec::new(); frames.len()];
    for line_up in line_ups {
        let (a, b) = (frame_of(&line_up.a.row), frame_of(&line_up.b.row));
        if let (Some(a), Some(b)) = (a, b)
            && a != b
        {
            return refused(format!(
                "{}: it lines up row {} of frame {} with row {} of frame {}, but a line_up places \
                 a row of cells within its frame: frames side by side stand beside each other by \
                 their gaps and their alignment; place both rows in one frame",
                located(&line_up.source, &line_up_repr(line_up)),
                quoted(&line_up.a.row),
                quoted(&frames[a].name),
                quoted(&line_up.b.row),
                quoted(&frames[b].name)
            ));
        }
        own_line_ups[a.or(b).unwrap_or(0)].push(line_up.clone());
    }
    unique_rows(&frames)?;
    // An instance is one cell, placed once across the frames too.
    let every_row: Vec<Native> = frames.iter().flat_map(|f| f.rows.iter().cloned()).collect();
    placed_once(&every_row, "place_frames")?;
    one_frame_each(given.fill_groups, &frames)?;
    let stated: Vec<StatedGap> = if gaps.is_empty() {
        vec![StatedGap::AtLeast(0); frames.len() - 1]
    } else {
        gaps.to_vec()
    };
    if stated.len() + 1 != frames.len() {
        return refused(format!(
            "place_frames needs one gap between each two neighbouring frames, left to right: \
             {} for {} frames, not {}",
            frames.len() - 1,
            frames.len(),
            gaps.len()
        ));
    }
    for (pair, gap) in names.windows(2).zip(&stated) {
        if gap.wrong() {
            return refused(wrong_frame_gap(pair[0], pair[1], gap));
        }
    }
    if !align_links.is_empty() && !matches!(align, Value::None) {
        return refused("place_frames: specify either align or align_links, not both");
    }
    let ordered_links = if align_links.is_empty() {
        Vec::new()
    } else {
        validate_align_links(&frames, align_links)?
    };
    let named = if ordered_links.is_empty() {
        named_rows(&frames, align)?
    } else {
        Vec::new()
    };
    let taps: Vec<(String, String)> = frames
        .iter()
        .flat_map(|f| {
            f.rows.iter().filter_map(move |r| match r {
                Native::Cell(CellRow::Taps(t)) => Some((t.name.clone(), f.name.clone())),
                _ => None,
            })
        })
        .collect();
    let tap_frame = |name: &str| {
        taps.iter()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, f)| f.clone())
    };
    let mut sorted: Vec<&String> = rail_widths.iter().map(|(n, _)| n).collect();
    sorted.sort();
    for name in sorted {
        if tap_frame(name).is_none() {
            let all: BTreeSet<&str> = taps.iter().map(|(n, _)| n.as_str()).collect();
            let listed = if all.is_empty() {
                "there are none".to_string()
            } else {
                all.into_iter().collect::<Vec<_>>().join(", ")
            };
            return refused(format!(
                "place_frames rail_widths names {}, which is no tap row's name ({listed})",
                quoted(name)
            ));
        }
    }
    if at.is_some_and(|at| at.len() != frames.len()) {
        return refused("place_frames is placed again with one frame's gaps each");
    }
    if apart.is_some_and(|apart| apart.len() != stated.len()) {
        return refused("place_frames is placed again with one gap between each two frames");
    }
    // The units that no frame's rows draw, of the whole layout's count.
    let every: Vec<&Native> = frames.iter().flat_map(|f| &f.rows).collect();
    units_missing(given, &every, "place_frames")?;
    // The series nodes that no frame's tap row takes, which every frame's
    // rows judge, as a tap row in one frame is a third thing on its net in
    // all of them (rows/uncontacted.rs's `untapped`, rule 2).
    let narrowed = uncontacted::Circuit {
        series: uncontacted::untapped(&given.uncontacted.series, tap_nets(every.iter().copied())),
        matched: given.uncontacted.matched.clone(),
    };
    let given = &Given {
        uncontacted: &narrowed,
        ..*given
    };
    // Validate and plan every frame before aggregating finger-width problems
    // across all frames, so declaration and planning errors are never hidden
    // by a geometry failure in an earlier frame.
    let mut prepared: Vec<PreparedFrame<'_>> = Vec::with_capacity(frames.len());
    for (k, f) in frames.iter().enumerate() {
        let own: Vec<(String, Value)> = rail_widths
            .iter()
            .filter(|(n, _)| tap_frame(n).as_deref() == Some(f.name.as_str()))
            .cloned()
            .collect();
        let defaulted: Vec<StatedGap> = if f.gaps.is_empty() {
            vec![StatedGap::AtLeast(0); f.rows.len().saturating_sub(1)]
        } else {
            f.gaps.clone()
        };
        let found = match at {
            Some(at) => {
                let gaps: Vec<StatedGap> = at[k].iter().map(|&nm| StatedGap::Nm(nm)).collect();
                prepare_frame(
                    given,
                    &f.rows,
                    &gaps,
                    Some(&defaulted),
                    &own,
                    &own_meets[k],
                    &own_line_ups[k],
                    &f.images,
                    &format!("frame {}", quoted(&f.name)),
                    &f.name,
                    k,
                )
            }
            None => prepare_frame(
                given,
                &f.rows,
                &f.gaps,
                None,
                &own,
                &own_meets[k],
                &own_line_ups[k],
                &f.images,
                &format!("frame {}", quoted(&f.name)),
                &f.name,
                k,
            ),
        };
        prepared.push(found?);
    }
    let mut width_problems: Vec<FrameProblems> = Vec::new();
    for p in &prepared {
        let problems = check_frame_widths(&p.tech, p)?;
        if !problems.is_empty() {
            width_problems.push(FrameProblems {
                problems,
                frame: p.frame.clone(),
                index: p.index,
            });
        }
    }
    if !width_problems.is_empty() {
        if width_problems.len() == 1 {
            let one = width_problems.pop().expect("one frame with problems");
            return Err(Failure::Problems {
                problems: one.problems,
                frame: one.frame,
                index: one.index,
            });
        }
        return Err(Failure::FramesProblems(width_problems));
    }
    let mut placed: Vec<Placement> = Vec::with_capacity(frames.len());
    for p in prepared {
        placed.push(finish_frame(given, p)?);
    }
    let least: Vec<i64> = stated.iter().map(StatedGap::nm).collect();
    let first = placed[0].clone();
    let mut moved: Vec<Placement> = vec![first.clone()];
    let mut offsets = vec![0];
    let named_quarter = named_anchors(given, &frames, &placed, &named, align)?;
    let side = align.str();
    let step_quarter = 4 * i128::from(tech.grid());
    let mut dy_by_frame = vec![0i64; placed.len()];
    let mut resolved_links: Vec<AlignLink> = Vec::with_capacity(ordered_links.len());
    if !ordered_links.is_empty() {
        for link in &ordered_links {
            let own = resolve_anchor(
                given,
                &frames[link.frame],
                &placed[link.frame],
                &link.anchor,
                "place_frames",
            )?;
            let target = resolve_anchor(
                given,
                &frames[link.reference],
                &placed[link.reference],
                &link.ref_anchor,
                "place_frames",
            )?;
            let target_quarter = target.quarter_y + 4 * i128::from(dy_by_frame[link.reference]);
            let diff = target_quarter - own.quarter_y;
            if !(own.is_edge && target.is_edge) && diff.rem_euclid(step_quarter) != 0 {
                if own.is_rail && target.is_rail {
                    return refused(format!(
                        "place_frames: frame {}'s rail and frame {}'s rail can't stand level on \
                         the {} nm grid, the rails being {} and {} tall: make a tap row's a grid \
                         step taller or shorter (rail_width)",
                        quoted(&frames[link.reference].name),
                        quoted(&frames[link.frame].name),
                        tech.grid(),
                        target.detail,
                        own.detail,
                    ));
                }
                return refused(format!(
                    "place_frames: frame {}'s {} (at y = {}) and frame {}'s {} (at y = {}) can't \
                     stand level on the {} nm grid (their lines differ by {}, which is not a \
                     multiple of the {} nm grid): adjust a gap or conductor width so both lines \
                     share grid parity",
                    quoted(&frames[link.reference].name),
                    target.detail,
                    format_quarter_nm(target_quarter),
                    quoted(&frames[link.frame].name),
                    own.detail,
                    format_quarter_nm(own.quarter_y),
                    tech.grid(),
                    format_quarter_nm(diff),
                    tech.grid(),
                ));
            }
            dy_by_frame[link.frame] = stacking::reached(diff / 4, "a frame")?;
            resolved_links.push(AlignLink {
                frame: link.frame,
                reference: link.reference,
                row: own.row,
                ref_row: target.row,
            });
        }
    }
    for k in 1..placed.len() {
        let native = &placed[k];
        let dy = if !ordered_links.is_empty() {
            dy_by_frame[k]
        } else if !named_quarter.is_empty() {
            stacking::reached((named_quarter[0] - named_quarter[k]) / 4, "a frame")?
        } else if side == Some("bottom") {
            first.rows[first.rows.len() - 1].envelope.y0
                - native.rows[native.rows.len() - 1].envelope.y0
        } else {
            first.rows[0].envelope.y1 - native.rows[0].envelope.y1
        };
        let start = envelope(&moved[moved.len() - 1].rows)?.x1 - envelope(&native.rows)?.x0;
        let wide = i128::from;
        let dx = match apart {
            Some(apart) => {
                let dx = stacking::reached(wide(start) + wide(apart[k - 1]), "a frame")?;
                let between = format!("frames {} and {}", quoted(names[k - 1]), quoted(names[k]));
                checked_apart(
                    given,
                    &moved,
                    &shifted(native, dx, dy),
                    &stated[k - 1],
                    &between,
                )?;
                dx
            }
            None => {
                let least = stacking::reached(wide(start) + wide(least[k - 1]), "a frame")?;
                let trial = shifted(native, least, dy);
                let dx = stacking::reached(
                    wide(least) + wide(clearance(given, &moved, &trial)?),
                    "a frame",
                )?;
                tech.snap_up(dx)?
            }
        };
        stacking::reached(
            wide(dx) + wide(envelope(&native.rows)?.x1),
            "a frame's right edge",
        )?;
        moved.push(shifted(native, dx, dy));
        offsets.push(dx);
    }
    // Recheck every alignment link after final frame placement.
    for link in &ordered_links {
        let own_after = resolve_anchor(
            given,
            &frames[link.frame],
            &moved[link.frame],
            &link.anchor,
            "place_frames",
        )?;
        let target_after = resolve_anchor(
            given,
            &frames[link.reference],
            &moved[link.reference],
            &link.ref_anchor,
            "place_frames",
        )?;
        if own_after.quarter_y != target_after.quarter_y {
            return refused(format!(
                "place_frames: alignment verification failed between frame {}'s {} (at y = {}) \
                 and frame {}'s {} (at y = {})",
                quoted(&frames[link.reference].name),
                target_after.detail,
                format_quarter_nm(target_after.quarter_y),
                quoted(&frames[link.frame].name),
                own_after.detail,
                format_quarter_nm(own_after.quarter_y),
            ));
        }
    }
    let bridges: Vec<Vec<Bridge>> = moved.iter().map(|p| held_bridges(tech, p)).collect();
    let aligned = if !resolved_links.is_empty() {
        Align::Links(resolved_links)
    } else if !named.is_empty() {
        Align::Named(named)
    } else if side == Some("top") {
        Align::Top
    } else {
        Align::Bottom
    };
    let words: Vec<(String, String)> = rail_widths
        .iter()
        .map(|(n, w)| (n.clone(), w.repr()))
        .collect();
    merged(&frames, moved, bridges, &offsets, &stated, aligned, &words)
}

/// Refuse an `exclude_fill` group of `groups` whose members, rows of cells'
/// instances and passive rows, stand in two of `frames` or more: the fill
/// exclusion that its statement draws over them, one box over every member
/// where it names a passive row, would join the frames across the gaps
/// between them, which a lowering moves, and cover whatever stands there
/// (decisions/layout_library.md, "Frames side by side keep each
/// `exclude_fill`'s members in one frame, ...").
fn one_frame_each(groups: &[FillGroup], frames: &[Frame]) -> Placing<()> {
    for group in groups {
        let holds = |f: &Frame| {
            f.rows.iter().any(|r| match r {
                Native::Instances(i) => (i.left.iter())
                    .chain(i.right.iter().flatten())
                    .any(|n| group.instances.contains(n)),
                other => other
                    .name_value()
                    .str()
                    .is_some_and(|n| group.rows.iter().any(|g| g == n)),
            })
        };
        let found: Vec<String> = (frames.iter())
            .filter(|f| holds(f))
            .map(|f| quoted(&f.name))
            .collect();
        if found.len() > 1 {
            let members: Vec<String> = (group.instances.iter())
                .chain(&group.rows)
                .map(|m| quoted(m))
                .collect();
            return refused(format!(
                "place_frames: an `exclude_fill` of {} has members in frames {}, but a \
                 statement's members stand in one frame of frames side by side: the fill \
                 exclusion that it draws over them would join the frames across their gaps, \
                 which the routing moves; state one `exclude_fill` for each frame",
                members.join(", "),
                found.join(" and ")
            ));
        }
    }
    Ok(())
}

/// Refuse a row's name or a passive device in two of `frames` (native.py's
/// `_unique_rows`).
fn unique_rows(frames: &[Frame]) -> Placing<()> {
    let mut owner: Vec<(String, String)> = Vec::new();
    let mut drawn: Vec<(String, String)> = Vec::new();
    let setdefault = |entries: &mut Vec<(String, String)>, key: &str, value: &str| -> String {
        match entries.iter().find(|(k, _)| k == key) {
            Some((_, v)) => v.clone(),
            None => {
                entries.push((key.to_string(), value.to_string()));
                value.to_string()
            }
        }
    };
    for f in frames {
        for r in &f.rows {
            if let Value::Str(name) = r.name_value() {
                let had = setdefault(&mut owner, &name, &f.name);
                if had != f.name {
                    return refused(format!(
                        "place_frames places row {} in frames {} and {}: a row's name is \
                         unique across the frames, as a picture names the rows by them",
                        quoted(&name),
                        quoted(&had),
                        quoted(&f.name)
                    ));
                }
            }
            for device in r.passives().unwrap_or_default() {
                let had = setdefault(&mut drawn, &device, &f.name);
                if had != f.name {
                    return refused(format!(
                        "place_frames draws {device} in frames {} and {}; a resistor or a \
                         capacitor is drawn once",
                        quoted(&had),
                        quoted(&f.name)
                    ));
                }
            }
        }
    }
    Ok(())
}

/// The box of `rows`' envelopes.
pub(super) fn envelope(rows: &[Row]) -> Result<Rect> {
    Ok(devices::bounding(rows.iter().map(|r| r.envelope))?)
}

/// A frame's rows as the facing reads them: the rows' own shapes, then
/// the shapes of the cells that its rows of cells place, at every depth, as
/// the stacking reads them (`stacking::Cells`), each owned by its row of
/// cells, so that it moves with the row, with each fill marker's
/// `exclude_fill` group; the facing keeps them as cells side by side and a
/// row of cells stacked with other rows keep theirs (`placed::cell_rules`;
/// decisions/routing.md, "Frames of rows stand side by side, ..."). Then
/// the boxes that its groups' statements draw over its cells' stated areas
/// (`bridges`), each owned by its row, with its group: the facing keeps the
/// other frames' fill exclusions their space from them, and from the band
/// across of a group's areas in two rows (layout_library.md, "Frames side by
/// side keep each `exclude_fill`'s members in one frame, ...").
fn facing_frame<'a>(native: &'a Placement, bridges: &'a [Bridge]) -> placed::facing::Frame<'a> {
    fn spaced(s: &Shape) -> spacing::Shape<'_> {
        spacing::Shape {
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
        }
    }
    let cells = &native.cell_shapes;
    placed::facing::Frame {
        rows: native
            .rows
            .iter()
            .map(|r| placed::facing::Row {
                name: &r.name,
                offset: r.offset,
                envelope: r.envelope,
                clearance: r.clearance,
                cells: matches!(r.declaration, Native::Instances(_)),
            })
            .collect(),
        shapes: (native.shapes.iter())
            .chain(cells.iter().map(|c| &c.shape))
            .map(spaced)
            .chain(bridges.iter().map(|b| spacing::Shape {
                layer: &b.layer,
                rect: b.rect,
                net: "",
            }))
            .collect(),
        owners: (native.shapes.iter())
            .map(|s| native.owners.get(s).map(String::as_str))
            .chain(cells.iter().map(|c| Some(c.row.as_str())))
            .chain(bridges.iter().map(|b| Some(b.row.as_str())))
            .collect(),
        edges: (native.shapes.iter())
            .map(|s| native.edges.get(s).cloned())
            .chain(cells.iter().map(|_| None))
            .chain(bridges.iter().map(|_| None))
            .collect(),
        groups: (native.shapes.iter())
            .map(|_| None)
            .chain(cells.iter().map(|c| c.group))
            .chain(bridges.iter().map(|b| Some(b.group)))
            .collect(),
        device_class: (!native.device_class.is_empty()).then_some(native.device_class.as_str()),
        // A mixed frame's rows' markers and its unowned shapes' rows
        // (proposals/done/mosfet_classes.md, "Step 6 design").
        mixed: native.rows.iter().any(|r| !r.markers.is_empty()).then(|| {
            placed::facing::MixedViews {
                rows: (native.rows.iter())
                    .map(|r| {
                        (
                            r.name.as_str(),
                            r.markers.iter().map(String::as_str).collect(),
                        )
                    })
                    .collect(),
                viewed: (native.shapes.iter())
                    .map(|s| {
                        (native.viewed.get(s)).map(|rows| rows.iter().map(String::as_str).collect())
                    })
                    .chain(cells.iter().map(|_| None))
                    .chain(bridges.iter().map(|_| None))
                    .collect(),
            }
        }),
    }
}

/// How far the frame `right` must move right to keep the rules from the
/// frames `left` of it (`placed::facing::clearance`), each holding the
/// boxes that its groups' statements draw within it ([`held_bridges`]).
pub(super) fn clearance(given: &Given<'_>, left: &[Placement], right: &Placement) -> Placing<i64> {
    let held: Vec<Vec<Bridge>> = left.iter().map(|p| held_bridges(given.tech, p)).collect();
    let own = held_bridges(given.tech, right);
    let views: Vec<_> = (left.iter().zip(&held))
        .map(|(p, b)| facing_frame(p, b))
        .collect();
    placed::facing::clearance(given.tech, given.least, &views, &facing_frame(right, &own)).map_err(
        |failure| match failure {
            placed::facing::Error::Tech(e) => Failure::from(e),
            placed::facing::Error::Unowned { frame, shape } => Failure::Error(Error::Assertion(
                format!("no row owns shape {shape} of frame {frame} or sets its edges"),
            )),
            placed::facing::Error::NoRow(_) => Failure::Raised("StopIteration", String::new()),
            placed::facing::Error::Empty(e) => Failure::from(e),
        },
    )
}

/// The boxes that the `exclude_fill` groups' statements draw over the
/// stated areas of `frame`'s cells, as they stand (`placed::cell_rules::bridges`),
/// of each group whose areas stand in one row of cells, each owned by that
/// row ([`Bridge`]): as a row's cells stand at one place among each other,
/// the box moves with the row, wherever a lowering moves it. A group's
/// areas in two rows or more are a band across, which the facing derives
/// from them (`placed::facing`'s `facing_bands`), as their box grows as the
/// lowering moves the rows apart. A frame's alone: a statement's members
/// stand in one frame ([`frames_placed`]).
fn held_bridges(tech: &Tech, frame: &Placement) -> Vec<Bridge> {
    let Some((exclusion, stated, _)) = placed::cell_rules::fill_exclusion(tech) else {
        return Vec::new();
    };
    let areas: Vec<(usize, Rect, &str)> = (frame.cell_shapes.iter())
        .filter(|c| c.shape.layer == stated)
        .filter_map(|c| c.group.map(|g| (g, c.shape.rect, c.row.as_str())))
        .collect();
    // Each group's rows, of which those of one row alone are held.
    let mut rows: BTreeMap<usize, BTreeSet<&str>> = BTreeMap::new();
    for &(g, _, row) in &areas {
        rows.entry(g).or_default().insert(row);
    }
    let plain: Vec<(usize, Rect)> = (areas.iter())
        .filter(|(g, _, _)| rows.get(g).is_some_and(|r| r.len() == 1))
        .map(|&(g, r, _)| (g, r))
        .collect();
    let mut held = Vec::new();
    for (group, rect) in placed::cell_rules::bridges(tech, &plain) {
        if let Some(row) = rows.get(&group).and_then(|r| r.first()) {
            held.push(Bridge {
                layer: exclusion.to_string(),
                rect,
                group,
                row: row.to_string(),
            });
        }
    }
    held
}

/// Refuse the frame `native`, placed again where a lowering's solve put
/// it, where its gap from the frame before it breaks the gap stated
/// between them or the rules between its shapes and those of the frames
/// `before` it (native.py's `_checked_apart`), which the first placement
/// and the lowering read alike.
fn checked_apart(
    given: &Given<'_>,
    before: &[Placement],
    native: &Placement,
    gap: &StatedGap,
    what: &str,
) -> Placing<()> {
    let apart = envelope(&native.rows)?.x0 - envelope(&before[before.len() - 1].rows)?.x1;
    // An int's of a subclass of int's is pinned at its value, as the
    // first placement takes it (`StatedGap::gap`).
    let (stated, free) = match gap.gap() {
        Some(Gap::AtLeast(nm)) => (nm, true),
        Some(Gap::Pinned(nm)) => (nm, false),
        None => (0, false),
    };
    let at_stated = shifted(native, stated - apart, 0);
    let required = given
        .tech
        .snap_up(stated + clearance(given, before, &at_stated)?)?;
    if apart < required || (!free && apart != required) {
        let asks = if free { "at least" } else { "exactly" };
        return refused(format!(
            "{what} placed again {apart} nm apart, where the gap stated between them, {}, and \
             the rules between their shapes ask {asks} {required} nm",
            gap.repr()
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "frames_tests.rs"]
mod tests;
