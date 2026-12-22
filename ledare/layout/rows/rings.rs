// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Guard rings: the columns of taps that join a ring's two
//! tap rows at their ends, so that its tap is closed around the rows
//! between them.
//!
//! Native placement asks [`of`] where a ring's columns stand across, before
//! it stacks the rows: as near to the rows that the ring surrounds as the
//! rules between their shapes, implants and gate contacts and the columns'
//! let them. Once the rows are stacked, [`drawn`] draws them from the
//! ring's bottom tap to its top, their contacts in each span between the
//! ring's net's tap rows, as many as fit, and their conductors running on
//! into the tap rows' at the corners and out to the columns' outer edges. A
//! column is a tap row turned upright (`mos::tap_column`), of the ring's
//! tap rows' contact rows and rail width.
//!
//! Every answer is Python's, its divisions rounded down as Python's `//`
//! rounds and the layers' edges kept in the order of Python's dicts.

use devices::mos::{self, TapOptions};
use devices::{Rect, Shape, floor, primitives};
use tech::{LeastRows, Tech};

use crate::checking::in_well;
use crate::stacking::{implant_of, poly_contacts, space_between};
use crate::{Error, Result, difference, least, most, sum};

/// Where a ring's columns stand across: the left column's tap from `left`
/// and the right one's from `right`, each `width` wide, their shapes from
/// `outer_left` to `outer_right`, the rows that it surrounds from
/// `inner`'s left to its right; on the ring's net, of a tap row's `kind`,
/// with `contact_rows` and `rail_width` (0 for the least), its tap rows',
/// and at least `tap_width` wide.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Columns {
    pub left: i64,
    pub right: i64,
    pub width: i64,
    pub outer_left: i64,
    pub outer_right: i64,
    pub inner: (i64, i64),
    pub kind: String,
    pub net: String,
    pub contact_rows: i64,
    pub rail_width: i64,
    pub tap_width: i64,
}

/// What a ring's columns are drawn of: their tap rows' kind, net, rows of
/// contacts, rail width and least height.
#[derive(Clone, Copy, Debug)]
pub struct Column<'a> {
    pub kind: &'a str,
    pub net: &'a str,
    pub contact_rows: i64,
    pub rail_width: i64,
    pub tap_width: i64,
}

/// The one item of `items`, as Python's `(item,) = items`.
fn single<T>(items: Vec<T>) -> Result<T> {
    let found = items.len();
    let mut items = items.into_iter();
    match (items.next(), items.next()) {
        (Some(item), None) => Ok(item),
        (None, _) => Err(Error::value(format!(
            "not enough values to unpack (expected 1, got {found})"
        ))),
        _ => Err(Error::value("too many values to unpack (expected 1)")),
    }
}

/// A column's template, of one span from x = 0, its tap, and its shapes'
/// least x0 and most x1.
fn template_of(
    tech: &Tech,
    least_rows: LeastRows,
    column: &Column<'_>,
) -> Result<(Vec<Shape>, Rect, i64, i64)> {
    let template = template(tech, least_rows, column)?;
    let tap = single(
        template
            .iter()
            .filter(|s| s.layer == "tap")
            .map(|s| s.rect)
            .collect(),
    )?;
    let low = least(template.iter().map(|s| s.rect.x0))?;
    let high = most(template.iter().map(|s| s.rect.x1))?;
    Ok((template, tap, low, high))
}

/// The columns of a ring of `column` around the rows of transistors
/// `inner`, or, around a ring, that ring's rows and its tap rows, which
/// span its columns, as near to them as the rules let them stand.
pub fn of(
    tech: &Tech,
    least_rows: LeastRows,
    inner: &[mos::Row],
    column: &Column<'_>,
) -> Result<Columns> {
    of_in(tech, least_rows, inner, column, &[])
}

