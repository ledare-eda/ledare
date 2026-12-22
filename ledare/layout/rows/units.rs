// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A row of capacitor units drawn (`capacitor_units`, docs/layout.md, "Rows
//! of capacitor units"): at each place of its pattern, one unit of a
//! capacitor of the schematic as `passives::capacitor_unit` draws it, a
//! top plate on a bottom plate of its own, turned about its own centre
//! where the row turns its capacitor, with a leg of the bottom plate's
//! metal on the row's `legs` side, whatever the turn; every place at one
//! pitch, the units' extent across and the capacitor rules' space, an
//! empty place keeping its pitch; the row centred on the axis by its
//! places, its top plates' bottom at y = 0.
//!
//! The leg is as wide as a via's pad of one cut between the bottom plate's
//! metal and the metal above is across, centred under its unit, and reaches
//! at least as far from the top plate as the PDK's decks take the bottom
//! plate to reach (`CapacitorLayout.plate_reach_nm`), at least as long as
//! it is wide ([`leg`]): so its foot stands where the decks' plate ends, or
//! beyond, and the row's bound, which ends at the feet and keeps the
//! plate's space on its layer, holds a pad that an order puts beyond it the
//! space from the decks' plate (decisions/rows.md, "A row of capacitor
//! units draws ...").
//!
//! Its terminals are each unit's two: `a.<k>`, the unit's pad over its top
//! plate, on the metal above the bottom plate, and `b.<k>`, the leg's foot,
//! a window as wide as the leg and as long, at its end; k counts the
//! capacitor's units in the row from the left.

use std::collections::{BTreeMap, BTreeSet};

use devices::passives::{self, Capacitor, Drawing, Terminal};
use devices::{Rect, Shape};
use pdk_rust_proto::ledare::CapacitorLayout;
use python_format::format_g;
use tech::Tech;

use crate::declarations::{CapacitorUnits, EMPTY_PLACE, unit_places_all, unit_turn};
use crate::{Error, Result};

/// A unit's leg: its width across and the least length that the row draws
/// it at, along, from the bottom plate's edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Leg {
    pub width: i64,
    pub least: i64,
}

/// The capacitor rules that draw `device`.
pub fn rules<'a>(tech: &'a Tech, device: &Capacitor) -> Result<&'a CapacitorLayout> {
    tech.pdk()
        .layout
        .capacitors
        .iter()
        .find(|c| c.cell == device.cell)
        .ok_or_else(|| {
            Error::Rows(format!(
                "{}'s layout rules don't draw {}",
                tech.name(),
                device.cell
            ))
        })
}

/// The metal above the bottom plate, which the top plates' pads are on and
/// the tracks that a row's channel holds.
pub fn above<'a>(tech: &'a Tech, rules: &CapacitorLayout) -> Result<&'a str> {
    Ok(&tech.cut(&rules.plate_cut)?.above)
}

/// The leg of a unit of `rules`' capacitor on `tech`: as wide as a via's
/// pad of one cut between the bottom plate's metal and the metal above is
/// across, at least the metal's width, an even number of grid steps, so
/// that it stands centred under its unit; and at least as long as the
/// decks' plate reaches past the drawn bottom plate, `plate_reach_nm` less
/// the bottom plate's enclosure of the top plate, which is alike on every
/// side, so whatever the unit's turn, and at least as long as it is wide,
/// on the grid. On a PDK whose decks don't grow the plate
/// (`plate_reach_nm` unset), the leg is as long as it is wide.
pub fn leg(tech: &Tech, rules: &CapacitorLayout) -> Result<Leg> {
    let above = above(tech, rules)?;
    let cut = &tech.pdk().layout.cuts[tech.cut_between(&rules.bottom, above)?];
    let pad = cut.size_nm + 2 * tech.enclosure(&rules.bottom, &cut.name)?.sides;
    let steps = 2 * tech.grid();
    let width = devices::ceil(pad.max(tech.width(&rules.bottom)?), steps)? * steps;
    let around = tech.enclosure(&rules.bottom, &rules.plate)?.sides;
    let least = tech.snap_up(width.max(rules.plate_reach_nm - around))?;
    Ok(Leg { width, least })
}

/// A unit of `device` turned counterclockwise by `angle`, about the
/// origin, as a row of a capacitor turns its drawing.
fn turned(rect: Rect, angle: i64) -> Result<Rect> {
    Ok(match angle {
        90 => Rect::checked(-rect.y1, rect.x0, -rect.y0, rect.x1)?,
        180 => Rect::checked(-rect.x1, -rect.y1, -rect.x0, -rect.y0)?,
        270 => Rect::checked(rect.y0, -rect.x1, rect.y1, -rect.x0)?,
        _ => rect,
    })
}

