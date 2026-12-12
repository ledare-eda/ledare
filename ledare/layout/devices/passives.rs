// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Resistors, MIM capacitors and diodes of a PDK, drawn from its
//! descriptor's rules (`ResistorLayout`, `CapacitorLayout` and
//! `DiodeLayout` in ledare/pdk/pdk.proto), of passives.py, which calls
//! them and whose docstring says how each is drawn. Each returns a
//! `Drawing`, in its own coordinates.

use pdk_rust_proto::ledare::{
    CapacitorLayout, DiodeLayout, Marker, ResistorLayout, diode_class::Junction, marker::Part,
};
use tech::{LeastRows, Tech};

use crate::mos::{self, TapOptions};
use crate::primitives::{self, cut, cut_between, first_via};
use crate::{Error, Rect, Result, Shape, Sized, alone, as_own, bounding, ceil, floor, get, put};

/// What the drawing reads of a resistor of the schematic, a
/// `PdkResistor`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Resistor {
    pub a: String,
    pub b: String,
    pub body: String,
    pub cell: String,
    pub width: i64,
    pub length: i64,
    pub multiplier: i64,
}

impl Resistor {
    fn net(&self, terminal: &str) -> &str {
        if terminal == "a" { &self.a } else { &self.b }
    }
}

/// What the drawing reads of a capacitor of the schematic, a
/// `PdkCapacitor`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Capacitor {
    pub a: String,
    pub b: String,
    pub cell: String,
    pub width: i64,
    pub length: i64,
    pub multiplier: i64,
}

/// What the drawing reads of a diode of the schematic, a `PdkDiode`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Diode {
    pub a: String,
    pub c: String,
    pub cell: String,
    pub width: i64,
    pub length: i64,
}

impl Diode {
    fn net(&self, terminal: &str) -> &str {
        if terminal == "a" { &self.a } else { &self.c }
    }
}

/// Where terminal `name` of schematic device `device` can be reached: a
/// shape of its net on a metal (passives.py's `Terminal`).
///
/// Mirrored: `ledare.layout.devices.passives.Terminal`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Terminal {
    pub device: String,
    pub name: String,
    pub shape: Shape,
    pub matched: bool,
}

impl Terminal {
    fn new(device: &str, name: &str, shape: Shape, matched: bool) -> Terminal {
        Terminal {
            device: device.to_string(),
            name: name.to_string(),
            shape,
            matched,
        }
    }
}

/// A unit of a device that a drawing draws, a resistor's strip or a MIM
/// capacitor's top plate: its device, by its name, and where it stands, the
/// strip's body between its heads or the plate, which the drawing's moves
/// move as they move its shapes. The cell records it (cell.proto's
/// `PassiveUnit`), so that a post-layout reader gives an extracted card its
/// device by the unit that holds the card's point.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    pub device: String,
    pub rect: Rect,
}

impl Unit {
    fn new(device: &str, rect: Rect) -> Unit {
        Unit {
            device: device.to_string(),
            rect,
        }
    }

    /// The unit at `rect`, as its drawing moves it.
    pub fn at(&self, rect: Rect) -> Unit {
        Unit {
            device: self.device.clone(),
            rect,
        }
    }
}

/// Devices' shapes and terminals, in their own coordinates (passives.py's
/// `Drawing`), the cuts among the shapes that stand alone on their layer of
/// a stack whose count its device's size sets: a resistor's heads' and a
/// row's tap's (`Sized`), the tap's of no name, which the row's caller
/// gives it (`crate::named`); and each resistor's strip and capacitor's top
/// plate with its device (`Unit`), which Python's `Drawing` doesn't hold.
///
/// Mirrored: `ledare.layout.devices.passives.Drawing`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawing {
    pub shapes: Vec<Shape>,
    pub terminals: Vec<Terminal>,
    pub turnable: bool,
    pub clearance: i64,
    pub sized: Vec<Sized>,
    pub units: Vec<Unit>,
}

impl Drawing {
    /// The bounding box of its shapes, Python's error for none: passives.py's
    /// `Drawing.bbox`.
    pub fn bbox(&self) -> Result<Rect> {
        crate::bounding(self.shapes.iter().map(|s| s.rect))
    }
}

fn passives_error(message: String) -> Error {
    Error::Passives(message)
}

fn validate_resistors<'a>(
    tech: &'a Tech,
    devices: &[(String, Resistor)],
    flipped: &[String],
    turned: &[(String, i64)],
    tap: &str,
) -> Result<&'a ResistorLayout> {
    if tap != "down" && tap != "up" {
        return Err(Error::Passives(format!("tap can be down or up, not {tap}")));
    }
    let Some((first_name, first)) = devices.first() else {
        return Err(Error::Passives("no resistors to draw".to_string()));
    };
    for (name, device) in devices {
        let size = (&device.cell, device.width, device.length);
        if size != (&first.cell, first.width, first.length) {
            return Err(Error::Passives(format!(
                "{name} and {first_name} differ in size; resistors in a row must be of one size"
            )));
        }
        if device.body != first.body {
            return Err(Error::Passives(format!(
                "{name} and {first_name} have different body nets, but a row has one tap"
            )));
        }
    }
    let Some(rules) = tech
        .pdk()
        .layout
        .resistors
        .iter()
        .find(|r| r.cell == first.cell)
    else {
        return Err(Error::Passives(format!(
            "{}'s layout rules don't draw {}",
            tech.name(),
            first.cell
        )));
    };
    for (name, angle) in turned {
        if *angle != 90 && *angle != 270 {
            return Err(Error::Passives(format!(
                "turns {name} {angle} degrees; a unit lies across turned 90 or 270, and stands \
                 upside down by `flipped`"
            )));
        }
        if flipped.contains(name) {
            return Err(Error::Passives(format!(
                "turns {name} a quarter and flips it; name it in one"
            )));
        }
    }
    Ok(rules)
}

