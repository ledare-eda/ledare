// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Built-in Ledare symbols (devices and port flags) and the `drawn` symbol
//! builder/validator (proposals/done/schematic_geometry.md, "Parts" and "Symbols").
//!
//! Every built-in symbol is constructed through the exact same artwork parser
//! and symbol validation checks as a block's `drawn(...)` symbol.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use buffa::{EnumValue, MessageField};
use schematic_words::Name;
use symbol_rust_proto::ledare::schematic::{self as proto, path_segment, shape};

use crate::coords::{Direction, GridBox, GridPoint, TextAnchor};
use crate::input::{DeviceKind, PortDirection};
use crate::svg::{ALLOWED_CLASSES, parse_art};

/// Default height (in grid steps) of the text room reserved above an instance's
/// box.
pub const INSTANCE_TEXT_ROOM_HEIGHT: i32 = 2;

/// Default width (in grid steps) of the text room reserved beside a device's
/// box (on its bulk/right side).
pub const DEVICE_TEXT_ROOM_WIDTH: i32 = 4;

/// Width (in grid steps) of the compact text room reserved beside a 3-terminal
/// implicit-bulk MOSFET's box.
pub const IMPLICIT_BULK_TEXT_ROOM_WIDTH: i32 = 3;

/// A pin declaration passed to [`drawn`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SymbolPinSpec {
    /// Pin (port) name.
    pub name: String,
    /// Integer grid coordinate relative to the symbol's origin `(0, 0)`.
    pub at: GridPoint,
    /// Direction the pin points (`"left"`, `"right"`, `"up"`, `"down"`).
    pub direction: String,
}

impl SymbolPinSpec {
    /// Convenience constructor for a [`SymbolPinSpec`].
    pub fn new(name: impl Into<String>, at: GridPoint, direction: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            at,
            direction: direction.into(),
        }
    }
}

/// A validation refusal when constructing or checking a [`proto::Symbol`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SymbolError {
    /// Human-readable diagnostic message.
    pub message: String,
}

impl SymbolError {
    /// Creates a [`SymbolError`].
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for SymbolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for SymbolError {}

/// Builds and validates a custom `drawn(box, pins, art)` symbol.
///
/// If `expected_ports` is `Some`, every port in `expected_ports` must appear
/// exactly once in `pins` and no unknown pin name is permitted.
/// The default `text_room` is placed above the box:
/// `(box.min_x, box.min_y - 2)..(box.max_x, box.min_y)`.
pub fn drawn(
    box_min: GridPoint,
    box_max: GridPoint,
    pins: &[SymbolPinSpec],
    art: &str,
    expected_ports: Option<&[&str]>,
) -> Result<proto::Symbol, Vec<SymbolError>> {
    let Some(tr_min_y) = box_min.y.checked_sub(INSTANCE_TEXT_ROOM_HEIGHT) else {
        return Err(vec![SymbolError::new(format!(
            "symbol box min_y ({}) overflows when placing text_room above it",
            box_min.y
        ))]);
    };
    let text_room = GridBox::new(box_min.x, tr_min_y, box_max.x, box_min.y);
    drawn_with_text_room(box_min, box_max, text_room, pins, art, expected_ports)
}

/// Builds and validates a `drawn` symbol with an explicit `text_room`.
pub fn drawn_with_text_room(
    box_min: GridPoint,
    box_max: GridPoint,
    text_room: GridBox,
    pins: &[SymbolPinSpec],
    art: &str,
    expected_ports: Option<&[&str]>,
) -> Result<proto::Symbol, Vec<SymbolError>> {
    let mut errors = Vec::new();
    let grid_box = GridBox::new(box_min.x, box_min.y, box_max.x, box_max.y);

    if !grid_box.is_valid() {
        errors.push(SymbolError::new(format!(
            "symbol box {grid_box} is invalid: first corner must be strictly above and to the left of the second"
        )));
    } else if !grid_box.contains(GridPoint::new(0, 0)) {
        errors.push(SymbolError::new(format!(
            "symbol box {grid_box} must contain the origin (0, 0)"
        )));
    }

    let mut proto_pins = Vec::with_capacity(pins.len());
    for pin in pins {
        let dir = match Direction::parse(&pin.direction) {
            Some(d) => d.to_proto(),
            None => {
                errors.push(SymbolError::new(format!(
                    "pin `{}` has invalid direction `{}`: expected `left`, `right`, `up` or `down`",
                    pin.name, pin.direction
                )));
                proto::Direction::DIRECTION_UNSPECIFIED
            }
        };
        proto_pins.push(proto::SymbolPin {
            name: pin.name.clone(),
            at: MessageField::some(pin.at.to_proto()),
            direction: EnumValue::from(dir),
            label: String::new(),
            has_label: false,
            label_at: MessageField::none(),
            label_anchor: EnumValue::from(proto::TextAnchor::TEXT_ANCHOR_UNSPECIFIED),
            ..Default::default()
        });
    }

    let parsed = match parse_art(art) {
        Ok(p) => p,
        Err(err) => {
            errors.push(SymbolError::new(err.message));
            Default::default()
        }
    };

    let symbol = proto::Symbol {
        r#box: MessageField::some(grid_box.to_proto()),
        text_room: MessageField::some(text_room.to_proto()),
        pins: proto_pins,
        shapes: parsed.shapes,
        texts: parsed.texts,
        ..Default::default()
    };

    // Only run geometry-dependent pin checks if the box itself was valid;
    // always run port-name checks so callers see all errors at once.
    validate_symbol_inner(&symbol, expected_ports, grid_box.is_valid(), &mut errors);

    if errors.is_empty() {
        Ok(symbol)
    } else {
        Err(errors)
    }
}

/// Validates a resolved [`proto::Symbol`] (for example one read from a child
/// block's symbol file or built programmatically).
pub fn validate_symbol(
    symbol: &proto::Symbol,
    expected_ports: Option<&[&str]>,
) -> Result<(), Vec<SymbolError>> {
    let mut errors = Vec::new();
    let Some(box_proto) = symbol.r#box.as_option() else {
        errors.push(SymbolError::new("symbol is missing its `box`"));
        return Err(errors);
    };
    let grid_box = GridBox::from_proto(box_proto);
    let box_ok = if !grid_box.is_valid() {
        errors.push(SymbolError::new(format!(
            "symbol box {grid_box} is invalid: first corner must be strictly above and to the left of the second"
        )));
        false
    } else if !grid_box.contains(GridPoint::new(0, 0)) {
        errors.push(SymbolError::new(format!(
            "symbol box {grid_box} must contain the origin (0, 0)"
        )));
        false
    } else {
        true
    };

    for pin in &symbol.pins {
        if pin
            .direction
            .as_known()
            .and_then(Direction::from_proto)
            .is_none()
        {
            errors.push(SymbolError::new(format!(
                "pin `{}` has unspecified or invalid direction",
                pin.name
            )));
        }
    }

