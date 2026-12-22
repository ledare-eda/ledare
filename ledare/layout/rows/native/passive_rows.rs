// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The passive rows drawn, each in its own coordinates, and their units
//! counted against the schematic's.

use std::collections::{BTreeMap, BTreeSet};

use devices::passives::{self, Drawing, Resistor};
use devices::{Rect, Shape};

use super::{Failure, Given, Native, Placing, moved, moved_sized, moved_units, refused};
use crate::declarations::{
    CapacitorUnits, Capacitors, Diodes, Resistors, RowImage, capacitor_units_repr, capacitors_repr,
    diodes_repr, located, one_diode, resistor_images, resistors_repr, unit_count, unit_turn,
};
use crate::{Error, units};

/// How a resistor row paired by `DeclaredFrame.images` is drawn as the mirror
/// image of its partner row so grid-snapped contact arrays, tap cuts and pads
/// reflect identically onto the PDK's grid.
pub(super) struct ResistorImage {
    across: bool,
    partner_turned: Vec<(String, i64)>,
}

/// For each resistor row `rows[image.b]` paired with another resistor row
/// `rows[image.a]` in `images` (opposite tap sides, matching device count,
/// sizes, multipliers, matched status and upright/quarter-turned status at
/// paired places), the partner's quarter turns keyed by `rows[image.b]`'s
/// device names and whether the image reflects across x (`half_turn`).
///
/// Leaves out invalid or mismatched pairs so `resistor_row` and `check_images`
/// report their own refusals unchanged.
pub(super) fn resistor_image_partners(
    given: &Given<'_>,
    rows: &[Native],
    images: &[RowImage],
) -> BTreeMap<String, ResistorImage> {
    let mut uses: BTreeMap<usize, usize> = BTreeMap::new();
    for image in images {
        *uses.entry(image.a).or_default() += 1;
        if image.b != image.a {
            *uses.entry(image.b).or_default() += 1;
        }
    }
    let valid_row = |row: &Resistors| -> bool {
        let names = row.names();
        if names.is_empty() {
            return false;
        }
        let Some(first) = given.resistors.get(&names[0]) else {
            return false;
        };
        if !names.iter().all(|n| {
            given.resistors.get(n).is_some_and(|r| {
                r.cell == first.cell
                    && r.width == first.width
                    && r.length == first.length
                    && r.body == first.body
            })
        }) {
            return false;
        }
        row.turned.iter().all(|(name, angle)| {
            (*angle == 90 || *angle == 270) && !row.flipped_names.contains(name)
        })
    };
    let mut partners: BTreeMap<String, ResistorImage> = BTreeMap::new();
    for image in images {
        if image.a == image.b
            || uses.get(&image.a).copied().unwrap_or(0) != 1
            || uses.get(&image.b).copied().unwrap_or(0) != 1
        {
            continue;
        }
        let (Some(a), Some(b)) = (rows.get(image.a), rows.get(image.b)) else {
            continue;
        };
        let (Native::Resistors(ra), Native::Resistors(rb)) = (a, b) else {
            continue;
        };
        let opposite_taps = matches!(
            (ra.tap.str(), rb.tap.str()),
            (Some("down"), Some("up")) | (Some("up"), Some("down"))
        );
        if !opposite_taps || !valid_row(ra) || !valid_row(rb) {
            continue;
        }
        let (na, nb) = (ra.names(), rb.names());
        if na.len() != nb.len() {
            continue;
        }
        let mut partner_turned: Vec<(String, i64)> = Vec::new();
        let mut matched_all = true;
        for (i, a_name) in na.iter().enumerate() {
            let j = if image.across { nb.len() - 1 - i } else { i };
            let b_name = &nb[j];
            let (dev_a, dev_b) = (&given.resistors[a_name], &given.resistors[b_name]);
            if (
                dev_a.cell.as_str(),
                dev_a.width,
                dev_a.length,
                dev_a.multiplier,
            ) != (
                dev_b.cell.as_str(),
                dev_b.width,
                dev_b.length,
                dev_b.multiplier,
            ) || given.matched.contains(a_name) != given.matched.contains(b_name)
            {
                matched_all = false;
                break;
            }
            let a_angle = ra.turned.iter().find(|(n, _)| n == a_name).map(|(_, a)| *a);
            let b_angle = rb.turned.iter().find(|(n, _)| n == b_name).map(|(_, a)| *a);
            match (a_angle, b_angle) {
                (Some(angle), Some(_)) => partner_turned.push((b_name.clone(), angle)),
                (None, None) => {}
                _ => {
                    matched_all = false;
                    break;
                }
            }
        }
        if matched_all {
            partners.insert(
                b.name(),
                ResistorImage {
                    across: image.across,
                    partner_turned,
                },
            );
        }
    }
    partners
}

