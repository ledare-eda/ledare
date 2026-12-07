// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The strips of a layout of several frames (proposals/frame_fill.md, step
//! 2): the drawn box cut across into a strip for each frame, which the
//! block's fill mirrors about its frame's own axes (cell.proto's `FillStrip`,
//! `Cell.strips`; ledare/toolbox/fill/mirrored.rs's `strips_filled`). The
//! drawing program writes them once what the lowering drew is applied and
//! the expansion's sayings are done, of the rows as they finally stand:
//!
//! - Each strip runs over the box's full height from a seam in the gap
//!   between its frame's envelope and the one on its left to a seam in the
//!   gap on its right, the first from the box's left edge, the last to its
//!   right edge. Each seam stands at its gap's middle, rounded down to the
//!   grid, but where a frame mirrored left to right needs it elsewhere to
//!   reach as far on each side of its axis as on the other
//!   (draw_rows/strip_edges.rs). `finish` may draw past the box as the
//!   lowering left it, so the files' writing stands the strips again in the
//!   finished cell's box, which the fill reads (finishing_files.rs's
//!   `spanned_strips`).
//! - A strip is mirrored left to right about its frame's axis, x = its
//!   placed `offset`, where the rows' pairs check finds a pair of the
//!   schematic's mirrored about it in the frame's rows
//!   (`rows_inputs::frames_mirroring_pairs`), or where the frame's
//!   statements state its wiring mirrored so (`FrameFill.left_to_right`).
//! - A strip is mirrored top to bottom where a statement of its frame asks
//!   for it (`FrameFill.top_to_bottom`), about the height that the
//!   statement's sources establish, as finally placed and lowered: its
//!   correspondence's centre, the midpoint of its `about` pins' windows, or,
//!   where its centre is free across the lines, the height about which the
//!   lowering placed its pairs (`Drawn.points`); each of its own pairs of
//!   rows of a capacitor, the midpoint of their netted shapes; each rail
//!   that it makes its own image, its window's centre. Every source must
//!   give one height, and every such statement of the frame the same one,
//!   or the layout is refused naming each source and its height; a
//!   statement with no source is refused, as no height is guessed (the
//!   user's decision 6).
//!
//! A layout of one frame writes none, and keeps `Cell.top_to_bottom`; nor
//! does a subcell's own drawing, whose cell its block's flattens. The
//! fill's gate, the PDK's `Fill.mirrored` and the module's pairs, stays the
//! fill's.

use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::ffi::OsStrExt;

use cell_rust_proto::ledare::FillStrip;
use draw_inputs::{Failure, Inputs, os_unread, raised};
use draw_rows::{Drawing, strip_edges};
use expansion_rust_proto::ledare::stick::{AxisHeight, Expanded};
use geometry::Rect;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::boundary::Side;
use graph_rust_proto::ledare::routing::correspondence::Axis;
use lowering_rust_proto::ledare::lowering::Drawn;
use placed_rust_proto::ledare::rows::Rows;

use crate::applied::{bbox, placed};
use crate::{Refusal, Said};

/// A source of a statement's axis height: what it is, in the layout's
/// words, and the height that it gives, twice over, so that a height
/// halfway between two points of the grid is exact.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub what: String,
    pub twice: i128,
}