/// `devices`, by name, as a row of strips side by side from x = 0, as
/// passives.py's `resistors` says, with its tap on the `tap` side ("down"
/// or "up") of the resistors.
#[allow(clippy::too_many_arguments)]
pub fn resistors(
    tech: &Tech,
    least: LeastRows,
    devices: &[(String, Resistor)],
    flipped: &[String],
    turned: &[(String, i64)],
    matched: &[String],
    tap: &str,
) -> Result<Drawing> {
    let rules = validate_resistors(tech, devices, flipped, turned, tap)?;
    if tap == "down" {
        return draw_resistors(tech, least, rules, devices, flipped, turned, matched)
            .map_err(|error| as_own(error, passives_error));
    }
    // Draw the canonical tap-below row with `flipped` inverted on upright
    // units, then reflect every shape, terminal and sized cut across y = 0:
    // the tap moves above the resistors while `a` stays at the top of an
    // unturned unit and `b` at the top of a flipped one, quarter-turned
    // units keep `a` on the left (90) or right (270), and every grid snap
    // mirrors identically.
    let draw_flipped: Vec<String> = devices
        .iter()
        .filter_map(|(name, _)| {
            let quarter = turned.iter().any(|(n, _)| n == name);
            (!quarter && !flipped.contains(name)).then(|| name.clone())
        })
        .collect();
    let drawing = draw_resistors(tech, least, rules, devices, &draw_flipped, turned, matched)
        .map_err(|error| as_own(error, passives_error))?;
    let reflect_rect = |r: Rect| Rect::new(r.x0, -r.y1, r.x1, -r.y0);
    let reflect_shape = |shape: &Shape| Shape {
        rect: reflect_rect(shape.rect),
        ..shape.clone()
    };
    Ok(Drawing {
        shapes: drawing.shapes.iter().map(reflect_shape).collect(),
        terminals: drawing
            .terminals
            .iter()
            .map(|t| Terminal::new(&t.device, &t.name, reflect_shape(&t.shape), t.matched))
            .collect(),
        sized: drawing
            .sized
            .iter()
            .map(|s| s.at(reflect_rect(s.cut.rect)))
            .collect(),
        units: (drawing.units.iter())
            .map(|u| u.at(reflect_rect(u.rect)))
            .collect(),
        ..drawing
    })
}

/// `devices`, by name, drawn as the mirror image of a partner row whose
/// quarter-turned units stand at `partner_turned` (keyed by this row's device
/// names), reflected top to bottom when `tap == "up"` and across x
/// (`half_turn`) when `across` is true.
///
/// Reuses the partner's canonical strip order and quarter-turn bias before
/// reflecting so grid-snapped contact arrays, tap cuts and pads mirror
/// identically onto the PDK's grid (for example a 1,005 nm `gf180mcuD`
/// resistor turned 90 degrees paired with one turned 270 degrees under a
/// `half_turn`), while keeping every terminal name (`"a"`, `"b"`, `"body"`)
/// and net where `flipped` and `turned` declare it and keeping every `Sized`
/// cut's device and terminal ownership.
#[allow(clippy::too_many_arguments)]
pub fn resistors_as_image(
    tech: &Tech,
    least: LeastRows,
    devices: &[(String, Resistor)],
    flipped: &[String],
    turned: &[(String, i64)],
    matched: &[String],
    tap: &str,
    partner_turned: &[(String, i64)],
    across: bool,
) -> Result<Drawing> {
    let rules = validate_resistors(tech, devices, flipped, turned, tap)?;
    for (name, angle) in partner_turned {
        if *angle != 90 && *angle != 270 {
            return Err(Error::Passives(format!(
                "partner turns {name} {angle} degrees; expected 90 or 270"
            )));
        }
        if !devices.iter().any(|(d, _)| d == name) {
            return Err(Error::Passives(format!(
                "partner_turned names {name}, which isn't in the row"
            )));
        }
    }
    let flip_x = across;
    let flip_y = tap == "up";
    let draw_devices: Vec<(String, Resistor)> = if flip_x {
        devices.iter().rev().cloned().collect()
    } else {
        devices.to_vec()
    };
    let mut draw_flipped: Vec<String> = Vec::new();
    for (name, _) in &draw_devices {
        let own_angle = turned.iter().find(|(n, _)| n == name).map(|(_, a)| *a);
        let ref_angle = partner_turned
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, a)| *a);
        match (own_angle, ref_angle) {
            (Some(own), Some(partner)) => {
                // `draw_resistors` places `a` on the left at 90 and right at
                // 270 (swapped when in `draw_flipped`); `flip_x` then swaps
                // left and right.
                if (own != partner) ^ flip_x {
                    draw_flipped.push(name.clone());
                }
            }
            (None, None) => {
                if flipped.contains(name) ^ flip_y {
                    draw_flipped.push(name.clone());
                }
            }
            _ => {
                return Err(Error::Passives(format!(
                    "{name}'s quarter turn disagrees with its image partner's"
                )));
            }
        }
    }
    let drawing = draw_resistors(
        tech,
        least,
        rules,
        &draw_devices,
        &draw_flipped,
        partner_turned,
        matched,
    )
    .map_err(|error| as_own(error, passives_error))?;
    let transform_rect = |r: Rect| {
        let (x0, x1) = if flip_x { (-r.x1, -r.x0) } else { (r.x0, r.x1) };
        let (y0, y1) = if flip_y { (-r.y1, -r.y0) } else { (r.y0, r.y1) };
        Rect::new(x0, y0, x1, y1)
    };
    let transform_shape = |shape: &Shape| Shape {
        rect: transform_rect(shape.rect),
        ..shape.clone()
    };
    let count = devices.len();
    debug_assert_eq!(drawing.terminals.len(), 3 * count);
    let (heads, bodies) = drawing.terminals.split_at(2 * count);
    let mut terminals = Vec::with_capacity(drawing.terminals.len());
    for idx in 0..count {
        let chunk_idx = if flip_x { count - 1 - idx } else { idx };
        let first = &heads[2 * chunk_idx];
        let second = &heads[2 * chunk_idx + 1];
        // Quarter-turned units always emit `"a"` before `"b"` in `resistors`,
        // even when `draw_flipped` was set internally to align cut bias.
        let swap = turned.iter().any(|(n, _)| n == &first.device) && first.name == "b";
        let pair = if swap {
            [second, first]
        } else {
            [first, second]
        };
        for t in pair {
            terminals.push(Terminal::new(
                &t.device,
                &t.name,
                transform_shape(&t.shape),
                t.matched,
            ));
        }
    }
    for idx in 0..count {
        let t = &bodies[if flip_x { count - 1 - idx } else { idx }];
        terminals.push(Terminal::new(
            &t.device,
            &t.name,
            transform_shape(&t.shape),
            t.matched,
        ));
    }
    if !flip_x && !flip_y {
        return Ok(Drawing {
            terminals,
            ..drawing
        });
    }
    Ok(Drawing {
        shapes: drawing.shapes.iter().map(transform_shape).collect(),
        terminals,
        sized: drawing
            .sized
            .iter()
            .map(|s| s.at(transform_rect(s.cut.rect)))
            .collect(),
        units: (drawing.units.iter())
            .map(|u| u.at(transform_rect(u.rect)))
            .collect(),
        ..drawing
    })
}