/// A row of resistors as matched resistors are drawn, centred on the axis,
/// each terminal's "m1" at least a via's pad either way, a mirrored row's
/// halves checked to be mirror images (native.py's `_resistor_row`).
pub(super) fn resistor_row(
    given: &Given<'_>,
    declaration: &Resistors,
    image: Option<&ResistorImage>,
) -> Placing<Drawing> {
    let tech = given.tech;
    let names = declaration.names();
    // Each refusal after the row's source and its code.
    let code = located(&declaration.source, &resistors_repr(declaration));
    let unknown: Vec<&String> = names
        .iter()
        .filter(|n| !given.resistors.contains_key(*n))
        .collect();
    if !unknown.is_empty() {
        let joined: Vec<&str> = unknown.iter().map(|n| n.as_str()).collect();
        return refused(format!(
            "{code}: {} {} of the schematic",
            joined.join(", "),
            if unknown.len() == 1 {
                "is no resistor"
            } else {
                "are no resistors"
            }
        ));
    }
    let mut images = resistor_images(declaration);
    images.sort();
    for (a, b) in &images {
        let (ra, rb) = (&given.resistors[a], &given.resistors[b]);
        if a < b && ra.multiplier != rb.multiplier {
            return refused(format!(
                "{code}: {a} and {b} are mirror images, but {a} has {} strips and {b} {}",
                ra.multiplier, rb.multiplier
            ));
        }
    }
    let devices: Vec<(String, Resistor)> = names
        .iter()
        .map(|n| (n.clone(), given.resistors[n].clone()))
        .collect();
    let matched: Vec<String> = given.matched.iter().cloned().collect();
    let tap = declaration.tap.str().unwrap_or("down");
    let drawing = match image {
        Some(partner) => passives::resistors_as_image(
            tech,
            given.least,
            &devices,
            &declaration.flipped_names,
            &declaration.turned,
            &matched,
            tap,
            &partner.partner_turned,
            partner.across,
        ),
        None => passives::resistors(
            tech,
            given.least,
            &devices,
            &declaration.flipped_names,
            &declaration.turned,
            &matched,
            tap,
        ),
    }
    .map_err(|e| match e {
        devices::Error::Passives(words) => Error::Rows(format!("{code}: {words}")),
        e => e.into(),
    })?;
    let first = &given.resistors[&names[0]];
    let body = tech
        .pdk()
        .layout
        .resistors
        .iter()
        .find(|r| r.cell == first.cell)
        .map(|r| r.body.clone())
        .ok_or_else(|| Failure::Raised("StopIteration", String::new()))?;
    let drawing = passives::with_matched_heads(tech, drawing, true)?;
    let strips = devices::bounding(
        drawing
            .shapes
            .iter()
            .filter(|s| s.layer == body)
            .map(|s| s.rect),
    )?;
    let twice = strips.x0 + strips.x1;
    if declaration.right.is_some() && twice.rem_euclid(2 * tech.grid()) != 0 {
        return refused(format!(
            "{code}: its strips' middle, the axis, is off {}'s {} nm grid, so its halves \
             can't be mirror images",
            tech.name(),
            tech.grid()
        ));
    }
    let dx = if image.is_some_and(|partner| partner.across) {
        // Mirror the partner's `-snap_down(floor(twice_a, 2))` across x = 0,
        // where `twice == -twice_a`, so odd-grid horizontal spans reflect
        // onto `x -> -x` without a 1-grid shift.
        tech.snap_down(devices::floor(-twice, 2)?)?
    } else {
        -tech.snap_down(devices::floor(twice, 2)?)?
    };
    let shapes: Vec<Shape> = drawing.shapes.iter().map(|s| moved(s, dx, 0)).collect();
    let terminals: Vec<passives::Terminal> = drawing
        .terminals
        .iter()
        .map(|t| passives::Terminal {
            shape: moved(&t.shape, dx, 0),
            ..t.clone()
        })
        .collect();
    if declaration.right.is_some() {
        check_mirrored(given, declaration, &code, &body, &shapes, &terminals)?;
    }
    Ok(Drawing {
        shapes,
        terminals,
        turnable: drawing.turnable,
        clearance: drawing.clearance,
        sized: moved_sized(&drawing.sized, dx, 0),
        units: moved_units(&drawing.units, dx, 0),
    })
}

