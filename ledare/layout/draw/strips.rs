// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The strips of a layout of several frames (proposals/done/frame_fill.md, step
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
//!   that it makes its own image, its window's centre; and each row of
//!   cells that it says it relies on, the height that its subcell's cell
//!   records as its own image top to bottom, moved by its placement, which
//!   a quarter turn lays across (step 7). Every source must give one
//!   height, and every such statement of the frame the same one, or the
//!   layout is refused naming each source and its height; a statement with
//!   no source is refused, as no height is guessed (the user's decision 6).
//!
//! A layout of one frame writes none, and keeps `Cell.top_to_bottom`; nor
//! does a subcell's own drawing, whose cell its block's flattens. A
//! subcell's own drawing of one frame that says of a height that it is its
//! own image about it records that height in its cell, or why its sources
//! give none (`Geometry.twice_axis_y`, `axis_unsettled`), for a frame of its
//! placer that relies on it. The fill's gate, the PDK's `Fill.mirrored`
//! and the module's pairs, stays the fill's.

use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::ffi::OsStrExt;

use cell_rust_proto::ledare::FillStrip;
use draw_inputs::{Failure, Inputs, os_unread, raised};
use draw_rows::row_cells::{OwnAxis, RowCell};
use draw_rows::{Drawing, Object, strip_edges};
use expansion_rust_proto::ledare::stick::{AxisHeight, Expanded};
use geometry::{Rect, Transform};
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::boundary::Side;
use graph_rust_proto::ledare::routing::correspondence::Axis;
use lowering_rust_proto::ledare::lowering::Drawn;
use placed_rust_proto::ledare::rows::Rows;

use crate::applied::{bbox, placed};
use crate::{Refusal, Said, axis_grid};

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
    if let Some(part) = &inputs.part {
        let grid = inputs.tech.grid();
        return own_axis(drawing, &part.name, expanded, drawn, grid, said);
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
            let whose = format!("the frame `{}`'s", frame.name);
            match settled(&whose, asked, expanded, drawn, rows, drawing)? {
                Ok(twice) => Some(twice_i64(twice, said)?),
                Err(Unsettled { at, words, .. }) => return Err(refuse_at(said, at, &words)),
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

/// Formats a refusal located at byte offset `at` of `said`'s file.
fn refuse_at(said: &Said<'_>, at: u32, words: &str) -> Refusal {
    let text = match std::fs::read(std::path::Path::new(said.path)) {
        Ok(text) => text,
        Err(error) => return os_unread(said.path, said.path, &error).into(),
    };
    let place = match failure_words::located_at(said.name, &text, at as usize) {
        Ok(place) => place,
        Err(error) => return raised(said.path.as_bytes(), error.class, error.words).into(),
    };
    Failure::Refused(format!("{}: {place}: {words}", said.block)).into()
}

/// Why a frame's axis height can't be settled: where its statement's text
/// starts, what to say there, and whether its sources actively disagreed on
/// distinct heights (refused even in a subcell's own drawing before writing
/// a height) versus providing no source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsettled {
    pub at: u32,
    pub words: String,
    pub disagree: bool,
}

/// The one height, twice over, about which frame `frame`'s strip is
/// mirrored top to bottom, of its statements' sources, `heights`, each
/// statement with its own: refused at a statement that has none, or whose
/// sources give two heights, naming each source and its height; and at the
/// second statement whose height differs from the first's, naming both.
pub fn height(frame: &str, heights: &[(&AxisHeight, Vec<Source>)]) -> Result<i128, Unsettled> {
    height_of(&format!("the frame `{frame}`'s"), heights)
}

/// [`height`] of what `whose` names, "the frame `core`'s" or "the subcell
/// `stage`'s", which the refusals say.
fn height_of(whose: &str, heights: &[(&AxisHeight, Vec<Source>)]) -> Result<i128, Unsettled> {
    let mut settled: Option<(&AxisHeight, i128)> = None;
    for (axis, sources) in heights {
        let Some(first) = sources.first() else {
            return Err(Unsettled {
                at: axis.start,
                words: format!(
                    "{} asks for {whose} fill mirrored top to bottom, but nothing establishes \
                     the height about which: it pairs no node, makes no rail its own image, and \
                     makes no two passive rows each other's images; pair something under it, or \
                     draw a rail or a pair of capacitor or resistor rows on its axis",
                    axis.statement
                ),
                disagree: false,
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
                    "{} asks for {whose} fill mirrored top to bottom, but what establishes its \
                     axis gives {} heights: {}; the fill would be mirrored about the wrong one, \
                     so stand them at one height, as gaps that its statement holds equal would",
                    axis.statement,
                    distinct.len(),
                    said.join(", ")
                ),
                disagree: true,
            });
        }
        match settled {
            None => settled = Some((axis, first.twice)),
            Some((before, twice)) if twice != first.twice => {
                return Err(Unsettled {
                    at: axis.start,
                    words: format!(
                        "{whose} statements ask for its fill mirrored top to bottom about two \
                         heights: {} about y = {} nm, and {} about y = {} nm; a frame's fill is \
                         mirrored about one",
                        before.statement,
                        halved(twice),
                        axis.statement,
                        halved(first.twice)
                    ),
                    disagree: true,
                });
            }
            Some(_) => {}
        }
    }
    Ok(settled.map_or(0, |(_, twice)| twice))
}