fn draw_resistors(
    tech: &Tech,
    least: LeastRows,
    rules: &ResistorLayout,
    devices: &[(String, Resistor)],
    flipped: &[String],
    turned: &[(String, i64)],
    matched: &[String],
) -> Result<Drawing> {
    let first = &devices[0].1;
    let held =
        devices.iter().any(|(name, _)| matched.contains(name)) && tech.holds_matched_cuts()?;
    let (width, length) = (first.width, first.length);
    let head = rules.contact_end_nm + tech.enclosure(&rules.head, "contact")?.ends;
    let mut shapes: Vec<Shape> = Vec::new();
    let mut terminals: Vec<Terminal> = Vec::new();
    let mut sized: Vec<Sized> = Vec::new();
    let mut units: Vec<Unit> = Vec::new();
    let mut markers: Vec<(String, Vec<Rect>)> = Vec::new();
    // The markers placed so far, each by its layer, and whether its unit is
    // turned a quarter.
    let mut placed_markers: Vec<(String, Rect, bool)> = Vec::new();
    // The heads' pads placed so far, each by its net, as `matched_heads`
    // grows it to hold a via, and whether its unit is turned a quarter; and
    // the space that m1 is drawn at between two nets, its relaxed space where
    // the PDK has one and the layout doesn't keep m1 at the least (G13).
    let mut placed_pads: Vec<(String, Rect, bool)> = Vec::new();
    let pad_space = tech.drawn_space("m1", None, least)?;
    // Each unit, a device's strips, side by side from x = 0: drawn upright
    // in its own frame from x = 0, its markers merged there as a row's are
    // ([`merged_markers`]), then turned where `turned` turns it a quarter,
    // about the origin, and moved so that its box of strips and heads
    // starts at `x`, or further right where a turned unit's markers would
    // stand nearer its neighbour's than their layer's space, or its pads,
    // grown, nearer a neighbour's of another net than m1's drawn space, its bottom
    // where an upright unit's heads end.
    let mut x = 0;
    for (name, device) in devices {
        let (top, bottom) = if flipped.contains(name) {
            ("b", "a")
        } else {
            ("a", "b")
        };
        let held_here = held && matched.contains(name);
        let mut unit: Vec<Shape> = Vec::new();
        let mut unit_sized: Vec<Sized> = Vec::new();
        // Its strips' bodies, each a unit of the device.
        let mut bodies: Vec<Rect> = Vec::new();
        let mut unit_markers: Vec<(String, Rect)> = Vec::new();
        let mut pads: Vec<(String, Vec<Rect>)> = Vec::new();
        let mut at = 0;
        for _ in 0..device.multiplier {
            let body = Rect::checked(at, 0, at + width, length)?;
            unit.push(Shape::new(&rules.body, body, ""));
            bodies.push(body);
            let ends = [
                (
                    top,
                    Rect::checked(at, length, at + width, length + head)?,
                    length,
                    1,
                ),
                (bottom, Rect::checked(at, -head, at + width, 0)?, 0, -1),
            ];
            for (terminal, rect, start, sign) in ends {
                let net = device.net(terminal);
                unit.push(Shape::new(&rules.head, rect, net));
                let (a, b) = (
                    start + sign * rules.contact_start_nm,
                    start + sign * rules.contact_end_nm,
                );
                let (y0, y1) = (a.min(b), a.max(b));
                let contacts =
                    head_contacts(tech, rules, &Rect::checked(at, y0, at + width, y1)?, net)?;
                let (stack, pad) = up_to_m1(tech, &contacts, net, held_here)?;
                let held: Vec<Shape> = contacts.iter().chain(&stack).cloned().collect();
                unit_sized.extend(alone(tech, name, terminal, &held));
                unit.extend(contacts);
                unit.extend(stack);
                match pads.iter_mut().find(|(t, _)| t == terminal) {
                    Some((_, rects)) => rects.push(pad),
                    None => pads.push((terminal.to_string(), vec![pad])),
                }
            }
            for marker in &rules.markers {
                let strip = Rect::checked(at, -head, at + width, length + head)?;
                for rect in marker_rects(marker, &strip, length)? {
                    unit_markers.push((
                        marker.layer.clone(),
                        at_least_marker(tech, &marker.layer, &rect)?,
                    ));
                }
            }
            at += width + rules.space_nm;
        }
        // Turned a quarter, counterclockwise about the origin, then moved to
        // its place: its box of strips and heads from `x`, its bottom at
        // -head, where an upright unit's is.
        let angle = turned
            .iter()
            .find(|(n, _)| n == name)
            .map_or(0, |(_, a)| *a);
        let turn = |r: &Rect| -> Result<Rect> {
            Ok(match angle {
                90 => Rect::checked(-r.y1, r.x0, -r.y0, r.x1)?,
                270 => Rect::checked(r.y0, -r.x1, r.y1, -r.x0)?,
                _ => *r,
            })
        };
        let own = bounding(
            unit.iter()
                .filter(|s| s.layer == rules.body || s.layer == rules.head)
                .map(|s| turn(&s.rect))
                .collect::<Result<Vec<_>>>()?,
        )?;
        // The unit's markers, merged in its own frame, where its strips
        // stand side by side, before it turns: turned, they stand one above
        // the other, which the row's merge, of rectangles of one height,
        // doesn't join.
        let mut own_markers: Vec<(String, Rect)> = Vec::new();
        for marker in &rules.markers {
            let rects: Vec<Rect> = unit_markers
                .iter()
                .filter(|(l, _)| *l == marker.layer)
                .map(|(_, r)| *r)
                .collect();
            if own_markers.iter().any(|(l, _)| *l == marker.layer) {
                continue;
            }
            for rect in merged_markers(tech, &marker.layer, &rects)? {
                own_markers.push((marker.layer.clone(), turn(&rect)?));
            }
        }
        let across = angle != 0;
        let dy = -head - own.y0;
        let mut dx = x - own.x0;
        // Where this unit or a neighbour is turned, its markers keep their
        // layer's space from the neighbour's of another height, which the
        // row's merge joins only where they are of one height.
        let mut shift = 0;
        for (layer, rect) in &own_markers {
            let space = tech.layer(layer)?.min_space_nm;
            let rect = rect.moved(dx, dy);
            for (other, before, turned_before) in &placed_markers {
                if other != layer
                    || !(across || *turned_before)
                    || (before.y0, before.y1) == (rect.y0, rect.y1)
                    || rect.y0 >= before.y1 + space
                    || before.y0 >= rect.y1 + space
                {
                    continue;
                }
                shift = shift.max(space - (rect.x0 - before.x1));
            }
        }
        // Where this unit or a neighbour is turned, their heads meet end to
        // end, past which the pads grow for a via: a pad keeps m1's drawn space
        // from a neighbour's of another net, by a whole pair of grid steps,
        // so that a mirrored row's axis, its strips' middle, stays on grid.
        let mut grown_pads: Vec<(String, Rect)> = Vec::new();
        for (terminal, rects) in &pads {
            let turned_rects = rects.iter().map(&turn).collect::<Result<Vec<_>>>()?;
            let pad = bounding(turned_rects.iter().copied())?;
            let head = Head {
                name: terminal.clone(),
                matched: held_here,
                rect: pad,
            };
            let grown = match matched_heads(tech, &[head], true)? {
                Some(found) => found
                    .into_iter()
                    .next()
                    .flatten()
                    .map_or(pad, |(rect, _)| rect),
                None => pad,
            };
            grown_pads.push((device.net(terminal).to_string(), grown));
        }
        let mut pad_shift = 0;
        for (net, rect) in &grown_pads {
            let rect = rect.moved(dx, dy);
            for (other, before, turned_before) in &placed_pads {
                if other == net
                    || !(across || *turned_before)
                    || rect.y0 >= before.y1 + pad_space
                    || before.y0 >= rect.y1 + pad_space
                {
                    continue;
                }
                pad_shift = pad_shift.max(pad_space - (rect.x0 - before.x1));
            }
        }
        let mut moved_by = 0;
        if shift > 0 {
            moved_by = tech.snap_up(shift)?;
        }
        if pad_shift > 0 {
            let pair = 2 * tech.grid();
            moved_by = moved_by.max(ceil(pad_shift, pair)? * pair);
        }
        dx += moved_by;
        for (net, rect) in &grown_pads {
            placed_pads.push((net.clone(), rect.moved(dx, dy), across));
        }
        let placed = |r: &Rect| -> Result<Rect> { Ok(turn(r)?.moved(dx, dy)) };
        for s in &unit {
            shapes.push(Shape::new(&s.layer, placed(&s.rect)?, &s.net));
        }
        for record in &unit_sized {
            sized.push(record.at(placed(&record.cut.rect)?));
        }
        for body in &bodies {
            units.push(Unit::new(name, placed(body)?));
        }
        for (layer, rect) in &own_markers {
            let rect = rect.moved(dx, dy);
            placed_markers.push((layer.clone(), rect, across));
            match markers.iter_mut().find(|(l, _)| l == layer) {
                Some((_, rects)) => rects.push(rect),
                None => markers.push((layer.clone(), vec![rect])),
            }
        }
        // Parallel strips are joined at their ends.
        for (terminal, rects) in &pads {
            let rects = rects.iter().map(placed).collect::<Result<Vec<_>>>()?;
            let pad = Shape::new("m1", bounding(rects.iter().copied())?, device.net(terminal));
            if rects.len() > 1 {
                shapes.push(pad.clone());
            }
            terminals.push(Terminal::new(name, terminal, pad, held_here));
        }
        x = own.x1 + dx + rules.space_nm;
    }
    let mut merged: Vec<(String, Vec<Rect>)> = Vec::new();
    for (layer, rects) in &markers {
        let joined = merged_markers(tech, layer, rects)?;
        put(&mut merged, layer, joined);
    }
    for (layer, rects) in &merged {
        shapes.extend(rects.iter().map(|rect| Shape::new(layer, *rect, "")));
    }
    // The tap, across the row's markers.
    let bounds = bounding(shapes.iter().map(|s| s.rect))?;
    let tap = mos::tap_row(
        tech,
        least,
        "ptap",
        &first.body,
        bounds.x0,
        bounds.x1,
        TapOptions {
            contact_rows: 1,
            ..TapOptions::default()
        },
    )?;
    let dy = -head - rules.tap_space_nm - tap.active.y1;
    shapes.extend(
        tap.shapes
            .iter()
            .map(|s| Shape::new(&s.layer, s.rect.moved(0, dy), &s.net)),
    );
    sized.extend(tap.sized.iter().map(|s| s.at(s.cut.rect.moved(0, dy))));
    let sides = tech.enclosure("pplus", "tap")?.sides;
    let implant = tap.active.moved(0, dy).grown(sides, sides)?;
    shapes.push(Shape::new("pplus", implant, ""));
    let empty = Vec::new();
    let pplus = get(&merged, "pplus").unwrap_or(&empty);
    shapes.extend(bridges(tech, &implant, pplus)?);
    let rail = tap
        .rail
        .ok_or_else(|| Error::Value("a tap row without a rail".to_string()))?;
    let rail = Shape::new("m1", rail.moved(0, dy), &first.body);
    for (name, _) in devices {
        terminals.push(Terminal::new(name, "body", rail.clone(), false));
    }
    let clearance = marker_clearance(tech, &rules.markers)?;
    Ok(Drawing {
        shapes,
        terminals,
        turnable: true,
        clearance,
        sized,
        units,
    })
}