/// [`of`], where the column and the rows beside it are one in an n-well
/// and the other not, the n-well's enclosure of the one in it and its space
/// to the one outside it at its connected well's figures, the largest that
/// `well`, its rows' views, give, beside `tech`'s, the ring's view
/// (proposals/done/mosfet_classes.md, "Step 6 design"); `tech`'s alone where
/// `well` is empty.
pub fn of_in(
    tech: &Tech,
    least_rows: LeastRows,
    inner: &[mos::Row],
    column: &Column<'_>,
    well: &[&Tech],
) -> Result<Columns> {
    let (template, tap, low, high) = template_of(tech, least_rows, column)?;
    let left = least(inner.iter().map(|r| r.extent().x0))?;
    let right = most(inner.iter().map(|r| r.extent().x1))?;
    // The right column, its innermost shape the gap beyond `right`; the
    // left one by the mirror images of the rows and of the column, about
    // x = 0, as `gap` reads a column right of a row.
    let mirrored = template
        .iter()
        .map(|s| Ok(Shape::new(&s.layer, flip(&s.rect)?, &s.net)))
        .collect::<Result<Vec<_>>>()?;
    let mut on_right = Vec::with_capacity(inner.len());
    for r in inner {
        on_right.push(gap(
            tech,
            least_rows,
            r,
            &template,
            &tap,
            low,
            right,
            column.kind,
            well,
        )?);
    }
    let on_right = most(on_right)?;
    let mut on_left = Vec::with_capacity(inner.len());
    let flipped = flip(&tap)?;
    for r in inner {
        let image = mirrored_row(r)?;
        on_left.push(gap(
            tech,
            least_rows,
            &image,
            &mirrored,
            &flipped,
            -high,
            -left,
            column.kind,
            well,
        )?);
    }
    let on_left = most(on_left)?;
    let at_left = tech.snap_down(left - on_left - high)?;
    let at_right = tech.snap_up(right + on_right - low)?;
    Ok(Columns {
        left: at_left,
        right: at_right,
        width: tap.width(),
        outer_left: at_left + low,
        outer_right: at_right + high,
        inner: (left, right),
        kind: column.kind.to_string(),
        net: column.net.to_string(),
        contact_rows: column.contact_rows,
        rail_width: column.rail_width,
        tap_width: column.tap_width,
    })
}

/// The columns of a ring of `column` whose left column's tap stands from
/// `left` and the right one's from `right`, as a cell's record of a ring
/// gives them; the rows that it surrounds taken to reach the columns' taps.
/// A column's edge past 64 bits is refused ([`Error::past_64_bits`]).
pub fn standing(
    tech: &Tech,
    least_rows: LeastRows,
    left: i64,
    right: i64,
    column: &Column<'_>,
) -> Result<Columns> {
    let (_, tap, low, high) = template_of(tech, least_rows, column)?;
    // Each column's shapes reach from `low` to `high` of its tap's left
    // edge: the left one's inner and the right one's outer edges among
    // them, which `drawn` places.
    sum(left, high)?;
    sum(right, low)?;
    Ok(Columns {
        left,
        right,
        width: tap.width(),
        outer_left: sum(left, low)?,
        outer_right: sum(right, high)?,
        inner: (sum(left, tap.width())?, right),
        kind: column.kind.to_string(),
        net: column.net.to_string(),
        contact_rows: column.contact_rows,
        rail_width: column.rail_width,
        tap_width: column.tap_width,
    })
}

/// The shapes of a ring's columns of `column` whose left column's tap
/// stands from `left` and the right one's from `right` ([`standing`]),
/// between the ring's net's tap rows `taps`, placed, bottom up ([`drawn`]):
/// as sign-off's check of a source's distance to its taps draws again the
/// columns of a ring that a cell records
/// (ledare/signoff/source_taps/source_taps.py).
pub fn recorded(
    tech: &Tech,
    least_rows: LeastRows,
    (left, right): (i64, i64),
    column: &Column<'_>,
    taps: &[mos::Row],
) -> Result<Vec<Shape>> {
    drawn(
        &standing(tech, least_rows, left, right, column)?,
        tech,
        least_rows,
        taps,
    )
}