    validate_symbol_inner(symbol, expected_ports, box_ok, &mut errors);

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn validate_symbol_inner(
    symbol: &proto::Symbol,
    expected_ports: Option<&[&str]>,
    box_ok: bool,
    errors: &mut Vec<SymbolError>,
) {
    let grid_box = symbol
        .r#box
        .as_option()
        .map(GridBox::from_proto)
        .unwrap_or_default();

    // Validate `text_room` is present and has strictly positive dimensions.
    match symbol.text_room.as_option() {
        None => {
            errors.push(SymbolError::new("symbol is missing its `text_room`"));
        }
        Some(tr_proto) => {
            let tr = GridBox::from_proto(tr_proto);
            if !tr.is_valid() {
                errors.push(SymbolError::new(format!(
                    "symbol `text_room` {tr} is invalid: first corner must be strictly above and to the left of the second"
                )));
            }
        }
    }

    // Check pin identifier validity, duplicate pin names, missing `at`, label
    // payload validity, and expected ports.
    let mut seen_names: BTreeSet<&str> = BTreeSet::new();
    for pin in &symbol.pins {
        if let Err(err) = Name::port(&pin.name) {
            errors.push(SymbolError::new(format!(
                "symbol pin has invalid name: {err}"
            )));
        }
        if !seen_names.insert(pin.name.as_str()) {
            errors.push(SymbolError::new(format!(
                "symbol names pin `{}` more than once",
                pin.name
            )));
        }
        if pin.at.as_option().is_none() {
            errors.push(SymbolError::new(format!(
                "pin `{}` is missing its `at` coordinate",
                pin.name
            )));
        }
        if let Some(ch) = pin.label.chars().find(|&c| !is_valid_xml_char(c)) {
            errors.push(SymbolError::new(format!(
                "pin `{}` label contains invalid XML 1.0 character U+{:04X}",
                pin.name, ch as u32
            )));
        }
        if pin.has_label {
            match pin.label_at.as_option() {
                None => {
                    errors.push(SymbolError::new(format!(
                        "pin `{}` has `has_label = true` but is missing `label_at`",
                        pin.name
                    )));
                }
                Some(pt) if !pt.x.is_finite() || !pt.y.is_finite() => {
                    errors.push(SymbolError::new(format!(
                        "pin `{}` has non-finite `label_at` coordinate",
                        pin.name
                    )));
                }
                Some(_) => {}
            }
            if pin
                .label_anchor
                .as_known()
                .and_then(TextAnchor::from_proto)
                .is_none()
            {
                errors.push(SymbolError::new(format!(
                    "pin `{}` has `has_label = true` with unspecified or invalid `label_anchor`",
                    pin.name
                )));
            }
        }
    }

    if let Some(expected) = expected_ports {
        let expected_set: BTreeSet<&str> = expected.iter().copied().collect();
        for pin in &symbol.pins {
            if !expected_set.contains(pin.name.as_str()) {
                errors.push(SymbolError::new(format!(
                    "symbol names pin `{}`, which is not a port of the block",
                    pin.name
                )));
            }
        }
        for port in expected {
            if !seen_names.contains(port) {
                errors.push(SymbolError::new(format!("symbol is missing port `{port}`")));
            }
        }
    }

    validate_symbol_shapes(&symbol.shapes, errors);
    validate_symbol_texts(&symbol.texts, errors);

    if !box_ok {
        return;
    }

    // Check pin positions inside/on box, edge direction, duplicate coords,
    // and pins standing in another pin's outward ray.
    let mut coord_owner: BTreeMap<GridPoint, &str> = BTreeMap::new();
    let mut valid_pins: Vec<(&str, GridPoint, Direction)> = Vec::new();

    for pin in &symbol.pins {
        let Some(at_proto) = pin.at.as_option() else {
            continue;
        };
        let at = GridPoint::from_proto(at_proto);
        if !grid_box.contains(at) {
            errors.push(SymbolError::new(format!(
                "pin `{}` at {at} is outside the symbol box {grid_box}",
                pin.name
            )));
            continue;
        }
        if let Some(prev) = coord_owner.insert(at, pin.name.as_str()) {
            errors.push(SymbolError::new(format!(
                "pins `{prev}` and `{}` are both at {at}",
                pin.name
            )));
        }
        let Some(dir) = pin.direction.as_known().and_then(Direction::from_proto) else {
            continue;
        };
        if grid_box.on_edge(at) && at.step(dir).is_some_and(|next| grid_box.contains(next)) {
            errors.push(SymbolError::new(format!(
                "pin `{}` on the box edge at {at} points `{dir}`, which does not point out of the box {grid_box}",
                pin.name
            )));
        }
        valid_pins.push((pin.name.as_str(), at, dir));
    }

    // Check that no pin stands on another pin's outward ray to the box edge.
    for &(name_a, at_a, dir_a) in &valid_pins {
        let edge_a = grid_box.ray_to_edge(at_a, dir_a);
        if edge_a == at_a {
            continue;
        }
        for &(name_b, at_b, _) in &valid_pins {
            if name_a == name_b || at_a == at_b {
                continue;
            }
            if on_open_start_segment(at_b, at_a, edge_a) {
                errors.push(SymbolError::new(format!(
                    "pin `{name_b}` at {at_b} stands in pin `{name_a}`'s way out of the box ({at_a} -> {edge_a})"
                )));
            }
        }
    }
}

fn validate_proto_point(pt: Option<&proto::Point>, context: &str, errors: &mut Vec<SymbolError>) {
    match pt {
        None => errors.push(SymbolError::new(format!("{context} is missing a point"))),
        Some(p) if !p.x.is_finite() || !p.y.is_finite() => {
            errors.push(SymbolError::new(format!(
                "{context} has non-finite coordinates ({}, {})",
                p.x, p.y
            )));
        }
        Some(_) => {}
    }
}

fn validate_symbol_shapes(shapes: &[proto::Shape], errors: &mut Vec<SymbolError>) {
    for (idx, s) in shapes.iter().enumerate() {
        if !ALLOWED_CLASSES.contains(&s.css_class.as_str()) {
            errors.push(SymbolError::new(format!(
                "symbol shape #{idx} has invalid css_class `{}`",
                s.css_class
            )));
        }
        let Some(kind) = &s.kind else {
            errors.push(SymbolError::new(format!(
                "symbol shape #{idx} is missing its geometry kind"
            )));
            continue;
        };
        match kind {
            shape::Kind::Path(path) => {
                if path.segments.is_empty() {
                    errors.push(SymbolError::new(format!(
                        "symbol shape #{idx} path must not be empty"
                    )));
                    continue;
                }
                if !matches!(path.segments[0].kind, Some(path_segment::Kind::MoveTo(_))) {
                    errors.push(SymbolError::new(format!(
                        "symbol shape #{idx} path must start with MoveTo"
                    )));
                }
                for (seg_i, seg) in path.segments.iter().enumerate() {
                    let ctx = format!("symbol shape #{idx} path segment #{seg_i}");
                    let Some(sk) = &seg.kind else {
                        errors.push(SymbolError::new(format!("{ctx} is missing its kind")));
                        continue;
                    };
                    match sk {
                        path_segment::Kind::MoveTo(m) => {
                            validate_proto_point(m.to.as_option(), &ctx, errors);
                        }
                        path_segment::Kind::LineTo(l) => {
                            validate_proto_point(l.to.as_option(), &ctx, errors);
                        }
                        path_segment::Kind::CubicTo(c) => {
                            validate_proto_point(c.c1.as_option(), &ctx, errors);
                            validate_proto_point(c.c2.as_option(), &ctx, errors);
                            validate_proto_point(c.to.as_option(), &ctx, errors);
                        }
                        path_segment::Kind::QuadTo(q) => {
                            validate_proto_point(q.c.as_option(), &ctx, errors);
                            validate_proto_point(q.to.as_option(), &ctx, errors);
                        }
                        path_segment::Kind::ArcTo(a) => {
                            if !a.rx.is_finite() || a.rx <= 0.0 || !a.ry.is_finite() || a.ry <= 0.0
                            {
                                errors.push(SymbolError::new(format!(
                                    "{ctx} arc radii must be finite and positive, got ({}, {})",
                                    a.rx, a.ry
                                )));
                            }
                            if !a.x_rotation.is_finite() {
                                errors.push(SymbolError::new(format!(
                                    "{ctx} arc x_rotation must be finite"
                                )));
                            }
                            validate_proto_point(a.to.as_option(), &ctx, errors);
                        }
                        path_segment::Kind::Close(_) => {}
                    }
                }
            }
            shape::Kind::Line(line) => {
                let ctx = format!("symbol shape #{idx} line");
                validate_proto_point(line.from.as_option(), &ctx, errors);
                validate_proto_point(line.to.as_option(), &ctx, errors);
            }
            shape::Kind::Polyline(poly) => {
                if poly.points.len() < 2 {
                    errors.push(SymbolError::new(format!(
                        "symbol shape #{idx} polyline needs at least 2 points, got {}",
                        poly.points.len()
                    )));
                }
                for (pi, p) in poly.points.iter().enumerate() {
                    if !p.x.is_finite() || !p.y.is_finite() {
                        errors.push(SymbolError::new(format!(
                            "symbol shape #{idx} polyline point #{pi} is non-finite"
                        )));
                    }
                }
            }
            shape::Kind::Polygon(poly) => {
                if poly.points.len() < 3 {
                    errors.push(SymbolError::new(format!(
                        "symbol shape #{idx} polygon needs at least 3 points, got {}",
                        poly.points.len()
                    )));
                }
                for (pi, p) in poly.points.iter().enumerate() {
                    if !p.x.is_finite() || !p.y.is_finite() {
                        errors.push(SymbolError::new(format!(
                            "symbol shape #{idx} polygon point #{pi} is non-finite"
                        )));
                    }
                }
            }
            shape::Kind::Rect(rect) => {
                if !rect.x.is_finite()
                    || !rect.y.is_finite()
                    || !rect.width.is_finite()
                    || !rect.height.is_finite()
                    || !rect.rx.is_finite()
                    || !rect.ry.is_finite()
                {
                    errors.push(SymbolError::new(format!(
                        "symbol shape #{idx} rect has non-finite coordinate or dimension"
                    )));
                } else {
                    if rect.width <= 0.0 || rect.height <= 0.0 {
                        errors.push(SymbolError::new(format!(
                            "symbol shape #{idx} rect width and height must be positive, got ({}, {})",
                            rect.width, rect.height
                        )));
                    }
                    if rect.rx < 0.0 || rect.ry < 0.0 {
                        errors.push(SymbolError::new(format!(
                            "symbol shape #{idx} rect rx and ry must not be negative, got ({}, {})",
                            rect.rx, rect.ry
                        )));
                    }
                    if !(rect.x + rect.width).is_finite() || !(rect.y + rect.height).is_finite() {
                        errors.push(SymbolError::new(format!(
                            "symbol shape #{idx} rect far corner overflows to non-finite coordinate"
                        )));
                    }
                }
            }
            shape::Kind::Circle(c) => {
                if !c.cx.is_finite() || !c.cy.is_finite() || !c.r.is_finite() {
                    errors.push(SymbolError::new(format!(
                        "symbol shape #{idx} circle has non-finite coordinate or radius"
                    )));
                } else if c.r <= 0.0 {
                    errors.push(SymbolError::new(format!(
                        "symbol shape #{idx} circle radius must be positive, got {}",
                        c.r
                    )));
                } else if !(c.cx + c.r).is_finite()
                    || !(c.cx - c.r).is_finite()
                    || !(c.cy + c.r).is_finite()
                    || !(c.cy - c.r).is_finite()
                {
                    errors.push(SymbolError::new(format!(
                        "symbol shape #{idx} circle extents overflow to non-finite coordinate"
                    )));
                }
            }
            shape::Kind::Ellipse(e) => {
                if !e.cx.is_finite() || !e.cy.is_finite() || !e.rx.is_finite() || !e.ry.is_finite()
                {
                    errors.push(SymbolError::new(format!(
                        "symbol shape #{idx} ellipse has non-finite coordinate or radius"
                    )));
                } else if e.rx <= 0.0 || e.ry <= 0.0 {
                    errors.push(SymbolError::new(format!(
                        "symbol shape #{idx} ellipse radii must be positive, got ({}, {})",
                        e.rx, e.ry
                    )));
                } else if !(e.cx + e.rx).is_finite()
                    || !(e.cx - e.rx).is_finite()
                    || !(e.cy + e.ry).is_finite()
                    || !(e.cy - e.ry).is_finite()
                {
                    errors.push(SymbolError::new(format!(
                        "symbol shape #{idx} ellipse extents overflow to non-finite coordinate"
                    )));
                }
            }
        }
    }
}

/// Returns true if `ch` is permitted in XML 1.0 character data (matching
/// `schematic_svg`'s XML validation so no validated symbol can fail to render).
pub(crate) fn is_valid_xml_char(ch: char) -> bool {
    let code = ch as u32;
    matches!(
        code,
        0x09 | 0x0A | 0x0D | 0x20..=0xD7FF | 0xE000..=0xFFFD | 0x10000..=0x10_FFFF
    )
}

fn validate_symbol_texts(texts: &[proto::SymbolText], errors: &mut Vec<SymbolError>) {
    for (idx, t) in texts.iter().enumerate() {
        if !ALLOWED_CLASSES.contains(&t.css_class.as_str()) {
            errors.push(SymbolError::new(format!(
                "symbol text #{idx} has invalid css_class `{}`",
                t.css_class
            )));
        }
        if !t.x.is_finite() || !t.y.is_finite() {
            errors.push(SymbolError::new(format!(
                "symbol text #{idx} has non-finite coordinates ({}, {})",
                t.x, t.y
            )));
        }
        if t.anchor
            .as_known()
            .and_then(TextAnchor::from_proto)
            .is_none()
        {
            errors.push(SymbolError::new(format!(
                "symbol text #{idx} has unspecified or invalid text anchor"
            )));
        }
        if t.text.trim().is_empty() {
            errors.push(SymbolError::new(format!(
                "symbol text #{idx} must not be empty"
            )));
        }
        if let Some(ch) = t.text.chars().find(|&c| !is_valid_xml_char(c)) {
            errors.push(SymbolError::new(format!(
                "symbol text #{idx} contains invalid XML 1.0 character U+{:04X}",
                ch as u32
            )));
        }
    }
}

/// Whether `p` lies on the axis-aligned segment `(start, end]` (excluding
/// `start`, including `end`).
fn on_open_start_segment(p: GridPoint, start: GridPoint, end: GridPoint) -> bool {
    if p == start {
        return false;
    }
    if start.x == end.x {
        p.x == start.x && p.y >= start.y.min(end.y) && p.y <= start.y.max(end.y)
    } else if start.y == end.y {
        p.y == start.y && p.x >= start.x.min(end.x) && p.x <= start.x.max(end.x)
    } else {
        false
    }
}

/// Half-extent (in grid steps) of the drawn artwork facing `text_room` for
/// built-in 2-terminal passive and ideal-source symbols whose integer box is
/// `(-1, -2)..(1, 2)` and whose `text_room` is `(1, -2)..(5, 2)` with no side
/// pin on the box edge.
///
/// Returns `None` for all other symbols (3-terminal PDK resistors with an
/// explicit `body` pin, MOSFETs, BJTs, and block instances), keeping their
/// box-edge text placement unchanged.
pub fn passive_text_artwork_extent(symbol_id: &str) -> Option<f64> {
    match symbol_id {
        "device:resistor_2t" | "device:ideal_resistor" => Some(0.45),
        "device:capacitor" => Some(0.75),
        "device:diode" => Some(0.60),
        "device:inductor" => Some(0.30),
        "device:vsource" | "device:isource" => Some(0.85),
        _ => None,
    }
}

/// Canonical `symbol_id` for a built-in device symbol.
pub const fn device_symbol_id(kind: DeviceKind) -> &'static str {
    match kind {
        DeviceKind::Nmos => "device:nmos",
        DeviceKind::Pmos => "device:pmos",
        DeviceKind::Npn => "device:npn",
        DeviceKind::Pnp => "device:pnp",
        DeviceKind::Resistor => "device:resistor",
        DeviceKind::Capacitor => "device:capacitor",
        DeviceKind::Diode => "device:diode",
        DeviceKind::Vsource => "device:vsource",
        DeviceKind::Isource => "device:isource",
        DeviceKind::Inductor => "device:inductor",
        DeviceKind::IdealResistor => "device:ideal_resistor",
        DeviceKind::Switch => "device:switch",
        DeviceKind::Vcvs => "device:vcvs",
        DeviceKind::Vccs => "device:vccs",
    }
}