/// The largest space that the rules ask between `markers`' layers and
/// others, 0 for none.
fn marker_clearance(tech: &Tech, markers: &[Marker]) -> Result<i64> {
    let mut clearance = 0;
    for (k, marker) in markers.iter().enumerate() {
        let space = tech.layer(&marker.layer)?.min_space_nm;
        clearance = if k == 0 { space } else { clearance.max(space) };
    }
    Ok(clearance)
}

/// A head's contacts, across the strip in `region`: one slot, or as many
/// squares as fit.
fn head_contacts(
    tech: &Tech,
    rules: &ResistorLayout,
    region: &Rect,
    net: &str,
) -> Result<Vec<Shape>> {
    if rules.contact_slot_nm != 0 {
        let slot = rules.contact_slot_nm;
        let x0 = tech.snap_down(region.cx() - floor(slot, 2)?)?;
        return Ok(vec![Shape::new(
            "contact",
            Rect::checked(x0, region.y0, x0 + slot, region.y1)?,
            net,
        )]);
    }
    let sides = tech.enclosure(&rules.head, "contact")?.sides;
    primitives::cuts(tech, "contact", &region.grown(-sides, 0)?, net, None)
}

/// The conductors over `cuts` up to "m1", with the cuts between them, each
/// enclosing the cuts below it and above it on every side by the PDK's
/// figure for a matched device's cuts where `matched`: the shapes and the
/// "m1" pad (passives.py's `_up_to_m1`).
fn up_to_m1(tech: &Tech, cuts: &[Shape], net: &str, matched: bool) -> Result<(Vec<Shape>, Rect)> {
    let mut shapes: Vec<Shape> = Vec::new();
    let first = cuts
        .first()
        .ok_or_else(|| Error::Index("list index out of range".to_string()))?;
    let mut layer = cut(tech, &first.layer)?.above.clone();
    let mut cuts: Vec<Shape> = cuts.to_vec();
    loop {
        let mut pad = primitives::enclose(tech, &layer, &cuts, None, true)?;
        if matched {
            pad = pad.union(&mos::around(tech, &layer, &cuts)?);
        }
        if layer == "m1" {
            shapes.push(Shape::new(&layer, pad, net));
            return Ok((shapes, pad));
        }
        let up = tech.stack(&layer, "m1")?;
        let first = up
            .first()
            .ok_or_else(|| Error::Index("list index out of range".to_string()))?;
        let next = &tech.pdk().layout.cuts[*first];
        let mut sides = tech.enclosure(&layer, &next.name)?.sides;
        if matched {
            sides = sides.max(tech.matched_enclosure(&layer, &next.name)?);
            // Wide enough to hold a cut within it by the figure: sky130A's li
            // over a licon slot is narrower than an mcon and TCONOVLP's.
            let least = next.size_nm + 2 * sides;
            pad = pad.grown(
                tech.snap_up(ceil((least - pad.width()).max(0), 2)?)?,
                tech.snap_up(ceil((least - pad.height()).max(0), 2)?)?,
            )?;
        }
        let above = primitives::cuts(tech, &next.name, &pad.grown(-sides, -sides)?, net, None)?;
        if matched && !above.is_empty() {
            pad = pad.union(&mos::around(tech, &layer, &above)?);
        }
        shapes.push(Shape::new(&layer, pad, net));
        shapes.extend(above.iter().cloned());
        cuts = above;
        layer = next.above.clone();
    }
}