/// That a mirrored resistor row's strips, heads, their contacts and their
/// terminals are mirror images about x = 0 (native.py's `_check_mirrored`).
fn check_mirrored(
    given: &Given<'_>,
    declaration: &Resistors,
    code: &str,
    body: &str,
    shapes: &[Shape],
    terminals: &[passives::Terminal],
) -> Placing<()> {
    let tech = given.tech;
    let rail = terminals
        .iter()
        .find(|t| t.name == "body")
        .map(|t| t.shape.rect)
        .ok_or_else(|| Failure::Raised("StopIteration", String::new()))?;
    let nets: BTreeSet<String> = declaration
        .names()
        .iter()
        .flat_map(|n| {
            let r = &given.resistors[n];
            [r.a.clone(), r.b.clone()]
        })
        .collect();
    let tap_up = declaration.tap.str() == Some("up");
    let resistor: Vec<&Shape> = shapes
        .iter()
        .filter(|s| {
            (s.layer == body || nets.contains(&s.net))
                && if tap_up {
                    s.rect.y1 < rail.y0
                } else {
                    s.rect.y0 > rail.y1
                }
        })
        .collect();
    let drawn: BTreeSet<(String, Rect)> =
        resistor.iter().map(|s| (s.layer.clone(), s.rect)).collect();
    let images: BTreeSet<(String, Rect)> = resistor
        .iter()
        .map(|s| {
            Ok((
                s.layer.clone(),
                Rect::checked(-s.rect.x1, s.rect.y0, -s.rect.x0, s.rect.y1)?,
            ))
        })
        .collect::<std::result::Result<_, geometry::Empty>>()?;
    if drawn != images {
        return refused(format!(
            "{code}: on {}, its halves aren't mirror images about the axis on the {} nm grid",
            tech.name(),
            tech.grid()
        ));
    }
    Ok(())
}

