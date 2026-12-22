// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The meets between a frame's rows of cells: rows that meet are
//! neighbours across a pinned gap, and their pins and the metal of these
//! join where the rows stand.

use std::collections::{BTreeMap, BTreeSet};

use devices::{Rect, Shape};
use placed::Gap;

use super::{Given, Native, Placing, refused};
use crate::declarations::{Meet, instances_repr, located, meet_repr};
use crate::instances::{self as cells, Named, Pairs};
use crate::stacking;
use crate::{Result, seams};

/// Refuse a meet whose rows, `rows`' (top to bottom), aren't neighbours,
/// or stand across a gap that the layout doesn't pin (`stated`, top to
/// bottom, as `words` write them), which a lowering may widen: a meet's
/// pins join by touching.
pub(super) fn neighbours(
    rows: &[Native],
    meets: &[Meet],
    stated: &[Gap],
    words: &[String],
) -> Placing<()> {
    for meet in meets {
        let at = |name: &str| {
            rows.iter()
                .position(|r| r.name() == name)
                .expect("a meet's row of cells")
        };
        let (a, b) = (at(&meet.a.row), at(&meet.b.row));
        let code = located(&meet.source, &meet_repr(meet));
        if a.abs_diff(b) != 1 {
            return refused(format!(
                "{code}: rows {} and {} aren't neighbours, so their pins can't touch: a meet \
                 joins the pins of two neighbouring rows",
                meet.a.row, meet.b.row
            ));
        }
        let k = a.min(b);
        if !matches!(stated[k], Gap::Pinned(_)) {
            return refused(format!(
                "{code}: the gap between rows {} and {} is {}, which a lowering may widen: a \
                 meet's pins join by touching, so pin that gap at 0",
                rows[k].name(),
                rows[k + 1].name(),
                words[k]
            ));
        }
    }
    Ok(())
}