/// The extent of a unit of `device` as drawn, turned by `angle`: its
/// bottom plate's width across and its height along.
pub fn extent(tech: &Tech, device: &Capacitor, angle: i64) -> Result<(i64, i64)> {
    let rules = rules(tech, device)?;
    let around = tech.enclosure(&rules.bottom, &rules.plate)?;
    let (w, l) = (
        device.width + 2 * around.sides,
        device.length + 2 * around.sides,
    );
    Ok(if angle % 180 == 90 { (l, w) } else { (w, l) })
}

/// `nm` in um, as the rows' messages write a length.
fn um(nm: i64) -> String {
    format_g(nm as f64 / 1000.0)
}

/// The units of `declaration` drawn, its capacitors `capacitors` of the
/// schematic, each unit's leg `length` long, which the placement gives as
/// the least that the PDK allows ([`leg`]); or why they can't be, after
/// `code`, the row's code where it was written: a place that is no
/// capacitor of the schematic, capacitors of two classes, which two
/// capacitor rules would draw, units of two extents as drawn, and a leg
/// shorter than the least.
pub fn drawn(
    tech: &Tech,
    declaration: &CapacitorUnits,
    capacitors: &BTreeMap<String, Capacitor>,
    length: Option<i64>,
    code: &str,
) -> Result<Drawing> {
    let refused = |words: String| Error::Rows(format!("{code}: {words}"));
    let names = declaration.names();
    let unknown: Vec<&str> = names
        .iter()
        .filter(|n| !capacitors.contains_key(*n))
        .map(String::as_str)
        .collect();
    if !unknown.is_empty() {
        return Err(refused(format!(
            "{} {} of the schematic",
            unknown.join(", "),
            if unknown.len() == 1 {
                "is no capacitor"
            } else {
                "are no capacitors"
            }
        )));
    }
    let first = &capacitors[&names[0]];
    if let Some(other) = names.iter().find(|n| capacitors[*n].cell != first.cell) {
        return Err(refused(format!(
            "{} is a {} and {other} a {}; a row's units are of one capacitor class, which one \
             rule draws",
            names[0], first.cell, capacitors[other].cell
        )));
    }
    let rules = rules(tech, first)?;
    let extents: Vec<(&String, (i64, i64))> = names
        .iter()
        .map(|n| Ok((n, extent(tech, &capacitors[n], unit_turn(declaration, n))?)))
        .collect::<Result<_>>()?;
    let (head, (width, height)) = extents[0];
    if let Some((other, (w, h))) = extents.iter().find(|(_, e)| *e != (width, height)) {
        return Err(refused(format!(
            "its units are of one extent as drawn, but {head}'s are {} by {} um and {other}'s \
             {} by {} um, across by along",
            um(width),
            um(height),
            um(*w),
            um(*h)
        )));
    }
    let leg = leg(tech, rules)?;
    let length = length.unwrap_or(leg.least);
    if length < leg.least {
        return Err(refused(format!(
            "its units' legs are {} um long, but on {} a leg reaches at least {} um from the \
             bottom plate, so that its foot stands where the decks take the plate to end, or \
             beyond",
            um(length),
            tech.name(),
            um(leg.least)
        )));
    }
    let down = declaration.legs.str() == Some("down");
    let mirrored = declaration.right.is_some();
    let all_places = unit_places_all(declaration);
    let pitch = width + rules.space_nm;
    let places = i64::try_from(all_places.len()).expect("places within 64 bits");
    let span = (places - 1) * pitch + width;
    if mirrored {
        if span.rem_euclid(2 * tech.grid()) != 0 {
            return Err(refused(format!(
                "its places' span across the row is {span} nm, which isn't a multiple of two of \
                 {}'s {} nm grid steps ({} nm), so its places' middle, the axis, falls between \
                 grid points and its halves can't reflect onto the grid",
                tech.name(),
                tech.grid(),
                2 * tech.grid()
            )));
        }
        if width.rem_euclid(2 * tech.grid()) != 0 {
            return Err(refused(format!(
                "its units' drawn width across the row is {width} nm, which isn't a multiple of \
                 two of {}'s {} nm grid steps ({} nm), so each unit's plate's middle falls \
                 between grid points and its leg can't stand centred on the grid for its halves \
                 to be mirror images",
                tech.name(),
                tech.grid(),
                2 * tech.grid()
            )));
        }
    }
    let mut shapes: Vec<Shape> = Vec::new();
    let mut terminals: Vec<Terminal> = Vec::new();
    let mut plates: Vec<devices::Unit> = Vec::new();
    let mut counted: BTreeMap<&str, usize> = BTreeMap::new();
    for (place, name) in all_places.iter().enumerate() {
        if name == EMPTY_PLACE {
            continue;
        }
        let device = &capacitors[name];
        let angle = unit_turn(declaration, name);
        let unit = passives::capacitor_unit(tech, name, device).map_err(|e| match e {
            devices::Error::Passives(words) => refused(words),
            e => e.into(),
        })?;
        let plate = turned(
            unit.terminals
                .iter()
                .find(|t| t.name == "b")
                .expect("a unit's bottom plate")
                .shape
                .rect,
            angle,
        )?;
        let top = turned(
            unit.shapes
                .iter()
                .find(|s| s.layer == rules.plate)
                .expect("a unit's top plate")
                .rect,
            angle,
        )?;
        let x = i64::try_from(place).expect("a place within 64 bits") * pitch;
        let (dx, dy) = (x - plate.x0, -top.y0);
        let moved = |rect: Rect| -> Result<Rect> { Ok(turned(rect, angle)?.moved(dx, dy)) };
        for s in &unit.shapes {
            shapes.push(Shape::new(&s.layer, moved(s.rect)?, &s.net));
        }
        for u in &unit.units {
            plates.push(u.at(moved(u.rect)?));
        }
        let plate = plate.moved(dx, dy);
        let middle = tech.snap_down(devices::floor(plate.x0 + plate.x1, 2)?)?;
        let (x0, x1) = (middle - leg.width / 2, middle + leg.width / 2);
        let (leg_rect, foot) = if down {
            (
                Rect::checked(x0, plate.y0 - length, x1, plate.y0)?,
                Rect::checked(x0, plate.y0 - length, x1, plate.y0 - length + leg.width)?,
            )
        } else {
            (
                Rect::checked(x0, plate.y1, x1, plate.y1 + length)?,
                Rect::checked(x0, plate.y1 + length - leg.width, x1, plate.y1 + length)?,
            )
        };
        shapes.push(Shape::new(&rules.bottom, leg_rect, &device.b));
        let k = counted.entry(name.as_str()).or_insert(0);
        let pad = unit
            .terminals
            .iter()
            .find(|t| t.name == "a")
            .expect("a unit's pad");
        terminals.push(Terminal {
            device: name.clone(),
            name: format!("a.{k}"),
            shape: Shape::new(&pad.shape.layer, moved(pad.shape.rect)?, &pad.shape.net),
            matched: false,
        });
        terminals.push(Terminal {
            device: name.clone(),
            name: format!("b.{k}"),
            shape: Shape::new(&rules.bottom, foot, &device.b),
            matched: false,
        });
        *k += 1;
    }
    // Centred on the axis by its places, the first's left edge and the
    // last's right, so that rows of as many places stand column over
    // column.
    let dx = -tech.snap_down(devices::floor(span, 2)?)?;
    let at = |s: &Shape| Shape::new(&s.layer, s.rect.moved(dx, 0), &s.net);
    let shapes: Vec<Shape> = shapes.iter().map(at).collect();
    if mirrored {
        check_mirrored(tech, &shapes, &refused)?;
    }
    Ok(Drawing {
        shapes,
        terminals: terminals
            .iter()
            .map(|t| Terminal {
                shape: at(&t.shape),
                ..t.clone()
            })
            .collect(),
        turnable: false,
        clearance: rules.space_nm,
        sized: Vec::new(),
        units: plates.iter().map(|u| u.at(u.rect.moved(dx, 0))).collect(),
    })
}