/// Where `marker` is around a resistor's `strip`, whose body is from y = 0
/// to `length`.
fn marker_rects(marker: &Marker, strip: &Rect, length: i64) -> Result<Vec<Rect>> {
    let (sides, ends) = (marker.sides_nm, marker.ends_nm);
    let (x0, x1) = (strip.x0 - sides, strip.x1 + sides);
    match marker.part.as_known() {
        Some(Part::BODY) => Ok(vec![Rect::checked(x0, -ends, x1, length + ends)?]),
        Some(Part::HEADS) => Ok(vec![
            Rect::checked(x0, length, x1, strip.y1 + ends)?,
            Rect::checked(x0, strip.y0 - ends, x1, 0)?,
        ]),
        Some(Part::STRIP) => Ok(vec![strip.grown(sides, ends)?]),
        _ => Err(Error::Passives(format!(
            "marker {} has no part",
            marker.layer
        ))),
    }
}

/// `rect`, widened along x to `layer`'s minimum width and area, if it has
/// them.
fn at_least_marker(tech: &Tech, layer: &str, rect: &Rect) -> Result<Rect> {
    if tech.layer(layer)?.min_width_nm == 0 {
        return Ok(*rect);
    }
    primitives::at_least(tech, layer, rect, true, true)
}

/// `rects` of a row, with neighbours of the same height that overlap or
/// are closer than `layer`'s space joined into one.
fn merged_markers(tech: &Tech, layer: &str, rects: &[Rect]) -> Result<Vec<Rect>> {
    let space = tech.layer(layer)?.min_space_nm;
    let mut sorted = rects.to_vec();
    sorted.sort_by_key(|r| (r.y0, r.y1, r.x0));
    let mut found: Vec<Rect> = Vec::new();
    for rect in sorted {
        match found.last_mut() {
            Some(last)
                if (last.y0, last.y1) == (rect.y0, rect.y1) && rect.x0 - last.x1 < space.max(1) =>
            {
                *last = last.union(&rect);
            }
            _ => found.push(rect),
        }
    }
    Ok(found)
}

/// Implant between the tap's `implant` and the resistors' implant
/// `markers` above it that are closer than the implant's space.
fn bridges(tech: &Tech, implant: &Rect, markers: &[Rect]) -> Result<Vec<Shape>> {
    let mut found = Vec::new();
    for marker in markers {
        let gap = marker.y0 - implant.y1;
        if 0 < gap && gap < tech.space("pplus", None)? {
            let (x0, x1) = (implant.x0.max(marker.x0), implant.x1.min(marker.x1));
            found.push(Shape::new(
                "pplus",
                Rect::checked(x0, implant.y1, x1, marker.y0)?,
                "",
            ));
        }
    }
    Ok(found)
}