/// Writes the strips of the drawn cell of a layout of several frames
/// (`Cell.strips`), as the module's doc says: of the rows as placed now,
/// what the lowering drew, `drawn`, and what `expanded` says of each frame's
/// fill; refused, at the statement's place in `said`'s file, where a
/// frame's axis height has no source or its sources disagree. Nothing of a
/// layout of one frame, nor of a subcell's own drawing.
pub fn strips(
    drawing: &mut Drawing,
    inputs: &Inputs,
    expanded: &Expanded,
    drawn: &Drawn,
    said: &Said<'_>,
) -> Result<(), Refusal> {
    if inputs.part.is_some() {
        return Ok(());
    }
    let module = crate::top(inputs)?;
    let found = placed(drawing)?;
    let none = Rows::default();
    let rows = found.rows.as_option().unwrap_or(&none);
    if rows.frames.len() < 2 {
        return Ok(());
    }
    let Some(cell_box) = bbox(drawing, &module.name)? else {
        return Ok(());
    };
    let mirroring =
        rows_inputs::frames_mirroring_pairs(module, &inputs.declarations, &inputs.subcells)
            .map_err(|failure| {
                Failure::Refused(format!(
                    "{}: the rows' pairs can't be read for the frames' fill: {failure}",
                    said.block
                ))
            })?;
    let fills: BTreeMap<&str, _> = (expanded.frame_fills.iter())
        .map(|fill| (fill.frame.as_str(), fill))
        .collect();
    let mut written = Vec::new();
    for frame in &rows.frames {
        let fill = fills.get(frame.name.as_str());
        let left_to_right =
            mirroring.contains(&frame.name) || fill.is_some_and(|fill| fill.left_to_right);
        let asked = fill
            .map(|fill| fill.top_to_bottom.as_slice())
            .unwrap_or_default();
        let twice_axis_y = if asked.is_empty() {
            None
        } else {
            let heights = asked
                .iter()
                .map(|axis| Ok((axis, sources(axis, expanded, drawn, rows)?)))
                .collect::<Result<Vec<_>, Failure>>()?;
            match height(&frame.name, &heights) {
                Ok(twice) => Some(twice_i64(twice, said)?),
                Err(Unsettled { at, words }) => {
                    let text = std::fs::read(std::path::Path::new(said.path))
                        .map_err(|error| os_unread(said.path, said.path, &error))?;
                    let place = failure_words::located_at(said.name, &text, at as usize)
                        .map_err(|error| raised(said.path.as_bytes(), error.class, error.words))?;
                    return Err(
                        Failure::Refused(format!("{}: {place}: {words}", said.block)).into(),
                    );
                }
            }
        };
        written.push(FillStrip {
            frame: frame.name.clone(),
            axis_x: left_to_right.then_some(frame.offset),
            twice_axis_y,
            ..Default::default()
        });
    }
    strip_edges::span(
        &mut written,
        rows,
        cell_box.x0,
        cell_box.x1,
        inputs.tech.grid(),
    )
    .map_err(Failure::Unread)?;
    drawing.cell.strips = written;
    Ok(())
}

/// Why a frame's axis height can't be settled: where its statement's text
/// starts, and what to say there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsettled {
    pub at: u32,
    pub words: String,
}

/// The one height, twice over, about which frame `frame`'s strip is
/// mirrored top to bottom, of its statements' sources, `heights`, each
/// statement with its own: refused at a statement that has none, or whose
/// sources give two heights, naming each source and its height; and at the
/// second statement whose height differs from the first's, naming both.
pub fn height(frame: &str, heights: &[(&AxisHeight, Vec<Source>)]) -> Result<i128, Unsettled> {
    let mut settled: Option<(&AxisHeight, i128)> = None;
    for (axis, sources) in heights {
        let Some(first) = sources.first() else {
            return Err(Unsettled {
                at: axis.start,
                words: format!(
                    "{} asks for the frame `{frame}`'s fill mirrored top to bottom, but nothing \
                     establishes the height about which: it pairs no node, makes no rail its own \
                     image, and makes no two rows of a capacitor each other's images; pair \
                     something under it, or draw a rail or a pair of rows of a capacitor on its \
                     axis",
                    axis.statement
                ),
            });
        };
        let distinct: BTreeSet<i128> = sources.iter().map(|s| s.twice).collect();
        if distinct.len() > 1 {
            let said: Vec<String> = (sources.iter())
                .map(|s| format!("{} at y = {} nm", s.what, halved(s.twice)))
                .collect();
            return Err(Unsettled {
                at: axis.start,
                words: format!(
                    "{} asks for the frame `{frame}`'s fill mirrored top to bottom, but what \
                     establishes its axis gives {} heights: {}; the fill would be mirrored \
                     about the wrong one, so stand them at one height, as gaps that its \
                     statement holds equal would",
                    axis.statement,
                    distinct.len(),
                    said.join(", ")
                ),
            });
        }
        match settled {
            None => settled = Some((axis, first.twice)),
            Some((before, twice)) if twice != first.twice => {
                return Err(Unsettled {
                    at: axis.start,
                    words: format!(
                        "the frame `{frame}`'s statements ask for its fill mirrored top to \
                         bottom about two heights: {} about y = {} nm, and {} about y = {} nm; \
                         a frame's fill is mirrored about one",
                        before.statement,
                        halved(twice),
                        axis.statement,
                        halved(first.twice)
                    ),
                });
            }
            Some(_) => {}
        }
    }
    Ok(settled.map_or(0, |(_, twice)| twice))
}