/// Canonical `symbol_id` for a built-in port flag symbol.
pub const fn flag_symbol_id(direction: PortDirection) -> &'static str {
    match direction {
        PortDirection::Input => "flag:input",
        PortDirection::Output => "flag:output",
        PortDirection::Inout => "flag:inout",
    }
}

/// Returns the built-in Ledare symbol for a device kind.
pub fn device_symbol(kind: DeviceKind) -> proto::Symbol {
    match kind {
        DeviceKind::Nmos => nmos_symbol(),
        DeviceKind::Pmos => pmos_symbol(),
        DeviceKind::Npn => npn_symbol(),
        DeviceKind::Pnp => pnp_symbol(),
        DeviceKind::Resistor => resistor_symbol(),
        DeviceKind::Capacitor => capacitor_symbol(),
        DeviceKind::Diode => diode_symbol(),
        DeviceKind::Vsource => vsource_symbol(),
        DeviceKind::Isource => isource_symbol(),
        DeviceKind::Inductor => inductor_symbol(),
        DeviceKind::IdealResistor => ideal_resistor_symbol(),
        DeviceKind::Switch => switch_symbol(),
        DeviceKind::Vcvs => vcvs_symbol(),
        DeviceKind::Vccs => vccs_symbol(),
    }
}

/// Canonical `symbol_id` for a built-in implicit-bulk/body symbol
/// (`device:nmos_3t`, `device:pmos_3t`, `device:resistor_2t`), or `None` for
/// device kinds without an implicit bulk/body form.
pub const fn implicit_bulk_symbol_id(kind: DeviceKind) -> Option<&'static str> {
    match kind {
        DeviceKind::Nmos => Some("device:nmos_3t"),
        DeviceKind::Pmos => Some("device:pmos_3t"),
        DeviceKind::Resistor => Some("device:resistor_2t"),
        DeviceKind::Npn
        | DeviceKind::Pnp
        | DeviceKind::Capacitor
        | DeviceKind::Diode
        | DeviceKind::Vsource
        | DeviceKind::Isource
        | DeviceKind::Inductor
        | DeviceKind::IdealResistor
        | DeviceKind::Switch
        | DeviceKind::Vcvs
        | DeviceKind::Vccs => None,
    }
}