/// The one height, twice over, about which `whose` fill is mirrored top
/// to bottom, of `asked`, its statements that ask for it, each with its
/// sources where the rows finally stand, `rows`, the lowering drew,
/// `drawn`, and `drawing` places its rows of cells' subcells ([`sources`],
/// [`subcells`]); or why there is none, at the statement's place
/// ([`height_of`]).
fn settled(
    whose: &str,
    asked: &[AxisHeight],
    expanded: &Expanded,
    drawn: &Drawn,
    rows: &Rows,
    drawing: &Drawing,
) -> Result<Result<i128, Unsettled>, Failure> {
    let mut heights = Vec::with_capacity(asked.len());
    for axis in asked {
        let mut found = sources(axis, expanded, drawn, rows)?;
        match subcells(axis, drawing) {
            Ok(more) => found.extend(more),
            Err(words) => {
                return Ok(Err(Unsettled {
                    at: axis.start,
                    words,
                    disagree: false,
                }));
            }
        }
        heights.push((axis, found));
    }
    Ok(height_of(whose, &heights))
}

/// The heights, twice over, of the subcells that `axis` relies on, each in
/// a row of cells that it names (`AxisHeight.cells`): the height that the
/// subcell's cell records as its own image top to bottom, in its own
/// coordinates (`OwnAxis`), moved by its placement in `drawing`, where the
/// rows finally put it. Refused, in the statement's words: a row that
/// places no subcell alone, a subcell whose own drawing recorded no
/// height, saying why, and one that the row turns a quarter, which lays
/// its axis across (proposals/done/frame_fill.md, step 7).
fn subcells(axis: &AxisHeight, drawing: &Drawing) -> Result<Vec<Source>, String> {
    let mut found = Vec::new();
    for row in &axis.cells {
        let placed: Vec<&RowCell> = (drawing.rows.row_cells.iter())
            .filter_map(|o| match o {
                Object::RowCell(cell) if cell.row == *row => Some(&**cell),
                _ => None,
            })
            .collect();
        let relies = format!(
            "{} relies on the row of cells {row}'s subcell's own axis",
            axis.statement
        );
        let alone = || format!("{relies}, but the row places no subcell alone");
        let [cell] = placed.as_slice() else {
            return Err(alone());
        };
        let OwnAxis::Subcell {
            twice_axis_y,
            unsettled,
            ..
        } = &cell.own_axis
        else {
            return Err(alone());
        };
        let Some(own) = twice_axis_y else {
            let why = if unsettled.is_empty() {
                "its layout says of no height that it is its own image about it: a diagram's \
                 `mirror_y` without `within` in its one frame, or a script's \
                 `mirrored_fill(axis = ...)` (or `mirrored_fill()` with `images`), says it"
                    .to_string()
            } else {
                unsettled.clone()
            };
            return Err(format!(
                "{relies}, but `{}`'s own drawing records no height: {why}",
                cell.name
            ));
        };
        let at = (drawing.cell.placements.iter())
            .find(|p| p.name == cell.name)
            .map(|p| Transform {
                x: p.x,
                y: p.y,
                rotation: p.rotation,
                mirror: p.mirror,
            })
            .ok_or_else(|| format!("{relies}, but the drawing places no `{}`", cell.name))?;
        if at.rotation.rem_euclid(180) == 90 {
            return Err(format!(
                "{relies}, but the row turns `{}` by {}, which lays its axis across, where no \
                 height can stand on it",
                cell.name, at.rotation
            ));
        }
        // Where the placement puts the line y = own / 2: turned 180 or
        // mirrored, the other way up.
        let beyond = || format!("{relies}, but its placement moves it past 128 bits");
        let (_, low) = at.wide_point(0, 0).ok_or_else(beyond)?;
        let (_, high) = at.wide_point(0, 1).ok_or_else(beyond)?;
        found.push(Source {
            what: format!("the subcell `{}`'s own axis, in the row {row}", cell.name),
            twice: (high - low) * i128::from(*own) + 2 * low,
        });
    }
    Ok(found)
}

