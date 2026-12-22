// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the rules can draw of a via (`primitives::via`): a via refused
//! whose pads or regions pass the 64 bits in which they compute, or whose
//! pads they would draw empty, before they draw it; and the cuts of a via's
//! stack that its natural pads hold one of (`natural_single_cuts`).

use std::collections::BTreeSet;

use devices::primitives::{self, Around};
use exact::{Ordered, floor_div_wide};
use geometry::Rect;
use graph_rust_proto::ledare::routing::{Segment, Via};
use placing::Region;
use reading::Read;
use shapes::Shape;
use tech::Tech;

use super::{Error, of};

/// `regions`, by cut, that via `n`'s cuts fill, as the rules take them:
/// refused where an edge of one passes the 64 bits in which they take a
/// rectangle, before they take them.
pub(super) fn regions_held(
    n: &Via,
    regions: &Ordered<String, Region>,
) -> Result<Vec<(String, Rect)>, Error> {
    regions
        .iter()
        .map(|(cut, region)| match region.rect() {
            Some(rect) => Ok((cut.clone(), rect)),
            None => Err(Error::Layout(format!(
                "{}: its {cut} cuts' region {}, past the 64 bits in which the rules take a \
                 rectangle",
                n.name,
                region.text()
            ))),
        })
        .collect()
}

/// Via `n` whose pads `primitives::via` could compute past the 64 bits in
/// which the rules take their area, refused before it computes them, a
/// restriction of the input (decisions/routing.md, "The lowering's
/// requests and its results, ... are messages ..."): a bound that covers
/// each of its sums, from its stack's largest figures, rather than an exact
/// condition, which would copy its sums and change with them.
/// Its pads stand within half a cut's size, an enclosure of one of its cuts
/// by a rule, a figure of `around`, half a conductor's least width and two
/// grid steps, the largest of each, and a nm, of its point, and the
/// farthest edge of its cuts' `regions` and their cuts' space or their
/// array's further where it fills regions: so twice that holds the pads
/// across, its square their area, and each sum that they take.
pub(super) fn pads_held(
    tech: &Tech,
    n: &Via,
    regions: &[(String, Rect)],
    around: Option<&Around>,
) -> Result<(), Error> {
    let layout = &tech.pdk().layout;
    let cuts: Vec<_> = tech
        .stack(&n.bottom, &n.top)?
        .into_iter()
        .map(|index| &layout.cuts[index])
        .collect();
    let names: BTreeSet<&str> = cuts.iter().map(|c| c.name.as_str()).collect();
    let joined: BTreeSet<&str> = cuts
        .iter()
        .flat_map(|c| c.below.iter().chain([&c.above]).map(String::as_str))
        .collect();
    let most = |values: &mut dyn Iterator<Item = i64>| -> i128 {
        values.map(|v| i128::from(v).abs()).max().unwrap_or(0)
    };
    let half_up = |v: i128| -floor_div_wide(-v, 2);
    let mut reach = half_up(most(&mut cuts.iter().map(|c| c.size_nm)))
        + most(
            &mut layout
                .rules
                .iter()
                .filter(|r| names.contains(r.other.as_str()))
                .flat_map(|r| [r.enclosure_nm, r.end_enclosure_nm].map(|v| v.unwrap_or(0))),
        )
        + most(
            &mut around
                .map_or(&[][..], Vec::as_slice)
                .iter()
                .flat_map(|(_, by)| by.iter().map(|(_, v)| *v)),
        )
        + half_up(most(
            &mut layout
                .layers
                .iter()
                .filter(|l| joined.contains(l.name.as_str()))
                .map(|l| l.min_width_nm),
        ))
        + 2 * i128::from(tech.grid()).abs()
        + 1;
    if !regions.is_empty() {
        reach += most(&mut regions.iter().flat_map(|(_, r)| [r.x0, r.y0, r.x1, r.y1]));
        reach += most(&mut cuts.iter().flat_map(|c| [c.space_nm, c.array_space_nm]));
    }
    let across = 2 * reach;
    // Past 128 bits, the area is past 64 too.
    if across
        .checked_mul(across)
        .is_none_or(|area| area > i128::from(i64::MAX))
    {
        return Err(Error::Layout(format!(
            "{}: its pads {across} nm across, as far as its cuts' rules and regions reach, an \
             area past the 64 bits in which the rules take one",
            n.name
        )));
    }
    Ok(())
}