/// Returns the built-in implicit-bulk/body symbol for `kind`, or `None` for
/// device kinds without an implicit bulk/body form.
pub fn implicit_bulk_symbol(kind: DeviceKind) -> Option<proto::Symbol> {
    match kind {
        DeviceKind::Nmos => Some(nmos_implicit_bulk_symbol()),
        DeviceKind::Pmos => Some(pmos_implicit_bulk_symbol()),
        DeviceKind::Resistor => Some(resistor_implicit_body_symbol()),
        DeviceKind::Npn
        | DeviceKind::Pnp
        | DeviceKind::Capacitor
        | DeviceKind::Diode
        | DeviceKind::Vsource
        | DeviceKind::Isource
        | DeviceKind::Inductor
        | DeviceKind::IdealResistor
        | DeviceKind::Switch
        | DeviceKind::Vcvs
        | DeviceKind::Vccs => None,
    }
}

/// Built-in 4-terminal NMOS symbol: `d(0,-2)` up, `g(-2,0)` left, `s(0,2)`
/// down, `b(1,0)` right, box `(-2,-2)..(1,2)`, text room `(1,-2)..(5,2)`.
///
/// Uses boxy proportions (equal-length gate and channel bars shifted left to
/// give generous horizontal drain/source arms flush to the bar endpoints) and
/// a centered bold outward source arrow on the lower arm.
pub fn nmos_symbol() -> proto::Symbol {
    drawn_with_text_room(
        GridPoint::new(-2, -2),
        GridPoint::new(1, 2),
        GridBox::new(1, -2, 1 + DEVICE_TEXT_ROOM_WIDTH, 2),
        &[
            SymbolPinSpec::new("d", GridPoint::new(0, -2), "up"),
            SymbolPinSpec::new("g", GridPoint::new(-2, 0), "left"),
            SymbolPinSpec::new("s", GridPoint::new(0, 2), "down"),
            SymbolPinSpec::new("b", GridPoint::new(1, 0), "right"),
        ],
        r#"
            <line x1="-2" y1="0" x2="-1.45" y2="0" class="pin"/>
            <line x1="-1.45" y1="-0.85" x2="-1.45" y2="0.85" class="outline"/>
            <line x1="-1.1" y1="-0.85" x2="-1.1" y2="0.85" class="outline"/>
            <path d="M0 -2 V-0.85 H-1.1" class="pin"/>
            <path d="M0 2 V0.85 H-1.1" class="pin"/>
            <line x1="-1.1" y1="0" x2="1" y2="0" class="pin"/>
            <polygon points="-0.24,0.85 -0.86,0.6 -0.86,1.1" class="fill"/>
        "#,
        None,
    )
    .expect("built-in nmos symbol is valid")
}