/// The sources of `axis`'s height, twice over, where the rows finally
/// stand, `rows`, and the lowering drew, `drawn`, of `expanded`'s graph:
/// its correspondence's centre, each pair's of rows' midpoint, each rail's
/// centre. A source that names nothing that these hold is Ledare's fault.
pub fn sources(
    axis: &AxisHeight,
    expanded: &Expanded,
    drawn: &Drawn,
    rows: &Rows,
) -> Result<Vec<Source>, Failure> {
    let mut found = Vec::new();
    if !axis.correspondence.is_empty() {
        found.extend(centre(&axis.correspondence, expanded, drawn, rows)?);
    }
    for pair in &axis.images {
        let upper = netted(rows, &pair.upper)?;
        let lower = netted(rows, &pair.lower)?;
        let what = if pair.upper == pair.lower {
            format!("the middle of the row {}, its own image", pair.upper)
        } else {
            format!(
                "the midpoint of the rows {} and {}, each other's images",
                pair.upper, pair.lower
            )
        };
        found.push(Source {
            what,
            twice: i128::from(upper.y0) + i128::from(lower.y1),
        });
    }
    for rail in &axis.rails {
        let window = (rows.rows.iter())
            .find(|row| row.name == *rail)
            .and_then(|row| row.rail.as_option())
            .and_then(|contact| contact.shape.as_option())
            .and_then(|shape| shape.rect.as_option())
            .ok_or_else(|| Failure::Unread(format!("the rows place no rail {rail}")))?;
        found.push(Source {
            what: format!("the rail {rail}, its own image"),
            twice: i128::from(window.y0) + i128::from(window.y1),
        });
    }
    Ok(found)
}