/// [`pads_drawable_as`] of pads that run as their layers do, as the tests
/// read it.
#[cfg(test)]
fn pads_drawable(
    tech: &Tech,
    n: &Via,
    regions: &[(String, Rect)],
    around: Option<&Around>,
) -> Result<(), Error> {
    pads_drawable_as(tech, n, regions, around, &[])
}

/// Refuse via `n` whose pads `primitives::via` would draw empty, or whose
/// cuts in a region it would count at a pitch of 0, its own errors, which the
/// lowering takes as a bug's, before it draws them, a request's descriptor
/// that the decoding takes. As it draws each cut of the stack in turn, at the
/// via's point: a cut of no size or less; its region (`regions`) of which the
/// inset by which the pads hold the cuts (`primitives::array_inset`) leaves
/// nothing; a pitch of 0, the array's among them, where the region holds a
/// cut; and each conductor's pad, which an enclosure below 0 empties, the
/// rules' of the cuts, which stand alone or as the array that the region
/// holds, or the PDK's figure for a matched device's cuts (`around`). Each is
/// refused where `primitives::via` would fail, under exactly its condition,
/// in its order, and every rule that it reads before is read in turn, so that
/// its rules' error comes first where it would (a conductor of no least width
/// before a later pad left empty).
///
/// Its pads run as `horizontal` says on its layers, as `primitives::via`
/// draws them (`Stack.horizontal`), and else as their layers run.
pub(super) fn pads_drawable_as(
    tech: &Tech,
    n: &Via,
    regions: &[(String, Rect)],
    around: Option<&Around>,
    horizontal: &[(String, bool)],
) -> Result<(), Error> {
    let layout = &tech.pdk().layout;
    let conductors = tech.conductors();
    let mut bottom = n.bottom.clone();
    for index in tech.stack(&n.bottom, &n.top)? {
        let cut = &layout.cuts[index];
        let size = i128::from(cut.size_nm);
        if size <= 0 {
            return Err(Error::Layout(format!(
                "{}: its {} cut {size} nm wide, which no square holds",
                n.name, cut.name
            )));
        }
        // The stack's cut joins `bottom`, which `primitives::via` stands it
        // on.
        let layers: Vec<&str> = [bottom.as_str(), cut.above.as_str()]
            .into_iter()
            .filter(|layer| conductors.contains(layer))
            .collect();
        let figures: Option<&[(String, i64)]> = around
            .and_then(|by| by.iter().find(|(c, _)| *c == cut.name))
            .map(|(_, figures)| figures.as_slice());
        let (mut width, mut height) = (size, size);
        if let Some((_, region)) = regions.iter().find(|(c, _)| *c == cut.name) {
            let inset = i128::from(primitives::array_inset(tech, &cut.name, &layers, figures)?);
            let w = i128::from(region.x1) - i128::from(region.x0) - 2 * inset;
            let h = i128::from(region.y1) - i128::from(region.y0) - 2 * inset;
            if w <= 0 || h <= 0 {
                return Err(Error::Layout(format!(
                    "{}: its {} cuts' region {region}, of which the inset by which their pads \
                     hold them, {inset} nm, leaves nothing",
                    n.name, cut.name
                )));
            }
            if w >= size && h >= size {
                (width, height) = array_extent(n, cut, w, h)?;
            }
        }
        for &layer in &layers {
            let enclosure = tech.enclosure(layer, &cut.name)?;
            let (sides, ends) = (i128::from(enclosure.sides), i128::from(enclosure.ends));
            let along_x = horizontal
                .iter()
                .find(|(l, _)| l == layer)
                .map_or_else(|| primitives::default_horizontal(tech, layer), |&(_, x)| x);
            let (across_x, across_y) = if along_x {
                (ends, sides)
            } else {
                (sides, ends)
            };
            if width + 2 * across_x <= 0 || height + 2 * across_y <= 0 {
                return Err(Error::Layout(format!(
                    "{}: its {layer} pad around its {} cuts, enclosing them by {sides} nm on their \
                     sides and {ends} nm on their ends, empty",
                    n.name, cut.name
                )));
            }
            // The pad's least width, which `primitives::via` reads next, its
            // rules' error where the descriptor gives none; its area, which
            // it reads after, can't fail where the width doesn't.
            tech.width(layer)?;
            let least = figures
                .and_then(|by| by.iter().find(|(l, _)| l == layer))
                .map_or(0, |&(_, figure)| figure);
            if least != 0 {
                let grow = i128::from(tech.snap_up(least)?);
                if width + 2 * grow <= 0 || height + 2 * grow <= 0 {
                    return Err(Error::Layout(format!(
                        "{}: its {layer} pad around its {} cuts, enclosing them by {grow} nm on \
                         every side, the PDK's figure for a matched device's cuts, empty",
                        n.name, cut.name
                    )));
                }
            }
        }
        bottom = cut.above.clone();
    }
    Ok(())
}