/// Where the columns' implant meets the other, the rows', on the left and
/// on the right: halfway between the rows' edges and the columns' taps.
pub fn meeting(columns: &Columns, tech: &Tech) -> Result<(i64, i64)> {
    Ok((
        tech.snap_up(floor(columns.inner.0 + columns.left + columns.width, 2)?)?,
        tech.snap_down(floor(columns.inner.1 + columns.right, 2)?)?,
    ))
}

/// Both columns' shapes, between the ring's net's tap rows `taps`, placed,
/// bottom up, the first its bottom and the last its top: in each span
/// between two of them, as many contacts as fit ([`contact_span`]), and
/// their conductors out to the columns' outer edges, so that they meet the
/// ring's tap rows' rails flush.
pub fn drawn(
    columns: &Columns,
    tech: &Tech,
    least_rows: LeastRows,
    taps: &[mos::Row],
) -> Result<Vec<Shape>> {
    let out_of_range = || Error::Devices(devices::Error::Index("list index out of range".into()));
    let bottom = taps.first().ok_or_else(out_of_range)?;
    let top = taps.last().ok_or_else(out_of_range)?;
    let ends = tech.enclosure("tap", "contact")?.ends;
    let contacts = |row: &mos::Row| -> Vec<Rect> {
        row.shapes
            .iter()
            .filter(|s| s.layer == "contact")
            .map(|s| s.rect)
            .collect()
    };
    let mut spans = Vec::new();
    for pair in taps.windows(2) {
        let (lo, hi) = contact_span(
            tech,
            &contacts(&pair[0]),
            &contacts(&pair[1]),
            columns.contact_rows,
        )?;
        // Unchecked: on both PDKs a contact's size and the span's space
        // together reach further than `ends` (gf180mcuD's 220 and 325 nm
        // against 70), so the span's lower end less `ends` stays above the
        // bottom of the lower row's topmost contact, and its upper end and
        // `ends` below the top of the upper row's lowest one, each within
        // 64 bits as the rows' contacts are.
        let span = (lo - ends, hi + ends);
        // `tap_column` measures each span (`hi - lo`) and refuses one longer
        // than 64 bits hold, as the devices' crate refuses a length past
        // them (commit 33a6db512); this refuses it first, in the rows' words. A ring
        // taller than that whose spans each fit isn't refused, and draws
        // its contacts until memory runs out, as a long gate does.
        difference(span.1, span.0)?;
        spans.push(span);
    }
    let mut reach: Vec<(String, (i64, i64))> =
        vec![("tap".to_string(), (bottom.active.y0, top.active.y1))];
    // The layers of both tap rows; Python's set of them iterated in its
    // own order, which `tap_column` doesn't read, as it finds each layer's
    // reach by name.
    let mut layers: Vec<&str> = Vec::new();
    for s in &bottom.shapes {
        if !layers.contains(&s.layer.as_str()) && top.shapes.iter().any(|t| t.layer == s.layer) {
            layers.push(&s.layer);
        }
    }
    for layer in layers {
        if layer != "tap" && !tech.is_cut(layer) {
            let lo = least(
                bottom
                    .shapes
                    .iter()
                    .filter(|s| s.layer == layer)
                    .map(|s| s.rect.y0),
            )?;
            let hi = most(
                top.shapes
                    .iter()
                    .filter(|s| s.layer == layer)
                    .map(|s| s.rect.y1),
            )?;
            match reach.iter_mut().find(|(l, _)| l == layer) {
                Some((_, ends)) => *ends = (lo, hi),
                None => reach.push((layer.to_string(), (lo, hi))),
            }
        }
    }
    let theirs: Vec<&Shape> = taps
        .iter()
        .flat_map(|row| row.shapes.iter())
        .filter(|s| tech.is_cut(&s.layer))
        .collect();
    let mut out = Vec::new();
    for x0 in [columns.left, columns.right] {
        let options = TapOptions {
            rail_width: columns.rail_width,
            contact_rows: columns.contact_rows,
            array_across: false,
            height: columns.tap_width,
        };
        let drawn = mos::tap_column(
            tech,
            least_rows,
            &columns.kind,
            &columns.net,
            x0,
            &reach,
            &spans,
            options,
        )?;
        for shape in drawn {
            let kept = if shape.layer == "contact" || !tech.is_cut(&shape.layer) {
                true
            } else {
                let mut clear = true;
                for c in theirs.iter().filter(|c| c.layer == shape.layer) {
                    let space = u128::from(tech.cut(&shape.layer)?.space_nm.unsigned_abs());
                    let apart = shape
                        .rect
                        .squared_distance(&c.rect)
                        .is_none_or(|squared| squared >= space * space);
                    if !apart {
                        clear = false;
                        break;
                    }
                }
                clear
            };
            if kept {
                out.push(outward(columns, tech, shape, x0 == columns.left)?);
            }
        }
    }
    Ok(out)
}