/// Built-in 3-terminal implicit-bulk NMOS symbol (`device:nmos_3t`): identical
/// artwork to [`nmos_symbol`] without the horizontal bulk pin line, compact
/// box `(-2,-2)..(0,2)`, and compact text room `(0,-2)..(3,2)`.
///
/// Retains pin `b` at `(0, 0)` pointing right so connectivity, tooltips, and
/// interactive hit targets preserve the bulk net.
pub fn nmos_implicit_bulk_symbol() -> proto::Symbol {
    drawn_with_text_room(
        GridPoint::new(-2, -2),
        GridPoint::new(0, 2),
        GridBox::new(0, -2, IMPLICIT_BULK_TEXT_ROOM_WIDTH, 2),
        &[
            SymbolPinSpec::new("d", GridPoint::new(0, -2), "up"),
            SymbolPinSpec::new("g", GridPoint::new(-2, 0), "left"),
            SymbolPinSpec::new("s", GridPoint::new(0, 2), "down"),
            SymbolPinSpec::new("b", GridPoint::new(0, 0), "right"),
        ],
        r#"
            <line x1="-2" y1="0" x2="-1.45" y2="0" class="pin"/>
            <line x1="-1.45" y1="-0.85" x2="-1.45" y2="0.85" class="outline"/>
            <line x1="-1.1" y1="-0.85" x2="-1.1" y2="0.85" class="outline"/>
            <path d="M0 -2 V-0.85 H-1.1" class="pin"/>
            <path d="M0 2 V0.85 H-1.1" class="pin"/>
            <polygon points="-0.24,0.85 -0.86,0.6 -0.86,1.1" class="fill"/>
        "#,
        None,
    )
    .expect("built-in implicit-bulk nmos symbol is valid")
}

/// Built-in 4-terminal PMOS symbol: `s(0,-2)` up, `g(-2,0)` left, `d(0,2)`
/// down, `b(1,0)` right, box `(-2,-2)..(1,2)`, text room `(1,-2)..(5,2)`.
///
/// Uses boxy proportions (equal-length gate and channel bars shifted left to
/// give generous horizontal source/drain arms flush to the bar endpoints) and
/// a centered bold inward source arrow on the upper arm.
pub fn pmos_symbol() -> proto::Symbol {
    drawn_with_text_room(
        GridPoint::new(-2, -2),
        GridPoint::new(1, 2),
        GridBox::new(1, -2, 1 + DEVICE_TEXT_ROOM_WIDTH, 2),
        &[
            SymbolPinSpec::new("s", GridPoint::new(0, -2), "up"),
            SymbolPinSpec::new("g", GridPoint::new(-2, 0), "left"),
            SymbolPinSpec::new("d", GridPoint::new(0, 2), "down"),
            SymbolPinSpec::new("b", GridPoint::new(1, 0), "right"),
        ],
        r#"
            <line x1="-2" y1="0" x2="-1.45" y2="0" class="pin"/>
            <line x1="-1.45" y1="-0.85" x2="-1.45" y2="0.85" class="outline"/>
            <line x1="-1.1" y1="-0.85" x2="-1.1" y2="0.85" class="outline"/>
            <path d="M0 -2 V-0.85 H-1.1" class="pin"/>
            <path d="M0 2 V0.85 H-1.1" class="pin"/>
            <line x1="-1.1" y1="0" x2="1" y2="0" class="pin"/>
            <polygon points="-0.86,-0.85 -0.24,-1.1 -0.24,-0.6" class="fill"/>
        "#,
        None,
    )
    .expect("built-in pmos symbol is valid")
}

/// Built-in 3-terminal implicit-bulk PMOS symbol (`device:pmos_3t`): identical
/// artwork to [`pmos_symbol`] without the horizontal bulk pin line, compact
/// box `(-2,-2)..(0,2)`, and compact text room `(0,-2)..(3,2)`.
///
/// Retains pin `b` at `(0, 0)` pointing right so connectivity, tooltips, and
/// interactive hit targets preserve the bulk net.
pub fn pmos_implicit_bulk_symbol() -> proto::Symbol {
    drawn_with_text_room(
        GridPoint::new(-2, -2),
        GridPoint::new(0, 2),
        GridBox::new(0, -2, IMPLICIT_BULK_TEXT_ROOM_WIDTH, 2),
        &[
            SymbolPinSpec::new("s", GridPoint::new(0, -2), "up"),
            SymbolPinSpec::new("g", GridPoint::new(-2, 0), "left"),
            SymbolPinSpec::new("d", GridPoint::new(0, 2), "down"),
            SymbolPinSpec::new("b", GridPoint::new(0, 0), "right"),
        ],
        r#"
            <line x1="-2" y1="0" x2="-1.45" y2="0" class="pin"/>
            <line x1="-1.45" y1="-0.85" x2="-1.45" y2="0.85" class="outline"/>
            <line x1="-1.1" y1="-0.85" x2="-1.1" y2="0.85" class="outline"/>
            <path d="M0 -2 V-0.85 H-1.1" class="pin"/>
            <path d="M0 2 V0.85 H-1.1" class="pin"/>
            <polygon points="-0.86,-0.85 -0.24,-1.1 -0.24,-0.6" class="fill"/>
        "#,
        None,
    )
    .expect("built-in implicit-bulk pmos symbol is valid")
}