/// How wide and how tall `primitives::via` draws the array of `cut`'s cuts
/// in a region `w` by `h` inside its pads' inset (`primitives::cuts`): as
/// many as fit at the cut's space, or at its array's where they are an
/// array, each count at least one; refused at a pitch of 0, where it would
/// divide by it.
fn array_extent(
    n: &Via,
    cut: &pdk_rust_proto::ledare::Cut,
    w: i128,
    h: i128,
) -> Result<(i128, i128), Error> {
    let size = i128::from(cut.size_nm);
    let counts = |space: i128| -> Result<(i128, i128), Error> {
        if size + space == 0 {
            return Err(Error::Layout(format!(
                "{}: its {} cuts {size} nm wide and {space} nm apart, at a pitch of 0, by which no \
                 count of them in its region divides",
                n.name, cut.name
            )));
        }
        Ok((
            floor_div_wide(w + space, size + space).max(1),
            floor_div_wide(h + space, size + space).max(1),
        ))
    };
    let mut space = i128::from(cut.space_nm);
    let (mut columns, mut rows) = counts(space)?;
    if cut.array_space_nm != 0 && columns.min(rows) >= i128::from(cut.array_cuts) {
        space = i128::from(cut.array_space_nm);
        (columns, rows) = counts(space)?;
    }
    let pitch = (size + space).abs();
    Ok((size + (columns - 1) * pitch, size + (rows - 1) * pitch))
}

/// The cut layers of `via`'s stack on which its natural pads (without a cut
/// choice) hold only a single cut (`natural_single_cuts`): a cut layer whose
/// `widths::arrays` region already fits two or more cuts is omitted so wide
/// multi-cut vias keep their full array rather than being narrowed to a 2-cut
/// choice.
pub fn natural_single_cuts(
    read: &Read,
    pins: &Ordered<String, Shape>,
    via: &Via,
) -> Result<BTreeSet<String>, Error> {
    let tech = read.tech;
    let alias = of(&read.alias, &via.name);
    let net = of(&read.nets, &via.name);
    let meeting: &[Segment] = read.incident.get(alias.as_str()).map_or(&[], Vec::as_slice);
    let continued: BTreeSet<String> = read.continued.iter().map(|(s, _)| s.clone()).collect();
    let (around_map, _) = cuts::matched_vias(read.request, &read.graph, &read.nodes, pins, tech)?;
    let around = around_map.get(via.name.as_str());
    let mut left_out: Vec<String> = Vec::new();
    for w in read.graph.widths.iter().filter(|w| !w.layers.is_empty()) {
        if w.nets.iter().any(|n| n == net.as_str()) {
            left_out = tech
                .pdk()
                .layout
                .metals
                .iter()
                .skip(1)
                .filter(|m| !w.layers.contains(m))
                .cloned()
                .collect();
        }
    }
    let regions = widths::arrays(
        tech,
        via,
        meeting,
        &read.stated,
        &continued,
        &read.terminals,
        &read.rails,
        &read.terminal_pins,
        &read.tracks,
        &left_out,
        around,
    )?;
    let conductors = tech.conductors();
    let mut bottom = via.bottom.clone();
    let mut single = BTreeSet::new();
    for idx in tech.stack(&via.bottom, &via.top)? {
        let cut = &tech.pdk().layout.cuts[idx];
        let size = i128::from(cut.size_nm);
        let layers: Vec<&str> = [bottom.as_str(), cut.above.as_str()]
            .into_iter()
            .filter(|layer| conductors.contains(layer))
            .collect();
        let figures: Option<&[(String, i64)]> = around
            .and_then(|by| by.iter().find(|(c, _)| *c == cut.name))
            .map(|(_, figures)| figures.as_slice());
        let multi = if let Some(region) = regions.get(cut.name.as_str()) {
            let inset = i128::from(primitives::array_inset(tech, &cut.name, &layers, figures)?);
            let w = region.x1 - region.x0 - 2 * inset;
            let h = region.y1 - region.y0 - 2 * inset;
            if w >= size && h >= size {
                let (ew, eh) = array_extent(via, cut, w, h)?;
                ew > size || eh > size
            } else {
                false
            }
        } else {
            false
        };
        if !multi {
            single.insert(cut.name.clone());
        }
        bottom = cut.above.clone();
    }
    Ok(single)
}

#[cfg(test)]
#[path = "drawable_tests.rs"]
mod tests;