fn capacitor_rules<'a>(tech: &'a Tech, device: &Capacitor) -> Result<&'a CapacitorLayout> {
    tech.pdk()
        .layout
        .capacitors
        .iter()
        .find(|c| c.cell == device.cell)
        .ok_or_else(|| {
            Error::Passives(format!(
                "{}'s layout rules don't draw {}",
                tech.name(),
                device.cell
            ))
        })
}

/// Capacitor `name`: each multiplier a top plate, side by side from x = 0,
/// on one bottom plate, whose cuts are on the `contacts` side ("left" or
/// "right") of the top plates. The width is along x.
pub fn capacitor(tech: &Tech, name: &str, device: &Capacitor, contacts: &str) -> Result<Drawing> {
    if contacts != "left" && contacts != "right" {
        return Err(Error::Passives(format!(
            "{name}'s contacts can be left or right, not {contacts}"
        )));
    }
    let rules = capacitor_rules(tech, device)?;
    let drawing =
        draw_capacitor(tech, rules, name, device).map_err(|e| as_own(e, passives_error))?;
    if contacts == "right" {
        return Ok(drawing);
    }
    let mirrored = |shape: &Shape| -> Shape {
        let r = shape.rect;
        Shape {
            rect: Rect::new(-r.x1, r.y0, -r.x0, r.y1),
            ..shape.clone()
        }
    };
    Ok(Drawing {
        shapes: drawing.shapes.iter().map(mirrored).collect(),
        terminals: drawing
            .terminals
            .iter()
            .map(|t| Terminal::new(&t.device, &t.name, mirrored(&t.shape), false))
            .collect(),
        units: (drawing.units.iter())
            .map(|u| u.at(Rect::new(-u.rect.x1, u.rect.y0, -u.rect.x0, u.rect.y1)))
            .collect(),
        ..drawing
    })
}

fn draw_capacitor(
    tech: &Tech,
    rules: &CapacitorLayout,
    name: &str,
    device: &Capacitor,
) -> Result<Drawing> {
    let (width, length) = (device.width, device.length);
    let top = cut(tech, &rules.plate_cut)?.above.clone();
    let inside = tech.enclosure(&rules.plate, &rules.plate_cut)?.sides;
    let mut shapes: Vec<Shape> = Vec::new();
    let mut terminals: Vec<Terminal> = Vec::new();
    let mut plates: Vec<Rect> = Vec::new();
    let mut pads: Vec<Rect> = Vec::new();
    for k in 0..device.multiplier {
        let x = k * (width + rules.plate_space_nm);
        let plate = Rect::checked(x, 0, x + width, length)?;
        plates.push(plate);
        let cuts = primitives::cuts(
            tech,
            &rules.plate_cut,
            &plate.grown(-inside, -inside)?,
            &device.a,
            None,
        )?;
        pads.push(primitives::enclose(tech, &top, &cuts, None, true)?);
        shapes.push(Shape::new(&rules.plate, plate, &device.a));
        shapes.extend(cuts);
        for marker in &rules.markers {
            shapes.push(Shape::new(
                &marker.layer,
                plate.grown(marker.sides_nm, marker.ends_nm)?,
                "",
            ));
        }
        shapes.extend(length_marker(rules, &plate)?);
    }
    // One pad over all the top plates, which joins them.
    let pad = Shape::new(&top, bounding(pads.iter().copied())?, &device.a);
    shapes.push(pad.clone());
    terminals.push(Terminal::new(name, "a", pad, false));
    // The bottom plate, and its cuts in a column to the right.
    let span = bounding(plates.iter().copied())?;
    let between = cut_between(tech, &rules.bottom, &top)?;
    let around = tech.enclosure(&rules.bottom, &rules.plate)?.sides;
    let plate = span.grown(around, around)?;
    let x = span.x1 + rules.contact_space_nm;
    let column = primitives::cuts(
        tech,
        &between.name,
        &Rect::checked(
            x,
            plate.y0 + rules.contact_enclosure_nm,
            x + between.size_nm,
            plate.y1 - rules.contact_enclosure_nm,
        )?,
        &device.b,
        None,
    )?;
    let right = crate::most(column.iter().map(|c| c.rect.x1))? + rules.contact_enclosure_nm;
    let plate = Rect::checked(plate.x0, plate.y0, plate.x1.max(right), plate.y1)?;
    let strip = Shape::new(
        &top,
        primitives::enclose(tech, &top, &column, None, true)?,
        &device.b,
    );
    shapes.push(Shape::new(&rules.bottom, plate, &device.b));
    shapes.extend(column);
    shapes.push(strip.clone());
    // A capacitor has no diffusion under it, which the foundry's fill would
    // put there unless it is kept out (GF180MCU's DCF.1a).
    let fill = &tech.pdk().layout.fill_exclusion;
    if !fill.is_empty() {
        shapes.push(Shape::new(fill, plate, ""));
    }
    terminals.push(Terminal::new(name, "b", strip, false));
    Ok(Drawing {
        shapes,
        terminals,
        turnable: width == length,
        clearance: rules.space_nm,
        sized: Vec::new(),
        units: plates.iter().map(|plate| Unit::new(name, *plate)).collect(),
    })
}

/// One of capacitor `name`'s multipliers on a bottom plate of its own, as
/// passives.py's `capacitor_unit` says.
pub fn capacitor_unit(tech: &Tech, name: &str, device: &Capacitor) -> Result<Drawing> {
    let rules = capacitor_rules(tech, device)?;
    let ruled = || -> Result<(String, i64, i64)> {
        Ok((
            cut(tech, &rules.plate_cut)?.above.clone(),
            tech.enclosure(&rules.plate, &rules.plate_cut)?.sides,
            tech.enclosure(&rules.bottom, &rules.plate)?.sides,
        ))
    };
    let (top, inside, around) = ruled().map_err(|e| as_own(e, passives_error))?;
    let plate = Rect::checked(0, 0, device.width, device.length)?;
    let cuts = primitives::cuts(
        tech,
        &rules.plate_cut,
        &plate.grown(-inside, -inside)?,
        &device.a,
        None,
    )?;
    let pad = Shape::new(
        &top,
        primitives::enclose(tech, &top, &cuts, None, true)?,
        &device.a,
    );
    let bottom = Shape::new(&rules.bottom, plate.grown(around, around)?, &device.b);
    let mut shapes = vec![Shape::new(&rules.plate, plate, &device.a)];
    shapes.extend(cuts);
    shapes.push(pad.clone());
    shapes.push(bottom.clone());
    for marker in &rules.markers {
        shapes.push(Shape::new(
            &marker.layer,
            plate.grown(marker.sides_nm, marker.ends_nm)?,
            "",
        ));
    }
    shapes.extend(length_marker(rules, &plate)?);
    // As `capacitor`'s: every bottom plate keeps the foundry's fill out.
    let fill = &tech.pdk().layout.fill_exclusion;
    if !fill.is_empty() {
        shapes.push(Shape::new(fill, bottom.rect, ""));
    }
    Ok(Drawing {
        shapes,
        terminals: vec![
            Terminal::new(name, "a", pad, false),
            Terminal::new(name, "b", bottom, false),
        ],
        turnable: device.width == device.length,
        clearance: rules.space_nm,
        sized: Vec::new(),
        units: vec![Unit::new(name, plate)],
    })
}