/// A column's `shape`, the `left` one's or the right one's, a conductor
/// run on to the column's outer edge where it stops short of it, as a wide
/// tap's rail is narrower than its tap.
fn outward(columns: &Columns, tech: &Tech, shape: Shape, left: bool) -> Result<Shape> {
    if !tech.conductors().contains(&shape.layer.as_str()) || tech.is_cut(&shape.layer) {
        return Ok(shape);
    }
    let r = shape.rect;
    let rect = if left {
        Rect::checked(r.x0.min(columns.outer_left), r.y0, r.x1, r.y1)?
    } else {
        Rect::checked(r.x0, r.y0, r.x1.max(columns.outer_right), r.y1)?
    };
    Ok(Shape { rect, ..shape })
}

/// Where a guard ring's column of `contact_rows` rows of contacts may stand
/// its contacts between two of its tap rows, whose contacts are `lower` and
/// `upper`, along it: from a contact's space above the lower's to a
/// contact's space below the upper's, as `primitives::ring_gap` keeps it.
pub fn contact_span(
    tech: &Tech,
    lower: &[Rect],
    upper: &[Rect],
    contact_rows: i64,
) -> Result<(i64, i64)> {
    let space = primitives::ring_gap(tech, contact_rows)?;
    Ok((
        sum(most(lower.iter().map(|r| r.y1))?, space)?,
        difference(least(upper.iter().map(|r| r.y0))?, space)?,
    ))
}

/// A column of `column` from x = 0, of one span, whose shapes across give
/// where its columns' shapes stand.
fn template(tech: &Tech, least_rows: LeastRows, column: &Column<'_>) -> Result<Vec<Shape>> {
    let top = 4 * least_tap(tech)?;
    // Every layer from y = 0 to the template's height, as Python's dict of
    // "tap" and the conductors.
    let mut whole: Vec<(String, (i64, i64))> = Vec::new();
    for layer in std::iter::once("tap").chain(tech.conductors()) {
        if !whole.iter().any(|(l, _)| l == layer) {
            whole.push((layer.to_string(), (0, top)));
        }
    }
    let options = TapOptions {
        rail_width: column.rail_width,
        contact_rows: column.contact_rows,
        array_across: false,
        height: column.tap_width,
    };
    Ok(mos::tap_column(
        tech,
        least_rows,
        column.kind,
        column.net,
        0,
        &whole,
        &[(0, top)],
        options,
    )?)
}

/// The diffusion layer of a row of `kind`, a tap's or a transistor's.
fn active(kind: &str) -> &'static str {
    if kind == "ptap" || kind == "ntap" {
        "tap"
    } else {
        "diff"
    }
}

/// The least length of a tap that holds a contact.
fn least_tap(tech: &Tech) -> Result<i64> {
    Ok(tech.cut("contact")?.size_nm + 2 * tech.enclosure("tap", "contact")?.ends)
}

/// `r` mirrored about x = 0.
fn flip(r: &Rect) -> Result<Rect> {
    Ok(Rect::checked(-r.x1, r.y0, -r.x0, r.y1)?)
}