/// A row's capacitor as `passives.capacitor` draws one, turned where the row
/// turns it, counterclockwise about its origin, the side of its bottom
/// plate's cuts with it, its top plates' bottom then at y = 0 as they are
/// unturned, centred on the axis by its top plates, and its bottom plate's
/// layer (native.py's `_capacitor_row`).
pub(super) fn capacitor_row(
    given: &Given<'_>,
    declaration: &Capacitors,
) -> Placing<(Drawing, String)> {
    let tech = given.tech;
    let code = located(&declaration.source, &capacitors_repr(declaration));
    let [device] = declaration.names.as_slice() else {
        return Err(Failure::Error(Error::value(
            if declaration.names.is_empty() {
                "not enough values to unpack (expected 1, got 0)"
            } else {
                "too many values to unpack (expected 1)"
            },
        )));
    };
    let Some(found) = given.capacitors.get(device) else {
        return refused(format!("{code}: {device} is no capacitor of the schematic"));
    };
    let contacts = declaration.contacts.str().unwrap_or_default().to_string();
    let drawing = passives::capacitor(tech, device, found, &contacts).map_err(|e| match e {
        devices::Error::Passives(words) => Error::Rows(format!("{code}: {words}")),
        e => e.into(),
    })?;
    let rules = tech
        .pdk()
        .layout
        .capacitors
        .iter()
        .find(|c| c.cell == found.cell)
        .ok_or_else(|| Failure::Raised("StopIteration", String::new()))?;
    let angle = declaration.turned.first().map_or(0, |(_, a)| *a);
    let turn = |s: &Shape| -> Placing<Shape> {
        let r = s.rect;
        let rect = match angle {
            90 => Rect::checked(-r.y1, r.x0, -r.y0, r.x1)?,
            180 => Rect::checked(-r.x1, -r.y1, -r.x0, -r.y0)?,
            270 => Rect::checked(r.y0, -r.x1, r.y1, -r.x0)?,
            _ => r,
        };
        Ok(Shape { rect, ..s.clone() })
    };
    let shapes: Vec<Shape> = drawing.shapes.iter().map(turn).collect::<Placing<_>>()?;
    let plates = devices::bounding(
        shapes
            .iter()
            .filter(|s| s.layer == rules.plate)
            .map(|s| s.rect),
    )?;
    let dx = -tech.snap_down(devices::floor(plates.x0 + plates.x1, 2)?)?;
    let dy = -plates.y0;
    let drawn = Drawing {
        shapes: shapes.iter().map(|s| moved(s, dx, dy)).collect(),
        terminals: drawing
            .terminals
            .iter()
            .map(|t| {
                Ok(passives::Terminal {
                    shape: moved(&turn(&t.shape)?, dx, dy),
                    matched: false,
                    ..t.clone()
                })
            })
            .collect::<Placing<_>>()?,
        turnable: drawing.turnable,
        clearance: drawing.clearance,
        sized: drawing
            .sized
            .iter()
            .map(|r| {
                Ok(devices::Sized {
                    cut: moved(&turn(&r.cut)?, dx, dy),
                    ..r.clone()
                })
            })
            .collect::<Placing<_>>()?,
        units: (drawing.units.iter())
            .map(|u| {
                let plate = Shape::new("", u.rect, "");
                Ok(u.at(moved(&turn(&plate)?, dx, dy).rect))
            })
            .collect::<Placing<_>>()?,
    };
    Ok((drawn, rules.bottom.clone()))
}

/// A row's diode as `passives::diode` draws one, its
/// diffusion's middle on the axis, the terminal that its tap ties, its
/// body (`passives::diode_body`), the row's rail, and its other terminal's
/// "m1" at least a via's pad either way, as a row of resistors' terminals
/// are ([`resistor_row`]); its refusals after the row's source and code.
pub(super) fn diode_row(given: &Given<'_>, declaration: &Diodes) -> Placing<Drawing> {
    let tech = given.tech;
    let code = located(&declaration.source, &diodes_repr(declaration));
    let [device] = declaration.names.as_slice() else {
        return refused(format!(
            "{code}: {}",
            one_diode(&declaration.names)
                .err()
                .map_or_else(String::new, |w| w.0)
        ));
    };
    let Some(found) = given.diodes.get(device) else {
        return refused(format!("{code}: {device} is no diode of the schematic"));
    };
    let own = |e: devices::Error| -> Failure {
        match e {
            devices::Error::Passives(words) => {
                Failure::Error(Error::Rows(format!("{code}: {words}")))
            }
            e => e.into(),
        }
    };
    let drawing = passives::diode(tech, given.least, device, found).map_err(own)?;
    let body = passives::diode_body(tech, &found.cell)
        .ok_or_else(|| Failure::Raised("StopIteration", String::new()))?;
    let drawing = Drawing {
        terminals: drawing
            .terminals
            .into_iter()
            .map(|t| passives::Terminal {
                name: if t.name == body {
                    "body".to_string()
                } else {
                    t.name
                },
                ..t
            })
            .collect(),
        ..drawing
    };
    let drawing = passives::with_matched_heads(tech, drawing, true)?;
    let diffusion = devices::bounding(
        drawing
            .shapes
            .iter()
            .filter(|s| s.layer == "diff")
            .map(|s| s.rect),
    )?;
    let dx = -tech.snap_down(devices::floor(diffusion.x0 + diffusion.x1, 2)?)?;
    Ok(Drawing {
        shapes: drawing.shapes.iter().map(|s| moved(s, dx, 0)).collect(),
        terminals: drawing
            .terminals
            .iter()
            .map(|t| passives::Terminal {
                shape: moved(&t.shape, dx, 0),
                ..t.clone()
            })
            .collect(),
        turnable: drawing.turnable,
        clearance: drawing.clearance,
        sized: moved_sized(&drawing.sized, dx, 0),
        units: moved_units(&drawing.units, dx, 0),
    })
}