/// Of each of `instance_rows`, the pins of it that each of `meets` joins,
/// by the meet's index: its `a` pins or its `b` pins of `pairs`.
pub(super) fn met_pins(
    meets: &[Meet],
    pairs: &[Pairs],
    instance_rows: &[Named<'_>],
) -> Vec<Vec<(usize, Vec<cells::PinAt>)>> {
    let mut found: Vec<Vec<(usize, Vec<cells::PinAt>)>> = vec![Vec::new(); instance_rows.len()];
    for (m, (meet, at)) in meets.iter().zip(pairs).enumerate() {
        for (pins, a) in [(&meet.a, true), (&meet.b, false)] {
            let k = instance_rows
                .iter()
                .position(|r| r.name == pins.row)
                .expect("a meet's row of cells");
            let these = at.iter().map(|p| if a { p.0 } else { p.1 }).collect();
            found[k].push((m, these));
        }
    }
    found
}

/// Refuse a meet whose pairs of pins, `pairs`', don't touch once the rows
/// stand at `offsets` (bottom up), or whose net's metal within its pins
/// (`met_pins`, by row of `instance_rows`, `rows`' rows of cells as placed
/// across), merged on each layer alone, doesn't join on the layer where
/// the rows meet, or leaves a gap under the layer's space between the two
/// rows' metal, a notch, corner to corner too ([`cells::unjoined`]): the
/// stacking keeps no space within the metal that a meet joins. Metal
/// outside the pins keeps its space from the other row as any other does,
/// and metal of two layers none.
#[allow(clippy::too_many_arguments)]
pub(super) fn touching(
    given: &Given<'_>,
    rows: &[Native],
    meets: &[Meet],
    pairs: &[Pairs],
    instance_rows: &[Named<'_>],
    met_pins: &[Vec<(usize, Vec<cells::PinAt>)>],
    offsets: &[i64],
) -> Placing<()> {
    // A row of cells as placed, its cells where they stand, and its index
    // among `instance_rows`.
    let standing = |name: &str| -> (cells::Drawn, usize) {
        let k = rows
            .iter()
            .position(|r| r.name() == name)
            .expect("a meet's row of cells");
        let at = instance_rows
            .iter()
            .position(|r| r.name == name)
            .expect("a row of cells");
        let drawn = instance_rows[at]
            .drawn
            .moved(0, offsets[rows.len() - 1 - k]);
        (drawn, at)
    };
    for (m, (meet, found)) in meets.iter().zip(pairs).enumerate() {
        let code = located(&meet.source, &meet_repr(meet));
        let row_pos = |name: &str| {
            rows.iter()
                .position(|r| r.name() == name)
                .expect("a meet's row of cells")
        };
        let a_is_upper = row_pos(&meet.a.row) < row_pos(&meet.b.row);
        let ((a, ka), (b, kb)) = (standing(&meet.a.row), standing(&meet.b.row));
        for (x, y) in found {
            let (pa, pb) = (a.pin(*x), b.pin(*y));
            if pa.checked_site || pb.checked_site {
                let (upper_drawn, upper_at, lower_drawn, lower_at) = if a_is_upper {
                    (&a, *x, &b, *y)
                } else {
                    (&b, *y, &a, *x)
                };
                let (up, lo) = (upper_drawn.pin(upper_at), lower_drawn.pin(lower_at));
                let up_rect = if up.checked_site {
                    up.site_designated_rect.unwrap_or(up.shape.rect)
                } else {
                    up.shape.rect
                };
                let lo_rect = if lo.checked_site {
                    lo.site_designated_rect.unwrap_or(lo.shape.rect)
                } else {
                    lo.shape.rect
                };
                let occ = |d: &cells::Drawn, at: cells::PinAt| {
                    let c = &d.cells[at.cell];
                    let p = &c.pins[at.pin];
                    if p.site_key.is_empty() {
                        format!("{}.{}", c.instance, p.port)
                    } else {
                        format!("{}.{} (site {:?})", c.instance, p.port, p.site_key)
                    }
                };
                let up_occ = occ(upper_drawn, upper_at);
                let lo_occ = occ(lower_drawn, lower_at);
                let min_width = given.tech.layer(&up.shape.layer)?.min_width_nm;
                if up.shape.layer != lo.shape.layer {
                    return refused(format!(
                        "{code}: offered ends {up_occ} (bottom, layer {:?}, x=[{}, {}] at y={} \
                         nm) and {lo_occ} (top, layer {:?}, x=[{}, {}] at y={} nm) are on \
                         different layers (measured shared width: 0 nm)",
                        up.shape.layer,
                        up_rect.x0,
                        up_rect.x1,
                        up_rect.y0,
                        lo.shape.layer,
                        lo_rect.x0,
                        lo_rect.x1,
                        lo_rect.y1,
                    ));
                }
                if up_rect.y0 != lo_rect.y1 {
                    let gap = i128::from(up_rect.y0) - i128::from(lo_rect.y1);
                    return refused(format!(
                        "{code}: offered ends {up_occ} (bottom, layer {:?}, x=[{}, {}] at y={} \
                         nm) and {lo_occ} (top, layer {:?}, x=[{}, {}] at y={} nm) do not meet at \
                         zero gap (vertical offset {gap} nm, measured shared width: 0 nm, requires \
                         at least {min_width} nm)",
                        up.shape.layer,
                        up_rect.x0,
                        up_rect.x1,
                        up_rect.y0,
                        lo.shape.layer,
                        lo_rect.x0,
                        lo_rect.x1,
                        lo_rect.y1,
                    ));
                }
                let overlap = (i128::from(up_rect.x1.min(lo_rect.x1))
                    - i128::from(up_rect.x0.max(lo_rect.x0)))
                .max(0);
                if overlap < i128::from(min_width) {
                    return refused(format!(
                        "{code}: offered ends {up_occ} (bottom, layer {:?}, x=[{}, {}] at y={} \
                         nm) and {lo_occ} (top, layer {:?}, x=[{}, {}] at y={} nm) share only \
                         {overlap} nm on the seam, under {}'s minimum width of {min_width} nm \
                         (extra net metal cannot substitute for offered-end overlap)",
                        up.shape.layer,
                        up_rect.x0,
                        up_rect.x1,
                        up_rect.y0,
                        lo.shape.layer,
                        lo_rect.x0,
                        lo_rect.x1,
                        lo_rect.y1,
                        up.shape.layer,
                    ));
                }
                continue;
            }
            let (p, q) = (pa.shape.rect, pb.shape.rect);
            if p.touches(&q) {
                continue;
            }
            let (above, below) = if a.bbox()?.y0 >= b.bbox()?.y1 {
                (a.bbox()?, b.bbox()?)
            } else {
                (b.bbox()?, a.bbox()?)
            };
            let apart = above.y0 - below.y1;
            let why = if apart > 0 {
                format!(
                    "rows {} and {} stand {apart} nm apart, as the gap stated between them or \
                     the rules between their other shapes ask",
                    meet.a.row, meet.b.row
                )
            } else {
                "a pin doesn't reach the edge of its cell that faces the other row".to_string()
            };
            return refused(format!(
                "{code}: {}'s pin of {} and {}'s of {} don't touch: {why}",
                a.cells[x.cell].instance, meet.a.net, b.cells[y.cell].instance, meet.b.net
            ));
        }
        let this = |pins: &[(usize, Vec<cells::PinAt>)]| -> Vec<(usize, Vec<cells::PinAt>)> {
            pins.iter().filter(|(n, _)| *n == m).cloned().collect()
        };
        // Each part keeps at least the space that the seam's table asks
        // between two shapes of its layer, as the stacking keeps the rest
        // of the two rows' shapes (`seams::clearance_above`).
        let (shapes_a, shapes_b) = (a.shapes(), b.shapes());
        let present: BTreeSet<&str> = shapes_a
            .iter()
            .chain(&shapes_b)
            .map(|s| s.layer.as_str())
            .collect();
        let seamed = |parts: Vec<cells::Part>| -> Result<Vec<cells::Part>> {
            parts
                .into_iter()
                .map(|p| {
                    let layer = p.shape.layer.as_str();
                    let space = seams::space(given.tech, given.least, layer, layer, &present)?;
                    Ok(cells::Part {
                        space: p.space.max(space),
                        ..p
                    })
                })
                .collect()
        };
        let ours = seamed(a.parts(given.tech, given.least, &this(&met_pins[ka]))?)?;
        let theirs = seamed(b.parts(given.tech, given.least, &this(&met_pins[kb]))?)?;
        // Every layer of the meet's pins, backed by metal or not.
        let layers: BTreeSet<String> = found
            .iter()
            .flat_map(|(x, y)| [a.pin(*x).shape.layer.clone(), b.pin(*y).shape.layer.clone()])
            .collect();
        let Some((layer, seam)) = cells::unjoined(given.tech, &ours, &theirs, &layers) else {
            // What the meet joins, the metal of its pins, asks no more than
            // its cells drew for; a piece that another meet of the rows
            // joins is that meet's.
            let shapes: Vec<&[Shape]> = a
                .cells
                .iter()
                .chain(&b.cells)
                .map(|c| c.shapes.as_slice())
                .collect();
            let pin_shapes: Vec<Shape> = found
                .iter()
                .flat_map(|(x, y)| {
                    let pa = a.pin(*x);
                    let pb = b.pin(*y);
                    let mut sa = pa.shape.clone();
                    if pa.checked_site
                        && let Some(dr) = pa.site_designated_rect
                    {
                        sa.rect = dr;
                    }
                    let mut sb = pb.shape.clone();
                    if pb.checked_site
                        && let Some(dr) = pb.site_designated_rect
                    {
                        sb.rect = dr;
                    }
                    [sa, sb]
                })
                .collect();
            let pins: Vec<(&str, Rect)> = pin_shapes
                .iter()
                .map(|s| (s.layer.as_str(), s.rect))
                .collect();
            let ours = stacking::joined_pieces(given.tech, given.least, &shapes)?
                .into_iter()
                .find(|j| j.holds_any(&pins));
            if let Some(found) = ours {
                let name = |k: usize| match a.cells.get(k) {
                    Some(c) => c.instance.clone(),
                    None => b.cells[k - a.cells.len()].instance.clone(),
                };
                return refused(format!(
                    "{code}: where rows {} and {} meet, {}",
                    meet.a.row,
                    meet.b.row,
                    joined_words(&found, &name)
                ));
            }
            continue;
        };
        let opening = format!(
            "{code}: the metal of {} on {layer} at the pins of rows {} and {} doesn't join \
             where they meet",
            meet.a.net, meet.a.row, meet.b.row
        );
        let (ra, rb) = (&meet.a.row, &meet.b.row);
        return refused(match seam {
            cells::Seam::Gap {
                first,
                second,
                squared,
                space,
            } => {
                let how = if squared == 0 {
                    "meet at a corner alone".to_string()
                } else {
                    format!(
                        "stand {} nm apart, under {layer}'s space of {space} nm",
                        (squared as f64).sqrt().round()
                    )
                };
                format!("{opening}: {ra}'s at {first} and {rb}'s at {second} {how}")
            }
            cells::Seam::Neck { from, to, width } => format!(
                "{opening}: {ra}'s and {rb}'s meet only from ({}, {}) to ({}, {}), {} nm, \
                 under {layer}'s least width of {width} nm, a neck of the joined metal",
                from.0,
                from.1,
                to.0,
                to.1,
                (to.0 - from.0) + (to.1 - from.1)
            ),
            _ => {
                let drawn = |parts: &[cells::Part]| parts.iter().any(|p| p.shape.layer == layer);
                match (drawn(&ours), drawn(&theirs)) {
                    (false, false) => format!(
                        "{opening}: neither row's cells draw metal of it at the pins there, \
                         and pins join only by their metal"
                    ),
                    (false, true) => {
                        format!("{opening}: {ra}'s cells draw no metal of it at the pins there")
                    }
                    (true, false) => {
                        format!("{opening}: {rb}'s cells draw no metal of it at the pins there")
                    }
                    (true, true) => format!("{opening}: none of {ra}'s there touches {rb}'s"),
                }
            }
        });
    }
    Ok(())
}

/// The words that refuse metal joined across seams that stand closed,
/// `found` (`stacking::joined_more`), of the cells that `name` names by
/// their indices.
fn joined_words(found: &stacking::Joined, name: &dyn Fn(usize) -> String) -> String {
    let list = |cells: &[usize]| -> String {
        let names: Vec<String> = cells.iter().map(|&k| name(k)).collect();
        match names.as_slice() {
            [] => String::new(),
            [one] => one.clone(),
            [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        }
    };
    format!(
        "the metal of {} on {} joins into {}, which the pieces of {} alone aren't: each cell \
         keeps from its other metal only what its own pieces ask, and its margins by its own \
         shapes",
        list(&found.cells),
        found.layer,
        found.what,
        list(&found.short)
    )
}

/// Refuse a placement where metal that joins across the seams that stand
/// closed between its rows of cells' cells, abutting or met, as the rows
/// stand at `offsets` (bottom up), asks more than a piece of one of its
/// cells' within it (`stacking::joined_pieces`): a backstop over the final
/// geometry, every row of cells' cells together, so that no join that a
/// path of the placement missed stands, as three rows that two meets join,
/// each two of whose plates join narrow and all three wide. A meet's join,
/// which its author asks for, is refused at the first meet whose pins'
/// metal, `pairs`' pins where the rows stand, is of the piece; an
/// abutment's, which the rows' placement falls back from wherever its
/// gates find one, at the row of its first cell.
pub(super) fn joined(
    given: &Given<'_>,
    rows: &[Native],
    meets: &[Meet],
    pairs: &[Pairs],
    instance_rows: &[Named<'_>],
    offsets: &[i64],
) -> Placing<()> {
    // Each row of cells where it stands, by its name.
    let mut standing: BTreeMap<&str, cells::Drawn> = BTreeMap::new();
    for r in instance_rows {
        let k = rows
            .iter()
            .position(|x| x.name() == r.name)
            .expect("a row of cells");
        standing.insert(&r.name, r.drawn.moved(0, offsets[rows.len() - 1 - k]));
    }
    // Each cell where it stands, its row's index among `instance_rows` and
    // its instance.
    let mut names: Vec<(usize, String)> = Vec::new();
    let mut shapes: Vec<&[Shape]> = Vec::new();
    for (at, r) in instance_rows.iter().enumerate() {
        for c in &standing[r.name.as_str()].cells {
            names.push((at, c.instance.clone()));
            shapes.push(&c.shapes);
        }
    }
    let Some(found) = stacking::joined_more(given.tech, given.least, &shapes)? else {
        return Ok(());
    };
    let name = |k: usize| names[k].1.clone();
    let words = joined_words(&found, &name);
    for (meet, at) in meets.iter().zip(pairs) {
        let (a, b) = (
            &standing[meet.a.row.as_str()],
            &standing[meet.b.row.as_str()],
        );
        let pins: Vec<(&str, Rect)> = at
            .iter()
            .flat_map(|(x, y)| [&a.pin(*x).shape, &b.pin(*y).shape])
            .map(|s| (s.layer.as_str(), s.rect))
            .collect();
        if found.holds_any(&pins) {
            let code = located(&meet.source, &meet_repr(meet));
            return refused(format!(
                "{code}: where rows {} and {} meet, {words}",
                meet.a.row, meet.b.row
            ));
        }
    }
    let row = instance_rows[names[found.cells[0]].0].declared;
    let code = located(&row.source, &instances_repr(row));
    let cells: Vec<String> = found.cells.iter().map(|&k| name(k)).collect();
    refused(format!(
        "{code}: {} abut where their merged metal needs more space: {words}",
        cells.join(", ")
    ))
}

#[cfg(test)]
#[path = "meets_tests.rs"]
mod tests;