/// A diode's terminals by its junction: the diffusion's and the tap's.
fn diode_terminals(junction: Junction) -> Option<(&'static str, &'static str)> {
    match junction {
        Junction::N_IN_SUBSTRATE => Some(("c", "a")),
        Junction::P_IN_NWELL => Some(("a", "c")),
        _ => None,
    }
}

/// The terminal of a diode of `cell` that its tap ties, its body: the
/// anode of an N+ diode in the substrate, the cathode of a P+ one in an
/// n-well; None where the PDK's classes don't give its junction.
pub fn diode_body(tech: &Tech, cell: &str) -> Option<&'static str> {
    tech.pdk()
        .diode_classes
        .iter()
        .find(|c| c.cell == cell)
        .and_then(|c| c.junction.as_known())
        .and_then(diode_terminals)
        .map(|(_, outer)| outer)
}

/// Diode `name`, as passives.py's `diode` says.
pub fn diode(tech: &Tech, least: LeastRows, name: &str, device: &Diode) -> Result<Drawing> {
    let rules = tech
        .pdk()
        .layout
        .diodes
        .iter()
        .find(|d| d.cell == device.cell);
    let junction = tech
        .pdk()
        .diode_classes
        .iter()
        .find(|c| c.cell == device.cell)
        .and_then(|c| c.junction.as_known());
    let found = rules.zip(junction.and_then(|j| diode_terminals(j).map(|t| (j, t))));
    let Some((rules, (_, terminals))) = found else {
        return Err(Error::Passives(format!(
            "{}'s layout rules don't draw {}",
            tech.name(),
            device.cell
        )));
    };
    draw_diode(tech, least, rules, name, device, terminals).map_err(|e| as_own(e, passives_error))
}

fn draw_diode(
    tech: &Tech,
    least: LeastRows,
    rules: &DiodeLayout,
    name: &str,
    device: &Diode,
    (inner, outer): (&str, &str),
) -> Result<Drawing> {
    let (net, other) = (device.net(inner), device.net(outer));
    let diffusion = Rect::checked(0, 0, device.width, device.length)?;
    let enclosure = tech.enclosure("diff", "contact")?;
    let region = Rect::checked(
        diffusion.x0 + enclosure.sides,
        diffusion.y0 + enclosure.ends,
        diffusion.x1 - enclosure.sides,
        diffusion.y1 - enclosure.ends,
    )?;
    let contacts = primitives::cuts(tech, "contact", &region, net, None)?;
    let (stack, pad) = up_to_m1(tech, &contacts, net, false)?;
    let mut shapes = vec![Shape::new("diff", diffusion, net)];
    shapes.extend(contacts);
    shapes.extend(stack);
    for marker in &rules.markers {
        shapes.push(Shape::new(
            &marker.layer,
            diffusion.grown(marker.sides_nm, marker.ends_nm)?,
            "",
        ));
    }
    let gap = rules.tap_space_nm.max(tech.space("diff", Some("tap"))?);
    let tap_implant = if rules.implant == "nplus" {
        "pplus"
    } else {
        "nplus"
    };
    let kind = if tap_implant == "pplus" {
        "ptap"
    } else {
        "ntap"
    };
    let tapped = |x0: i64, x1: i64| {
        mos::tap_row(
            tech,
            least,
            kind,
            other,
            x0,
            x1,
            TapOptions {
                contact_rows: 1,
                ..TapOptions::default()
            },
        )
    };
    let mut row = tapped(0, diffusion.x1)?;
    let side = row.active.height();
    if rules.ring {
        row = tapped(-gap - side, diffusion.x1 + gap + side)?;
    } else if row.active.area() < tech.layer("tap")?.min_area_nm2 {
        // Long enough for its least area.
        let long = tech.snap_up(ceil(tech.layer("tap")?.min_area_nm2, side)?)?;
        let x0 = tech.snap_down(floor(diffusion.width() - long, 2)?)?;
        row = tapped(x0, x0 + long)?;
    }
    let dy = -gap - row.active.y1;
    shapes.extend(
        row.shapes
            .iter()
            .map(|s| Shape::new(&s.layer, s.rect.moved(0, dy), &s.net)),
    );
    let sized: Vec<Sized> = row
        .sized
        .iter()
        .map(|s| s.at(s.cut.rect.moved(0, dy)))
        .collect();
    let mut taps = vec![row.active.moved(0, dy)];
    if rules.ring {
        // The ring's other sides, tap alone, joined to the row's, so that
        // the diffusion's wires leave it over them.
        let (x0, x1) = (taps[0].x0, taps[0].x1);
        let top = diffusion.y1 + gap;
        let sides = [
            Rect::checked(x0, top, x1, top + side)?,
            Rect::checked(x0, taps[0].y1, x0 + side, top)?,
            Rect::checked(x1 - side, taps[0].y1, x1, top)?,
        ];
        taps.extend(sides);
        shapes.extend(taps[1..].iter().map(|t| Shape::new("tap", *t, other)));
    }
    // The implants meet halfway between the diffusion and the tap, as far
    // from each as from the other (SKY130's n/psd.7).
    let half = tech.snap_down(floor(gap, 2)?)?;
    let sides = tech.enclosure(&rules.implant, "diff")?.sides;
    let mut implant = diffusion.grown(sides, sides)?;
    if rules.ring {
        implant = diffusion.grown(half, half)?;
    }
    let implant = Rect::checked(implant.x0, -half, implant.x1, implant.y1)?;
    shapes.push(Shape::new(&rules.implant, implant, ""));
    let around = tech.enclosure(tap_implant, "tap")?.sides;
    let outside = bounding(taps.iter().copied())?.grown(around, around)?;
    if rules.ring {
        let pieces = [
            Rect::checked(outside.x0, outside.y0, outside.x1, implant.y0)?,
            Rect::checked(outside.x0, implant.y1, outside.x1, outside.y1)?,
            Rect::checked(outside.x0, implant.y0, implant.x0, implant.y1)?,
            Rect::checked(implant.x1, implant.y0, outside.x1, implant.y1)?,
        ];
        shapes.extend(
            pieces
                .iter()
                .map(|piece| Shape::new(tap_implant, *piece, "")),
        );
    } else {
        shapes.push(Shape::new(
            tap_implant,
            Rect::checked(outside.x0, outside.y0, outside.x1, implant.y0)?,
            "",
        ));
    }
    if !rules.well.is_empty() {
        let sides = tech.enclosure(&rules.well, "diff")?.sides;
        let mut around = vec![diffusion.grown(sides, sides)?];
        for t in &taps {
            let sides = tech.enclosure(&rules.well, "tap")?.sides;
            around.push(t.grown(sides, sides)?);
        }
        let well = bounding(around)?;
        shapes.push(Shape::new(
            &rules.well,
            at_least_marker(tech, &rules.well, &well)?,
            "",
        ));
    }
    let rail = row
        .rail
        .ok_or_else(|| Error::Value("a tap row without a rail".to_string()))?;
    let rail = Shape::new("m1", rail.moved(0, dy), other);
    let mut clearance = marker_clearance(tech, &rules.markers)?;
    if !rules.well.is_empty() {
        clearance = clearance.max(tech.space(&rules.well, None)?);
    }
    Ok(Drawing {
        shapes,
        terminals: vec![
            Terminal::new(name, inner, Shape::new("m1", pad, net), false),
            Terminal::new(name, outer, rail, false),
        ],
        turnable: true,
        clearance,
        sized,
        units: Vec::new(),
    })
}