/// Built-in 3-terminal NPN BJT symbol: `c(0,-2)` up, `b(-2,0)` left,
/// `e(0,2)` down, box `(-2,-2)..(1,2)`, text room `(1,-2)..(5,2)`.
///
/// Matches MOSFET column alignment and boxy width (circle-free analog IC
/// style), with a bold outward emitter arrow (`0.62 × 0.50`, matching the
/// MOSFET source arrow) positioned along the lower diagonal with balanced
/// clearance from both the base bar and emitter elbow.
pub fn npn_symbol() -> proto::Symbol {
    drawn_with_text_room(
        GridPoint::new(-2, -2),
        GridPoint::new(1, 2),
        GridBox::new(1, -2, 1 + DEVICE_TEXT_ROOM_WIDTH, 2),
        &[
            SymbolPinSpec::new("c", GridPoint::new(0, -2), "up"),
            SymbolPinSpec::new("b", GridPoint::new(-2, 0), "left"),
            SymbolPinSpec::new("e", GridPoint::new(0, 2), "down"),
        ],
        r#"
            <line x1="-2" y1="0" x2="-1.1" y2="0" class="pin"/>
            <line x1="-1.1" y1="-0.9" x2="-1.1" y2="0.9" class="outline"/>
            <path d="M0 -2 V-1 L-1.1 -0.4" class="pin"/>
            <path d="M0 2 V1 L-1.1 0.4" class="pin"/>
            <polygon points="-0.208,0.887 -0.872,0.809 -0.632,0.37" class="fill"/>
        "#,
        None,
    )
    .expect("built-in npn symbol is valid")
}

/// Built-in 3-terminal PNP BJT symbol: `e(0,-2)` up, `b(-2,0)` left,
/// `c(0,2)` down, box `(-2,-2)..(1,2)`, text room `(1,-2)..(5,2)`.
///
/// Matches MOSFET column alignment and boxy width (circle-free analog IC
/// style), with a bold inward emitter arrow (`0.62 × 0.50`, matching the
/// MOSFET source arrow) positioned along the upper diagonal with balanced
/// clearance from both the base bar and emitter elbow.
pub fn pnp_symbol() -> proto::Symbol {
    drawn_with_text_room(
        GridPoint::new(-2, -2),
        GridPoint::new(1, 2),
        GridBox::new(1, -2, 1 + DEVICE_TEXT_ROOM_WIDTH, 2),
        &[
            SymbolPinSpec::new("e", GridPoint::new(0, -2), "up"),
            SymbolPinSpec::new("b", GridPoint::new(-2, 0), "left"),
            SymbolPinSpec::new("c", GridPoint::new(0, 2), "down"),
        ],
        r#"
            <line x1="-2" y1="0" x2="-1.1" y2="0" class="pin"/>
            <line x1="-1.1" y1="-0.9" x2="-1.1" y2="0.9" class="outline"/>
            <path d="M0 -2 V-1 L-1.1 -0.4" class="pin"/>
            <path d="M0 2 V1 L-1.1 0.4" class="pin"/>
            <polygon points="-0.822,-0.552 -0.398,-1.068 -0.158,-0.629" class="fill"/>
        "#,
        None,
    )
    .expect("built-in pnp symbol is valid")
}

/// Built-in 3-terminal PDK resistor symbol: `a(0,-2)` up, `b(0,2)` down,
/// `body(1,0)` right, box `(-1,-2)..(1,2)`, text room `(1,-2)..(5,2)`.
pub fn resistor_symbol() -> proto::Symbol {
    drawn_with_text_room(
        GridPoint::new(-1, -2),
        GridPoint::new(1, 2),
        GridBox::new(1, -2, 1 + DEVICE_TEXT_ROOM_WIDTH, 2),
        &[
            SymbolPinSpec::new("a", GridPoint::new(0, -2), "up"),
            SymbolPinSpec::new("b", GridPoint::new(0, 2), "down"),
            SymbolPinSpec::new("body", GridPoint::new(1, 0), "right"),
        ],
        r#"
            <line x1="0" y1="-2" x2="0" y2="-1.2" class="pin"/>
            <polyline points="0,-1.2 0.45,-1 -0.45,-0.6 0.45,-0.2 -0.45,0.2 0.45,0.6 -0.45,1 0,1.2" class="outline"/>
            <line x1="0" y1="1.2" x2="0" y2="2" class="pin"/>
            <polygon points="0.46,0 0.72,-0.15 0.72,0.15" class="fill"/>
            <line x1="0.7" y1="0" x2="1" y2="0" class="pin"/>
        "#,
        None,
    )
    .expect("built-in resistor symbol is valid")
}

/// Built-in 2-terminal implicit-body PDK resistor symbol (`device:resistor_2t`):
/// identical zigzag geometry to [`resistor_symbol`] without the body arrow and
/// stub, keeping `body` at `(0, 0)` in the pin table so electrical connectivity
/// and interactive SVG pin tooltips preserve `body` and its net.
pub fn resistor_implicit_body_symbol() -> proto::Symbol {
    drawn_with_text_room(
        GridPoint::new(-1, -2),
        GridPoint::new(1, 2),
        GridBox::new(1, -2, 1 + DEVICE_TEXT_ROOM_WIDTH, 2),
        &[
            SymbolPinSpec::new("a", GridPoint::new(0, -2), "up"),
            SymbolPinSpec::new("b", GridPoint::new(0, 2), "down"),
            SymbolPinSpec::new("body", GridPoint::new(0, 0), "right"),
        ],
        r#"
            <line x1="0" y1="-2" x2="0" y2="-1.2" class="pin"/>
            <polyline points="0,-1.2 0.45,-1 -0.45,-0.6 0.45,-0.2 -0.45,0.2 0.45,0.6 -0.45,1 0,1.2" class="outline"/>
            <line x1="0" y1="1.2" x2="0" y2="2" class="pin"/>
        "#,
        None,
    )
    .expect("built-in implicit-body resistor symbol is valid")
}

/// Built-in 2-terminal capacitor symbol: `a(0,-2)` up, `b(0,2)` down,
/// box `(-1,-2)..(1,2)`, text room `(1,-2)..(5,2)`.
pub fn capacitor_symbol() -> proto::Symbol {
    drawn_with_text_room(
        GridPoint::new(-1, -2),
        GridPoint::new(1, 2),
        GridBox::new(1, -2, 1 + DEVICE_TEXT_ROOM_WIDTH, 2),
        &[
            SymbolPinSpec::new("a", GridPoint::new(0, -2), "up"),
            SymbolPinSpec::new("b", GridPoint::new(0, 2), "down"),
        ],
        r#"
            <line x1="0" y1="-2" x2="0" y2="-0.25" class="pin"/>
            <line x1="-0.75" y1="-0.25" x2="0.75" y2="-0.25" class="outline"/>
            <line x1="-0.75" y1="0.25" x2="0.75" y2="0.25" class="outline"/>
            <line x1="0" y1="0.25" x2="0" y2="2" class="pin"/>
        "#,
        None,
    )
    .expect("built-in capacitor symbol is valid")
}