/// The centre of the correspondence `name` of `expanded`'s graph, twice
/// over: where its centre is free across the lines, the height about which
/// the lowering placed each of its pairs, `drawn`'s points, a pair with a
/// boundary at the top or bottom edge aside, whose height is the cell's
/// edge, which no image moves (graph_rows.rs's `across`), but not one at the
/// left or right edge, which the lowering holds about the centre in height
/// as any node; else the midpoint of its `about` pins' windows, the rows'
/// pins of their sources where `rows` place them.
fn centre(
    name: &str,
    expanded: &Expanded,
    drawn: &Drawn,
    rows: &Rows,
) -> Result<Vec<Source>, Failure> {
    let graph = expanded.graph.as_option().cloned().unwrap_or_default();
    let unread = |what: &str| Failure::Unread(format!("the correspondence {name}: {what}"));
    let c = (graph.correspondences.iter())
        .find(|c| c.name == name)
        .ok_or_else(|| unread("the graph holds none of that name"))?;
    let free = c.free.iter().any(|a| a.as_known() == Some(Axis::Y));
    if free {
        let edged: BTreeSet<&str> = (graph.nodes.iter())
            .filter_map(|n| match &n.kind {
                Some(Kind::Boundary(b))
                    if matches!(b.side.as_known(), Some(Side::TOP | Side::BOTTOM)) =>
                {
                    Some(b.name.as_str())
                }
                _ => None,
            })
            .collect();
        let points: BTreeMap<&str, i64> = (drawn.points.iter())
            .map(|p| (p.name.as_str(), p.y))
            .collect();
        let mut found: Vec<Source> = Vec::new();
        for pair in &c.pairs {
            let (a, b) = (pair.first.as_str(), pair.second.as_str());
            if edged.contains(a) || edged.contains(b) {
                continue;
            }
            let (Some(&ya), Some(&yb)) = (points.get(a), points.get(b)) else {
                return Err(unread(&format!("the lowering drew no point of {a} or {b}")));
            };
            let twice = i128::from(ya) + i128::from(yb);
            if found.iter().all(|s| s.twice != twice) {
                found.push(Source {
                    what: format!("the correspondence {name}'s free centre, of {a} and {b}"),
                    twice,
                });
            }
        }
        return Ok(found);
    }
    let about = c.about.as_option().cloned().unwrap_or_default();
    let window = |node: &str| -> Result<cell_rust_proto::ledare::Rect, Failure> {
        let source = (graph.nodes.iter())
            .find_map(|n| match &n.kind {
                Some(Kind::Pin(pin)) if pin.name == node => Some(pin.source.as_str()),
                _ => None,
            })
            .ok_or_else(|| unread(&format!("its `about` names {node}, which is no pin")))?;
        (rows.pins.iter())
            .find(|p| p.name == source)
            .and_then(|p| p.shape.as_option())
            .and_then(|shape| shape.rect.as_option())
            .cloned()
            .ok_or_else(|| unread(&format!("the rows place no pin {source}")))
    };
    let (p, q) = (window(&about.first)?, window(&about.second)?);
    let total = [p.y0, p.y1, q.y0, q.y1]
        .into_iter()
        .map(i128::from)
        .sum::<i128>();
    Ok(vec![Source {
        what: format!(
            "the correspondence {name}'s centre, between the pins {} and {}",
            about.first, about.second
        ),
        twice: total.div_euclid(2),
    }])
}

/// The box of the shapes with a net that the placed row `name` owns
/// (`Rows.owners`), as the rows' placement holds a pair of rows of a
/// capacitor to be mirror images of each other.
fn netted(rows: &Rows, name: &str) -> Result<Rect, Failure> {
    let owned = (rows.owners.iter())
        .filter(|owner| owner.row == name)
        .filter_map(|owner| usize::try_from(owner.shape).ok())
        .filter_map(|at| rows.shapes.get(at))
        .filter(|shape| !shape.net.is_empty())
        .map(|shape| cell_tree::rect(shape.rect.as_option()));
    Rect::bounding(owned)
        .ok_or_else(|| Failure::Unread(format!("the row {name} owns no shape with a net")))
}

/// `twice`, a doubled height of the drawn cell's, in the 64 bits that a
/// strip holds it in: refused, a traceback naming `said`'s block, past
/// them.
fn twice_i64(twice: i128, said: &Said<'_>) -> Result<i64, Failure> {
    i64::try_from(twice).map_err(|_| {
        raised(
            said.block.as_bytes(),
            "OverflowError",
            format!("an axis height, twice over, of {twice} nm past 64 bits"),
        )
    })
}

/// Half of `twice`, as a height in nm, ".5" where it is odd.
pub fn halved(twice: i128) -> String {
    let sign = if twice < 0 { "-" } else { "" };
    let whole = twice.unsigned_abs();
    let half = if whole % 2 == 1 { ".5" } else { "" };
    format!("{sign}{}{half}", whole / 2)
}

#[cfg(test)]
#[path = "strips_tests.rs"]
mod tests;