/// That a mirrored row of capacitor units' netted shapes (conductors and
/// cuts with a net, by layer and box; not markers) are their own mirror
/// image about x = 0, as a mirrored row of resistors' are
/// (`native::passive_rows::check_mirrored`) and two paired rows of capacitors'
/// are (`native::images::check_images`).
fn check_mirrored(tech: &Tech, shapes: &[Shape], refused: &dyn Fn(String) -> Error) -> Result<()> {
    let drawn: BTreeSet<(String, Rect)> = shapes
        .iter()
        .filter(|s| !s.net.is_empty())
        .map(|s| (s.layer.clone(), s.rect))
        .collect();
    let reflected: BTreeSet<(String, Rect)> = drawn
        .iter()
        .map(|(layer, r)| Ok((layer.clone(), Rect::checked(-r.x1, r.y0, -r.x0, r.y1)?)))
        .collect::<std::result::Result<_, geometry::Empty>>()?;
    if drawn == reflected {
        return Ok(());
    }
    let differing: BTreeSet<&str> = drawn
        .symmetric_difference(&reflected)
        .map(|(layer, _)| layer.as_str())
        .collect();
    Err(refused(format!(
        "on {}'s {} nm grid, its halves aren't mirror images about the axis on {}; an array of \
         cuts or a feature snapped to one side of its plate may break symmetry across the axis",
        tech.name(),
        tech.grid(),
        differing.into_iter().collect::<Vec<_>>().join(", ")
    )))
}

#[cfg(test)]
#[path = "units_tests.rs"]
mod tests;