/// `row` mirrored about x = 0: its shapes, diffusion and butted taps.
fn mirrored_row(row: &mos::Row) -> Result<mos::Row> {
    Ok(mos::Row {
        shapes: row
            .shapes
            .iter()
            .map(|s| Ok(Shape::new(&s.layer, flip(&s.rect)?, &s.net)))
            .collect::<Result<_>>()?,
        terminals: Vec::new(),
        bottom: row.bottom,
        top: row.top,
        active: flip(&row.active)?,
        kind: row.kind.clone(),
        device_class: row.device_class.clone(),
        net: String::new(),
        rail: None,
        contact_rows: 1,
        fingers: Vec::new(),
        dummies: Vec::new(),
        end: 0,
        butts: row.butts.iter().map(flip).collect::<Result<_>>()?,
        sized: Vec::new(),
        heads: Vec::new(),
        channels: Vec::new(),
    })
}

/// The least gap from `right`, the rows' right edge, to the innermost
/// shape of a column of `kind`, `column` drawn with its innermost at `low`
/// and its tap at `tap`, right of `row`.
#[allow(clippy::too_many_arguments)]
fn gap(
    tech: &Tech,
    least_rows: LeastRows,
    row: &mos::Row,
    column: &[Shape],
    tap: &Rect,
    low: i64,
    right: i64,
    kind: &str,
    well: &[&Tech],
) -> Result<i64> {
    let mut need = 0;
    let mut rightmost: Vec<(&str, i64)> = Vec::new();
    for s in &row.shapes {
        match rightmost.iter_mut().find(|(l, _)| *l == s.layer) {
            Some((_, edge)) => *edge = (*edge).max(s.rect.x1),
            None => rightmost.push((&s.layer, s.rect.x1)),
        }
    }
    let mut leftmost: Vec<(&str, i64)> = Vec::new();
    for s in column {
        match leftmost.iter_mut().find(|(l, _)| *l == s.layer) {
            Some((_, start)) => *start = (*start).min(s.rect.x0),
            None => leftmost.push((&s.layer, s.rect.x0)),
        }
    }
    for (la, edge) in &rightmost {
        for (lb, start) in &leftmost {
            let space = space_between(tech, least_rows, la, lb)?;
            if space != 0 {
                need = need.max(space - (start - low) - (right - edge));
            }
        }
    }
    let implant = implant_of(&row.kind);
    let column_implant = implant_of(kind);
    let tap_at = tap.x0 - low;
    if in_well(&row.kind) != in_well(kind) {
        let (inside, outside) = if in_well(&row.kind) {
            (active(&row.kind), "tap")
        } else {
            ("tap", active(&row.kind))
        };
        let mut enclosure = tech.enclosure("nwell", inside)?.sides;
        let mut space = tech.space("nwell", Some(outside))?;
        if !well.is_empty() {
            enclosure = enclosure.max(crate::stacking::well_enclosure(well, inside)?);
            space = space.max(crate::stacking::well_space_to(well, outside)?);
        }
        need = need.max(enclosure + space - tap_at - (right - row.active.x1));
    }
    if implant == column_implant {
        return Ok(need);
    }
    let reach = tech.enclosure(column_implant, "tap")?.sides;
    // The implants meet halfway between `right` and the column's tap
    // (`meeting`), so that the distance between them is twice what each
    // must reach: the column's implant past its tap, the row's past its
    // diffusion, and, where the PDK keeps p+ off gate contacts (SKY130's
    // licon.9), the column's p+ from the row's gate contacts.
    let enclosure = tech.enclosure(implant, "diff")?.sides;
    need = need.max(2 * reach.max(enclosure + row.active.x1 - right) - tap_at);
    let clearance = tech.pdk().layout.mos.poly_contact_to_pplus_nm;
    if clearance != 0 && column_implant == "pplus" {
        for contact in poly_contacts(row) {
            need = need.max(2 * (contact.x1 + clearance - right) - tap_at);
        }
    }
    Ok(need)
}

#[cfg(test)]
#[path = "rings_tests.rs"]
mod tests;