/// Of a subcell's own drawing, named `name`, whose layout of one frame says
/// of a height that it is its own image about it
/// (`Expanded.top_to_bottom_axes`), that height twice over, which its cell
/// records for a frame of its placer that relies on it
/// (`Geometry.twice_axis_y`), its sources read as a frame's among several
/// are: refused at the statement's place before writing a height where the
/// sources actively disagree on distinct heights; or, where they give none,
/// recording why in a refusal's words (`Geometry.axis_unsettled`), which a
/// frame relying on the subcell quotes, as nothing else refuses the
/// subcell's own fill, mirrored about its box's middle row. A height between
/// two points of `grid` is recorded with what put it there
/// (`Geometry.axis_off_grid`), which a refusal of its placer's quotes.
fn own_axis(
    drawing: &mut Drawing,
    name: &str,
    expanded: &Expanded,
    drawn: &Drawn,
    grid: i64,
    said: &Said<'_>,
) -> Result<(), Refusal> {
    if expanded.top_to_bottom_axes.is_empty() {
        return Ok(());
    }
    let found = placed(drawing)?;
    let none = Rows::default();
    let rows = found.rows.as_option().unwrap_or(&none);
    own_axis_in(drawing, name, expanded, drawn, rows, grid, said)
}

fn own_axis_in(
    drawing: &mut Drawing,
    name: &str,
    expanded: &Expanded,
    drawn: &Drawn,
    rows: &Rows,
    grid: i64,
    said: &Said<'_>,
) -> Result<(), Refusal> {
    let asked = &expanded.top_to_bottom_axes;
    if asked.is_empty() {
        return Ok(());
    }
    let whose = format!("the subcell `{name}`'s");
    match settled(&whose, asked, expanded, drawn, rows, drawing)? {
        Ok(twice) => {
            drawing.cell.twice_axis_y = Some(twice_i64(twice, said)?);
            if axis_grid::is_off(twice, grid) {
                drawing.cell.axis_off_grid =
                    axis_grid::off_grid(asked, expanded, rows, drawing, grid);
            }
        }
        Err(Unsettled {
            at,
            words,
            disagree: true,
        }) => return Err(refuse_at(said, at, &words)),
        Err(Unsettled { words, .. }) => drawing.cell.axis_unsettled = words,
    }
    Ok(())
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
    let [(_, p), (_, q)] = about_windows(name, expanded, rows)?;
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

/// The windows of the two pins that the correspondence `name` of `expanded`'s
/// graph is centred between, its `about`, each with its name among the pins of
/// `rows`, where they place them.
pub(crate) fn about_windows(
    name: &str,
    expanded: &Expanded,
    rows: &Rows,
) -> Result<[(String, cell_rust_proto::ledare::Rect); 2], Failure> {
    let unread = |what: &str| Failure::Unread(format!("the correspondence {name}: {what}"));
    let graph = (expanded.graph.as_option()).ok_or_else(|| unread("there is no graph"))?;
    let about = (graph.correspondences.iter())
        .find(|c| c.name == name)
        .map(|c| c.about.as_option().cloned().unwrap_or_default())
        .ok_or_else(|| unread("the graph holds none of that name"))?;
    let window = |node: &str| -> Result<(String, cell_rust_proto::ledare::Rect), Failure> {
        let source = (graph.nodes.iter())
            .find_map(|n| match &n.kind {
                Some(Kind::Pin(pin)) if pin.name == node => Some(pin.source.as_str()),
                _ => None,
            })
            .ok_or_else(|| unread(&format!("its `about` names {node}, which is no pin")))?;
        let rect = (rows.pins.iter())
            .find(|p| p.name == source)
            .and_then(|p| p.shape.as_option())
            .and_then(|shape| shape.rect.as_option())
            .cloned()
            .ok_or_else(|| unread(&format!("the rows place no pin {source}")))?;
        Ok((source.to_string(), rect))
    };
    Ok([window(&about.first)?, window(&about.second)?])
}

/// The box of the shapes with a net that the placed row `name` owns
/// (`Rows.owners`), as the rows' placement holds a pair of rows of a
/// capacitor to be mirror images of each other.
pub(crate) fn netted(rows: &Rows, name: &str) -> Result<Rect, Failure> {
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