/// Built-in 2-terminal diode symbol (conducting downward): `a(0,-2)` up,
/// `c(0,2)` down, box `(-1,-2)..(1,2)`, text room `(1,-2)..(5,2)`.
pub fn diode_symbol() -> proto::Symbol {
    drawn_with_text_room(
        GridPoint::new(-1, -2),
        GridPoint::new(1, 2),
        GridBox::new(1, -2, 1 + DEVICE_TEXT_ROOM_WIDTH, 2),
        &[
            SymbolPinSpec::new("a", GridPoint::new(0, -2), "up"),
            SymbolPinSpec::new("c", GridPoint::new(0, 2), "down"),
        ],
        r#"
            <line x1="0" y1="-2" x2="0" y2="-0.6" class="pin"/>
            <polygon points="-0.6,-0.6 0.6,-0.6 0,0.5" class="outline"/>
            <line x1="-0.6" y1="0.5" x2="0.6" y2="0.5" class="outline"/>
            <line x1="0" y1="0.5" x2="0" y2="2" class="pin"/>
        "#,
        None,
    )
    .expect("built-in diode symbol is valid")
}

/// Built-in ideal voltage source symbol: `p(0,-2)` up (`+`), `n(0,2)` down
/// (`-`), box `(-1,-2)..(1,2)`, text room `(1,-2)..(5,2)`.
///
/// Uses upright `<text>` marks for `+` and `−` so polarity stays horizontal
/// and legible when the source is rotated 90° or 270°.
pub fn vsource_symbol() -> proto::Symbol {
    drawn_with_text_room(
        GridPoint::new(-1, -2),
        GridPoint::new(1, 2),
        GridBox::new(1, -2, 1 + DEVICE_TEXT_ROOM_WIDTH, 2),
        &[
            SymbolPinSpec::new("p", GridPoint::new(0, -2), "up"),
            SymbolPinSpec::new("n", GridPoint::new(0, 2), "down"),
        ],
        r#"
            <line x1="0" y1="-2" x2="0" y2="-0.85" class="pin"/>
            <circle cx="0" cy="0" r="0.85" class="outline"/>
            <line x1="0" y1="0.85" x2="0" y2="2" class="pin"/>
            <text x="0" y="-0.38" text-anchor="middle" class="mark">+</text>
            <text x="0" y="0.38" text-anchor="middle" class="mark">−</text>
        "#,
        None,
    )
    .expect("built-in vsource symbol is valid")
}

/// Built-in ideal current source symbol: `p(0,-2)` up, `n(0,2)` down (SPICE
/// current flows downward `p -> n`), box `(-1,-2)..(1,2)`, text room
/// `(1,-2)..(5,2)`.
pub fn isource_symbol() -> proto::Symbol {
    drawn_with_text_room(
        GridPoint::new(-1, -2),
        GridPoint::new(1, 2),
        GridBox::new(1, -2, 1 + DEVICE_TEXT_ROOM_WIDTH, 2),
        &[
            SymbolPinSpec::new("p", GridPoint::new(0, -2), "up"),
            SymbolPinSpec::new("n", GridPoint::new(0, 2), "down"),
        ],
        r#"
            <line x1="0" y1="-2" x2="0" y2="-0.85" class="pin"/>
            <circle cx="0" cy="0" r="0.85" class="outline"/>
            <line x1="0" y1="0.85" x2="0" y2="2" class="pin"/>
            <line x1="0" y1="-0.5" x2="0" y2="0.32" class="pin"/>
            <polygon points="0,0.52 -0.17,0.22 0.17,0.22" class="fill"/>
        "#,
        None,
    )
    .expect("built-in isource symbol is valid")
}

/// Built-in 2-terminal ideal inductor symbol: `a(0,-2)` up, `b(0,2)` down,
/// box `(-1,-2)..(1,2)`, text room `(1,-2)..(5,2)`.
pub fn inductor_symbol() -> proto::Symbol {
    drawn_with_text_room(
        GridPoint::new(-1, -2),
        GridPoint::new(1, 2),
        GridBox::new(1, -2, 1 + DEVICE_TEXT_ROOM_WIDTH, 2),
        &[
            SymbolPinSpec::new("a", GridPoint::new(0, -2), "up"),
            SymbolPinSpec::new("b", GridPoint::new(0, 2), "down"),
        ],
        r#"
            <line x1="0" y1="-2" x2="0" y2="-1.2" class="pin"/>
            <path d="M0 -1.2 A0.3 0.3 0 0 1 0 -0.6 A0.3 0.3 0 0 1 0 0 A0.3 0.3 0 0 1 0 0.6 A0.3 0.3 0 0 1 0 1.2" class="outline"/>
            <line x1="0" y1="1.2" x2="0" y2="2" class="pin"/>
        "#,
        None,
    )
    .expect("built-in inductor symbol is valid")
}

/// Built-in 2-terminal ideal resistor symbol (no body pin): `a(0,-2)` up,
/// `b(0,2)` down, box `(-1,-2)..(1,2)`, text room `(1,-2)..(5,2)`.
pub fn ideal_resistor_symbol() -> proto::Symbol {
    drawn_with_text_room(
        GridPoint::new(-1, -2),
        GridPoint::new(1, 2),
        GridBox::new(1, -2, 1 + DEVICE_TEXT_ROOM_WIDTH, 2),
        &[
            SymbolPinSpec::new("a", GridPoint::new(0, -2), "up"),
            SymbolPinSpec::new("b", GridPoint::new(0, 2), "down"),
        ],
        r#"
            <line x1="0" y1="-2" x2="0" y2="-1.2" class="pin"/>
            <polyline points="0,-1.2 0.45,-1 -0.45,-0.6 0.45,-0.2 -0.45,0.2 0.45,0.6 -0.45,1 0,1.2" class="outline"/>
            <line x1="0" y1="1.2" x2="0" y2="2" class="pin"/>
        "#,
        None,
    )
    .expect("built-in ideal resistor symbol is valid")
}

/// The pins of a controlled element's control, `cp` `(-2, -1)` and `cn`
/// `(-2, 1)`, both left, after its other two pins.
fn control_pins(first: &str, second: &str) -> [SymbolPinSpec; 4] {
    [
        SymbolPinSpec::new(first, GridPoint::new(0, -2), "up"),
        SymbolPinSpec::new(second, GridPoint::new(0, 2), "down"),
        SymbolPinSpec::new("cp", GridPoint::new(-2, -1), "left"),
        SymbolPinSpec::new("cn", GridPoint::new(-2, 1), "left"),
    ]
}