/// A row of capacitor units drawn (`units::drawn`), each leg at the least
/// length that the PDK allows, and its bottom plates' layer; its refusals
/// after the row's source and code.
pub(super) fn units_row(
    given: &Given<'_>,
    declaration: &CapacitorUnits,
) -> Placing<(Drawing, String)> {
    let code = located(&declaration.source, &capacitor_units_repr(declaration));
    let drawing = units::drawn(given.tech, declaration, given.capacitors, None, &code)?;
    let first = &given.capacitors[&declaration.names()[0]];
    Ok((drawing, units::rules(given.tech, first)?.bottom.clone()))
}

/// Refuse rows of capacitor units, `rows`, whose units of a capacitor are
/// not as many as its multiplier, together, or, of one that the layout and
/// its subcells draw in part, as its own count (`Given::units`); or that
/// turn a capacitor that isn't square a quarter in one row and not in
/// another, as LVS compares one width and one length for all of a
/// capacitor's units, which a unit turned a quarter has swapped; `what`
/// naming the frame's call.
pub(super) fn units_counted(
    given: &Given<'_>,
    rows: &[&CapacitorUnits],
    what: &str,
) -> Placing<()> {
    let mut drawn: BTreeMap<String, (usize, Vec<String>)> = BTreeMap::new();
    for row in rows {
        for n in row.names() {
            let entry = drawn.entry(n.clone()).or_default();
            entry.0 += unit_count(row, &n);
            entry.1.push(row.name.str().unwrap_or_default().to_string());
        }
    }
    for (n, (count, named)) in &drawn {
        let multiplier = given.capacitors[n].multiplier;
        let own = given.units.get(n).copied();
        if i64::try_from(*count).expect("units within 64 bits") != own.unwrap_or(multiplier) {
            let units = if *count == 1 { "unit" } else { "units" };
            let rows = named.join(", ");
            return refused(match own {
                None => format!(
                    "{what} draws {count} {units} of {n} in rows {rows}, but the schematic's {n} \
                     has {multiplier}"
                ),
                Some(own) => format!(
                    "{what} draws {count} {units} of {n} in rows {rows}, but its own rows draw \
                     {own} of the schematic's {multiplier}, as the plan counts them, its \
                     subcells the rest"
                ),
            });
        }
    }
    for n in drawn.keys() {
        let device = &given.capacitors[n];
        if device.width == device.length {
            continue;
        }
        let (quarter, upright): (Vec<&&CapacitorUnits>, Vec<&&CapacitorUnits>) = rows
            .iter()
            .filter(|r| unit_count(r, n) > 0)
            .partition(|r| unit_turn(r, n) % 180 == 90);
        if let (Some(q), Some(u)) = (quarter.first(), upright.first()) {
            return refused(format!(
                "{what}: {n} isn't square, but row {} turns its units a quarter and row {} \
                 doesn't; turn them alike, as LVS compares one width and one length for all of \
                 its units",
                q.name.repr(),
                u.name.repr()
            ));
        }
    }
    Ok(())
}

/// Refuse a layout whose rows, `rows`, every frame's, draw none of a
/// capacitor that the layout and its subcells draw in part and its own rows
/// are to draw some of (`Given::units`), `what` naming its call: a frame's
/// rows draw a capacitor's units or none, as a capacitor's units stand in
/// one frame, so the count of each frame's rows is held where they draw
/// some ([`units_counted`]) and the units that none draws here, of the
/// whole layout.
pub(super) fn units_missing(given: &Given<'_>, rows: &[&Native], what: &str) -> Placing<()> {
    let drawn: BTreeSet<String> = (rows.iter())
        .filter_map(|r| match r {
            Native::CapacitorUnits(u) => Some(u.names()),
            _ => None,
        })
        .flatten()
        .collect();
    for (n, own) in given.units {
        if *own != 0 && !drawn.contains(n) {
            let multiplier = given.capacitors.get(n).map_or(0, |c| c.multiplier);
            return refused(format!(
                "{what} draws no unit of {n}, but its own rows draw {own} of the schematic's \
                 {multiplier}, as the plan counts them, its subcells the rest"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "passive_rows_tests.rs"]
mod tests;