/// The marker that names top plate `plate`'s length to a foundry's LVS, if
/// the PDK has one: a strip inside it along its edge at the start of its
/// length, across its width.
fn length_marker(rules: &CapacitorLayout, plate: &Rect) -> Result<Vec<Shape>> {
    let Some(marker) = rules.length_marker.as_option() else {
        return Ok(Vec::new());
    };
    Ok(vec![Shape::new(
        &marker.layer,
        Rect::checked(plate.x0, plate.y0, plate.x1, plate.y0 + marker.depth_nm)?,
        "",
    )])
}

/// `drawing` with its heads widened as [`matched_heads`] widens them
/// (passives.py's `matched_heads`): each terminal that grew a shape of its
/// head's rectangle, added after the drawing's shapes, and its terminal on
/// it; the drawing as it is where none widens.
pub fn with_matched_heads(tech: &Tech, drawing: Drawing, least: bool) -> Result<Drawing> {
    let heads: Vec<Head> = drawing
        .terminals
        .iter()
        .map(|t| Head {
            name: t.name.clone(),
            matched: t.matched,
            rect: t.shape.rect,
        })
        .collect();
    let Some(found) = matched_heads(tech, &heads, least)? else {
        return Ok(drawing);
    };
    let Drawing {
        mut shapes,
        terminals,
        turnable,
        clearance,
        sized,
        units,
    } = drawing;
    let mut widened = Vec::with_capacity(terminals.len());
    for (t, head) in terminals.into_iter().zip(found) {
        let Some((rect, grew)) = head else {
            widened.push(t);
            continue;
        };
        let shape = Shape {
            layer: t.shape.layer.clone(),
            rect,
            net: t.shape.net.clone(),
        };
        if grew {
            shapes.push(shape.clone());
        }
        widened.push(Terminal { shape, ..t });
    }
    Ok(Drawing {
        shapes,
        terminals: widened,
        turnable,
        clearance,
        sized,
        units,
    })
}

/// What `matched_heads` reads of a drawing's terminal.
#[derive(Clone, Debug)]
pub struct Head {
    pub name: String,
    pub matched: bool,
    pub rect: Rect,
}

/// By terminal, its head's rectangle and whether it grew, or None where it
/// stays; None for a drawing that stays as it is (`matched_heads`).
pub type Widened = Option<Vec<Option<(Rect, bool)>>>;

/// Each terminal of a drawing with its heads widened as passives.py's
/// `matched_heads` says: None where the drawing stays as it is; else, by
/// terminal, None for one that stays ("body"), or its rectangle and
/// whether it grew, a shape to add.
pub fn matched_heads(tech: &Tech, heads: &[Head], least: bool) -> Result<Widened> {
    let via = first_via(tech)?;
    let figure = if heads.iter().any(|h| h.matched) {
        tech.snap_up(tech.matched_enclosure("m1", &via.name)?)?
    } else {
        0
    };
    let base = if least {
        via.size_nm + 2 * tech.enclosure("m1", &via.name)?.ends
    } else {
        0
    };
    if figure == 0 && base == 0 {
        return Ok(None);
    }
    let half = |amount: i64| -> Result<i64> {
        if amount <= 0 {
            return Ok(0);
        }
        Ok(ceil(amount, 2 * tech.grid())? * tech.grid())
    };
    let mut found = Vec::new();
    for head in heads {
        if head.name == "body" {
            found.push(None);
            continue;
        }
        let (mut wide, mut tall) = (base, base);
        if head.matched && figure != 0 {
            wide = wide.max(2 * via.size_nm + via.space_nm + 2 * figure);
            tall = tall.max(via.size_nm + 2 * figure);
        }
        let rect = head.rect;
        let grown = rect.grown(half(wide - rect.width())?, half(tall - rect.height())?)?;
        found.push(Some((grown, grown != rect)));
    }
    Ok(Some(found))
}