/// A controlled element's control: its pins' stubs, from the box's left
/// edge to `x = -1.3`, and their signs between them, `+` under `cp`'s and
/// `−` over `cn`'s, stacked as an amplifier's inputs are, each an upright
/// mark, as a voltage source's signs are, so that the control's polarity
/// reads in every orientation.
const CONTROL: &str = r#"
    <line x1="-2" y1="-1" x2="-1.3" y2="-1" class="pin"/>
    <line x1="-2" y1="1" x2="-1.3" y2="1" class="pin"/>
    <text x="-1.6" y="-0.42" text-anchor="middle" class="mark">+</text>
    <text x="-1.6" y="0.42" text-anchor="middle" class="mark">−</text>
"#;

/// Built-in ideal voltage-controlled switch symbol: its contact `a(0,-2)` up
/// and `b(0,2)` down, as a resistor's ends, and its control `cp(-2,-1)` and
/// `cn(-2,1)` left, signed `+` and `−` between them; box `(-2,-2)..(1,2)`,
/// text room `(1,-2)..(5,2)`, as a MOSFET's, whose gate stands where its
/// control does.
///
/// Draws an open contact: a blade hinged at `b`'s contact point, lifted
/// away from `a`'s toward its control, and a dashed linkage from the
/// control to the blade, as a controlled switch or a relay is drawn.
pub fn switch_symbol() -> proto::Symbol {
    let art = format!(
        r#"
            <line x1="0" y1="-2" x2="0" y2="-0.8" class="pin"/>
            <circle cx="0" cy="-0.8" r="0.12" class="fill"/>
            <line x1="0" y1="0.8" x2="0" y2="2" class="pin"/>
            <circle cx="0" cy="0.8" r="0.12" class="fill"/>
            <line x1="0" y1="0.8" x2="-0.6" y2="-0.65" class="outline"/>
            <line x1="-1.2" y1="0" x2="-1.04" y2="0" class="thin"/>
            <line x1="-0.9" y1="0" x2="-0.74" y2="0" class="thin"/>
            <line x1="-0.6" y1="0" x2="-0.44" y2="0" class="thin"/>
            {CONTROL}
        "#
    );
    drawn_with_text_room(
        GridPoint::new(-2, -2),
        GridPoint::new(1, 2),
        GridBox::new(1, -2, 1 + DEVICE_TEXT_ROOM_WIDTH, 2),
        &control_pins("a", "b"),
        &art,
        None,
    )
    .expect("built-in switch symbol is valid")
}

/// Built-in ideal voltage-controlled voltage source symbol: its output
/// `p(0,-2)` up and `n(0,2)` down, as a voltage source's, and its control
/// `cp(-2,-1)` and `cn(-2,1)` left, signed `+` and `−` between them; box
/// `(-2,-2)..(1,2)`, text room `(1,-2)..(5,2)`.
///
/// Draws a dependent source's diamond with its output's upright `+` and
/// `−` inside, as [`vsource_symbol`]'s circle holds them.
pub fn vcvs_symbol() -> proto::Symbol {
    let art = format!(
        r#"
            <line x1="0" y1="-2" x2="0" y2="-1" class="pin"/>
            <polygon points="0,-1 1,0 0,1 -1,0" class="outline"/>
            <line x1="0" y1="1" x2="0" y2="2" class="pin"/>
            <text x="0" y="-0.42" text-anchor="middle" class="mark">+</text>
            <text x="0" y="0.42" text-anchor="middle" class="mark">−</text>
            {CONTROL}
        "#
    );
    drawn_with_text_room(
        GridPoint::new(-2, -2),
        GridPoint::new(1, 2),
        GridBox::new(1, -2, 1 + DEVICE_TEXT_ROOM_WIDTH, 2),
        &control_pins("p", "n"),
        &art,
        None,
    )
    .expect("built-in vcvs symbol is valid")
}

/// Built-in ideal voltage-controlled current source symbol: its output
/// `p(0,-2)` up and `n(0,2)` down, its current flowing `p -> n` as a current
/// source's, and its control `cp(-2,-1)` and `cn(-2,1)` left, signed `+` and
/// `−` between them; box `(-2,-2)..(1,2)`, text room `(1,-2)..(5,2)`.
///
/// Draws a dependent source's diamond with [`isource_symbol`]'s arrow
/// inside, pointing `p -> n`.
pub fn vccs_symbol() -> proto::Symbol {
    let art = format!(
        r#"
            <line x1="0" y1="-2" x2="0" y2="-1" class="pin"/>
            <polygon points="0,-1 1,0 0,1 -1,0" class="outline"/>
            <line x1="0" y1="1" x2="0" y2="2" class="pin"/>
            <line x1="0" y1="-0.55" x2="0" y2="0.3" class="pin"/>
            <polygon points="0,0.55 -0.17,0.25 0.17,0.25" class="fill"/>
            {CONTROL}
        "#
    );
    drawn_with_text_room(
        GridPoint::new(-2, -2),
        GridPoint::new(1, 2),
        GridBox::new(1, -2, 1 + DEVICE_TEXT_ROOM_WIDTH, 2),
        &control_pins("p", "n"),
        &art,
        None,
    )
    .expect("built-in vccs symbol is valid")
}

/// Built-in port flag symbol in base orientation: attachment point at `(0, 0)`,
/// flag body extending right into `(0, -1)..(2, 1)`.
///
/// - `Input`: pointed tip at `(0, 0)` pointing into the circuit.
/// - `Output`: pointed tip at `(1.8, 0)` pointing out of the circuit.
/// - `Inout`: pointed at both ends.
pub fn flag_symbol(direction: PortDirection) -> proto::Symbol {
    let art = match direction {
        PortDirection::Input => {
            r#"<polygon points="0,0 0.5,-0.45 1.8,-0.45 1.8,0.45 0.5,0.45" class="outline"/>"#
        }
        PortDirection::Output => {
            r#"<polygon points="0,-0.45 1.3,-0.45 1.8,0 1.3,0.45 0,0.45" class="outline"/>"#
        }
        PortDirection::Inout => {
            r#"<polygon points="0,0 0.45,-0.45 1.35,-0.45 1.8,0 1.35,0.45 0.45,0.45" class="outline"/>"#
        }
    };
    drawn_with_text_room(
        GridPoint::new(0, -1),
        GridPoint::new(2, 1),
        GridBox::new(0, -1, 2, 1),
        &[SymbolPinSpec::new("p", GridPoint::new(0, 0), "left")],
        art,
        None,
    )
    .expect("built-in port flag symbol is valid")
}

#[cfg(test)]
#[path = "symbols_tests.rs"]
mod tests;
