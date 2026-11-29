// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Outline symbols (`box`, `triangle`, `trapezoid`) and the default port-based
//! box symbol (proposals/done/schematic_geometry.md, "Symbols").

use std::collections::{BTreeMap, BTreeSet};

use buffa::{EnumValue, MessageField};
use symbol_rust_proto::ledare::schematic::{self as proto, shape};

use crate::coords::{Direction, GridBox, GridPoint, Point, TextAnchor, clean_zero};
use crate::input::{PortDirection, PortRole};
use crate::svg::parse_art;
use crate::symbols::{INSTANCE_TEXT_ROOM_HEIGHT, SymbolError, validate_symbol};

/// The three built-in block symbol outlines.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum OutlineKind {
    /// Rectangle filling the symbol's box.
    #[default]
    Box,
    /// Amplifier triangle: flat side 1 step inside left edge, tip 1 step
    /// inside right edge.
    Triangle,
    /// Multiplexer / converter trapezoid: long flat side 1 step inside left
    /// edge, shorter flat side 1 step inside right edge.
    Trapezoid,
}

/// Port interface description used to validate an outline or build a default
/// box symbol.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortSpec {
    /// Port name.
    pub name: String,
    /// Signal direction (`Input`, `Output`, `Inout`).
    pub direction: PortDirection,
    /// Port role (`Signal`, `Supply`, `Ground`, `Bias`, `Clock`).
    pub role: PortRole,
}

impl PortSpec {
    /// Convenience constructor for a [`PortSpec`].
    pub fn new(name: impl Into<String>, direction: PortDirection, role: PortRole) -> Self {
        Self {
            name: name.into(),
            direction,
            role,
        }
    }
}

/// Specification of an outline symbol (`box`, `triangle` or `trapezoid`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OutlineSpec {
    /// Which outline shape to draw.
    pub kind: OutlineKind,
    /// Ports on the left side from top to bottom (`None` leaves an empty slot).
    pub left: Vec<Option<String>>,
    /// Ports on the right side from top to bottom (`None` leaves an empty slot).
    pub right: Vec<Option<String>>,
    /// Ports on the top side from left to right (`None` leaves an empty slot).
    pub top: Vec<Option<String>>,
    /// Ports on the bottom side from left to right (`None` leaves an empty slot).
    pub bottom: Vec<Option<String>>,
    /// Optional explicit `(width, height)` in grid steps; must be even and at
    /// least the minimum required by the side lists.
    pub size: Option<(i32, i32)>,
    /// Optional display-name overrides per port (`""` suppresses the label).
    pub names: BTreeMap<String, String>,
    /// Optional bold interior block label (e.g. `"BUF"`, `"MUX"`, `"A"`),
    /// centered inside the outline body.
    pub label: Option<String>,
    /// Optional SVG artwork overlay placed relative to the outline's center.
    pub art: Option<String>,
}

/// Builds the default `box` symbol from a block's ports:
/// `inp`, `clock` and `bias` on the left; `out` and `inout` on the right;
/// `supply` on top; `ground` on bottom, each in port declaration order.
pub fn default_box(ports: &[PortSpec]) -> Result<proto::Symbol, Vec<SymbolError>> {
    let mut spec = OutlineSpec {
        kind: OutlineKind::Box,
        ..Default::default()
    };
    for port in ports {
        let entry = Some(port.name.clone());
        match port.role {
            PortRole::Supply => spec.top.push(entry),
            PortRole::Ground => spec.bottom.push(entry),
            PortRole::Clock | PortRole::Bias => spec.left.push(entry),
            PortRole::Signal => match port.direction {
                PortDirection::Input => spec.left.push(entry),
                PortDirection::Output | PortDirection::Inout => spec.right.push(entry),
            },
        }
    }
    build_outline(&spec, ports)
}

/// Builds and validates an outline symbol (`box`, `triangle`, or `trapezoid`)
/// against the block's declared `ports`.
pub fn build_outline(
    spec: &OutlineSpec,
    ports: &[PortSpec],
) -> Result<proto::Symbol, Vec<SymbolError>> {
    let mut errors = Vec::new();
    let port_names: Vec<&str> = ports.iter().map(|p| p.name.as_str()).collect();
    let port_set: BTreeSet<&str> = port_names.iter().copied().collect();

    // Check `names` overrides refer only to declared ports.
    for (name, display) in &spec.names {
        if !port_set.contains(name.as_str()) {
            errors.push(SymbolError::new(format!(
                "outline `names` entry `{name}` is not a port of the block"
            )));
        }
        if let Some(ch) = display
            .chars()
            .find(|&c| c.is_control() || !crate::symbols::is_valid_xml_char(c))
        {
            if ch.is_control() {
                errors.push(SymbolError::new(format!(
                    "outline `names` display text for `{name}` must not contain control characters"
                )));
            } else {
                errors.push(SymbolError::new(format!(
                    "outline `names` display text for `{name}` contains character U+{:04X}, which \
                     is invalid in XML 1.0",
                    ch as u32
                )));
            }
        }
    }

    // Check side lists for duplicate, unknown, or missing ports.
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for slot in spec
        .left
        .iter()
        .chain(&spec.right)
        .chain(&spec.top)
        .chain(&spec.bottom)
    {
        let Some(name) = slot.as_deref() else {
            continue;
        };
        if !port_set.contains(name) {
            errors.push(SymbolError::new(format!(
                "outline names `{name}`, which is not a port of the block"
            )));
        }
        if !seen.insert(name) {
            errors.push(SymbolError::new(format!(
                "outline names port `{name}` more than once"
            )));
        }
    }
    for &port in &port_names {
        if !seen.contains(port) {
            errors.push(SymbolError::new(format!(
                "outline is missing port `{port}`"
            )));
        }
    }

    // Compute minimum box size in i64: 2n + 2 per side, at least 4, even both ways.
    let tb_slots = spec.top.len().max(spec.bottom.len()) as i64;
    let lr_slots = spec.left.len().max(spec.right.len()) as i64;
    let min_w_i64 = (2 * tb_slots + 2).max(4);
    let min_h_i64 = (2 * lr_slots + 2).max(4);
    let max_even_dim = i64::from(i32::MAX - 1);
    if min_w_i64 > max_even_dim || min_h_i64 > max_even_dim {
        errors.push(SymbolError::new(
            "outline has too many pins to fit within i32 grid dimensions",
        ));
    }

    let left_pins = side_positions(&spec.left);
    let right_pins = side_positions(&spec.right);
    let top_pins = side_positions(&spec.top);
    let bottom_pins = side_positions(&spec.bottom);

    let (w, h) = if min_w_i64 <= max_even_dim && min_h_i64 <= max_even_dim {
        let min_w = min_w_i64 as i32;
        let min_h = min_h_i64 as i32;

        match spec.size {
            None => (min_w, min_h),
            Some((sw, sh)) => {
                if sw <= 0 || sh <= 0 || sw % 2 != 0 || sh % 2 != 0 {
                    errors.push(SymbolError::new(format!(
                        "outline size ({sw}, {sh}) must be positive and even both ways"
                    )));
                }
                if sw < min_w || sh < min_h {
                    errors.push(SymbolError::new(format!(
                        "outline size ({sw}, {sh}) is smaller than the minimum ({min_w}, {min_h}) needed for its pins"
                    )));
                }
                (sw.max(min_w), sh.max(min_h))
            }
        }
    } else {
        (4, 4)
    };

    // Validate optional interior block label.
    if let Some(label) = &spec.label {
        if label.trim().is_empty() {
            errors.push(SymbolError::new(
                "outline `label` must not be empty or blank",
            ));
        } else if let Some(ch) = label
            .chars()
            .find(|&c| c.is_control() || !crate::symbols::is_valid_xml_char(c))
        {
            if ch.is_control() {
                errors.push(SymbolError::new(
                    "outline `label` must not contain control characters",
                ));
            } else {
                errors.push(SymbolError::new(format!(
                    "outline `label` contains character U+{:04X}, which is invalid in XML 1.0",
                    ch as u32
                )));
            }
        }
    }

    // Parse optional artwork overlay.
    let parsed_art = match &spec.art {
        Some(art) => match parse_art(art) {
            Ok(p) => p,
            Err(err) => {
                errors.push(SymbolError::new(err.message));
                Default::default()
            }
        },
        None => Default::default(),
    };

    if !errors.is_empty() {
        return Err(errors);
    }

    let hw = w / 2;
    let hh = h / 2;
    let Some(text_room_min_y) = (-hh).checked_sub(INSTANCE_TEXT_ROOM_HEIGHT) else {
        return Err(vec![SymbolError::new(
            "outline height overflows grid coordinates for text_room",
        )]);
    };
    let hw_f = f64::from(hw);
    let hh_f = f64::from(hh);

    let grid_box = GridBox::new(-hw, -hh, hw, hh);
    let text_room = GridBox::new(-hw, text_room_min_y, hw, -hh);

    let mut shapes = Vec::new();
    let mut pins = Vec::new();

    // Pre-compute geometry parameters for triangle and trapezoid.
    let x_left = -hw_f + 1.0;
    let x_right = hw_f - 1.0;
    let max_right_abs_y = right_pins
        .iter()
        .map(|&(_, pos)| f64::from(pos.abs()))
        .fold(0.0_f64, f64::max);
    let trap_short_hh = (hh_f * 0.5).max(max_right_abs_y + 0.5).min(hh_f - 0.5);

    // Emit the outline body shape first.
    match spec.kind {
        OutlineKind::Box => {
            shapes.push(proto::Shape {
                css_class: "outline".to_string(),
                kind: Some(shape::Kind::Rect(Box::new(proto::Rect {
                    x: clean_zero(-hw_f),
                    y: clean_zero(-hh_f),
                    width: f64::from(w),
                    height: f64::from(h),
                    rx: 0.0,
                    ry: 0.0,
                    ..Default::default()
                }))),
                ..Default::default()
            });
        }
        OutlineKind::Triangle => {
            shapes.push(proto::Shape {
                css_class: "outline".to_string(),
                kind: Some(shape::Kind::Polygon(Box::new(proto::Polygon {
                    points: vec![
                        Point::new(x_left, -hh_f).to_proto(),
                        Point::new(x_left, hh_f).to_proto(),
                        Point::new(x_right, 0.0).to_proto(),
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            });
        }
        OutlineKind::Trapezoid => {
            shapes.push(proto::Shape {
                css_class: "outline".to_string(),
                kind: Some(shape::Kind::Polygon(Box::new(proto::Polygon {
                    points: vec![
                        Point::new(x_left, -hh_f).to_proto(),
                        Point::new(x_right, -trap_short_hh).to_proto(),
                        Point::new(x_right, trap_short_hh).to_proto(),
                        Point::new(x_left, hh_f).to_proto(),
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            });
        }
    }

    let make_label = |port_name: &str| -> (bool, String) {
        match spec.names.get(port_name) {
            Some(override_text) if override_text.is_empty() => (false, String::new()),
            Some(override_text) => (true, override_text.clone()),
            None => (true, port_name.to_string()),
        }
    };

    // Left pins: (-hw, py), pointing Left.
    for &(name, py) in &left_pins {
        let py_f = f64::from(py);
        let (has_label, label) = make_label(name);
        let (label_at, label_anchor) = match spec.kind {
            OutlineKind::Box => (Point::new(-hw_f + 0.35, py_f), TextAnchor::Start),
            OutlineKind::Triangle | OutlineKind::Trapezoid => {
                shapes.push(pin_stub(Point::new(-hw_f, py_f), Point::new(x_left, py_f)));
                (Point::new(x_left + 0.35, py_f), TextAnchor::Start)
            }
        };
        pins.push(make_symbol_pin(
            name,
            GridPoint::new(-hw, py),
            Direction::Left,
            has_label,
            label,
            label_at,
            label_anchor,
        ));
    }

    // For a triangle outline, check whether any right pin's straight horizontal
    // stub would cross or touch a top/bottom pin's vertical stub. Keeping the
    // exact same box and pin coordinates as a box/trapezoid outline (so
    // switching outline kind never moves a parent's wires), any colliding right
    // pin routes cleanly as a planar L-stub inside the open strip
    // `(max_tb_x, x_right)`.
    let max_top_x = top_pins.iter().map(|&(_, x)| f64::from(x)).reduce(f64::max);
    let max_bot_x = bottom_pins
        .iter()
        .map(|&(_, x)| f64::from(x))
        .reduce(f64::max);
    let tri_right_bends = if spec.kind == OutlineKind::Triangle {
        triangle_right_stub_bends(&right_pins, x_left, x_right, hh_f, max_top_x, max_bot_x)
    } else {
        BTreeMap::new()
    };

    // Right pins: (hw, py), pointing Right.
    for &(name, py) in &right_pins {
        let py_f = f64::from(py);
        let (has_label, label) = make_label(name);
        let (label_at, label_anchor) = match spec.kind {
            OutlineKind::Box => (Point::new(hw_f - 0.35, py_f), TextAnchor::End),
            OutlineKind::Triangle => {
                if let Some(&(x_bend, y_edge)) = tri_right_bends.get(&py) {
                    shapes.push(pin_stub_polyline(&[
                        Point::new(hw_f, py_f),
                        Point::new(x_bend, py_f),
                        Point::new(x_bend, y_edge),
                    ]));
                } else {
                    let t = py_f.abs() / hh_f;
                    let x_edge = x_right - t * (x_right - x_left);
                    shapes.push(pin_stub(Point::new(hw_f, py_f), Point::new(x_edge, py_f)));
                }
                (Point::new(hw_f - 0.25, py_f - 0.35), TextAnchor::End)
            }
            OutlineKind::Trapezoid => {
                shapes.push(pin_stub(Point::new(hw_f, py_f), Point::new(x_right, py_f)));
                (Point::new(x_right - 0.35, py_f), TextAnchor::End)
            }
        };
        pins.push(make_symbol_pin(
            name,
            GridPoint::new(hw, py),
            Direction::Right,
            has_label,
            label,
            label_at,
            label_anchor,
        ));
    }

    // Top pins: (px, -hh), pointing Up.
    for &(name, px) in &top_pins {
        let px_f = f64::from(px);
        let (has_label, label) = make_label(name);
        let (label_at, label_anchor) = match spec.kind {
            OutlineKind::Box => (Point::new(px_f, -hh_f + 0.55), TextAnchor::Middle),
            OutlineKind::Triangle => {
                let u = (px_f - x_left) / (x_right - x_left);
                let y_edge = -hh_f * (1.0 - u);
                shapes.push(pin_stub(Point::new(px_f, -hh_f), Point::new(px_f, y_edge)));
                (Point::new(px_f + 0.25, -hh_f + 0.45), TextAnchor::Start)
            }
            OutlineKind::Trapezoid => {
                let u = (px_f - x_left) / (x_right - x_left);
                let y_edge = -hh_f + u * (hh_f - trap_short_hh);
                shapes.push(pin_stub(Point::new(px_f, -hh_f), Point::new(px_f, y_edge)));
                (Point::new(px_f, y_edge + 0.48), TextAnchor::Middle)
            }
        };
        pins.push(make_symbol_pin(
            name,
            GridPoint::new(px, -hh),
            Direction::Up,
            has_label,
            label,
            label_at,
            label_anchor,
        ));
    }

    // Bottom pins: (px, hh), pointing Down.
    for &(name, px) in &bottom_pins {
        let px_f = f64::from(px);
        let (has_label, label) = make_label(name);
        let (label_at, label_anchor) = match spec.kind {
            OutlineKind::Box => (Point::new(px_f, hh_f - 0.55), TextAnchor::Middle),
            OutlineKind::Triangle => {
                let u = (px_f - x_left) / (x_right - x_left);
                let y_edge = hh_f * (1.0 - u);
                shapes.push(pin_stub(Point::new(px_f, hh_f), Point::new(px_f, y_edge)));
                (Point::new(px_f + 0.25, hh_f - 0.45), TextAnchor::Start)
            }
            OutlineKind::Trapezoid => {
                let u = (px_f - x_left) / (x_right - x_left);
                let y_edge = hh_f - u * (hh_f - trap_short_hh);
                shapes.push(pin_stub(Point::new(px_f, hh_f), Point::new(px_f, y_edge)));
                (Point::new(px_f, y_edge - 0.48), TextAnchor::Middle)
            }
        };
        pins.push(make_symbol_pin(
            name,
            GridPoint::new(px, hh),
            Direction::Down,
            has_label,
            label,
            label_at,
            label_anchor,
        ));
    }

    // Order pins in the block's declared port order for determinism.
    let port_rank: BTreeMap<&str, usize> = port_names
        .iter()
        .enumerate()
        .map(|(i, &name)| (name, i))
        .collect();
    pins.sort_by_key(|pin| {
        port_rank
            .get(pin.name.as_str())
            .copied()
            .unwrap_or(usize::MAX)
    });

    // Append optional artwork overlay on top of the outline.
    shapes.extend(parsed_art.shapes);

    let mut texts = Vec::new();
    if let Some(label) = &spec.label {
        let label_x = match spec.kind {
            OutlineKind::Box | OutlineKind::Trapezoid => 0.0,
            OutlineKind::Triangle => clean_zero(-(hw_f - 1.0) * 0.2),
        };
        texts.push(proto::SymbolText {
            x: label_x,
            y: 0.0,
            anchor: EnumValue::from(TextAnchor::Middle.to_proto()),
            text: label.clone(),
            css_class: "label".to_string(),
            ..Default::default()
        });
    }
    texts.extend(parsed_art.texts);

    let symbol = proto::Symbol {
        r#box: MessageField::some(grid_box.to_proto()),
        text_room: MessageField::some(text_room.to_proto()),
        pins,
        shapes,
        texts,
        ..Default::default()
    };

    validate_symbol(&symbol, Some(&port_names))?;
    Ok(symbol)
}

/// Computes planar L-stub bend points `(x_bend, y_edge)` for any triangle right
/// pin whose straight horizontal stub to the slanted edge would cross or touch
/// a top or bottom pin's vertical stub.
///
/// Because every top/bottom pin satisfies `x <= hw - 2` while the triangle's
/// tip stands at `x_right = hw - 1`, the open strip `(max_tb_x, x_right)` is
/// always at least one grid step wide. Ordering colliding right pins in each
/// half from innermost (smallest `|y|`) to outermost and assigning decreasing
/// `x_bend` values inside `(max_tb_x, x_right)` guarantees every bend sits
/// strictly outside the triangle and no two stubs cross or touch.
fn triangle_right_stub_bends(
    right_pins: &[(&str, i32)],
    x_left: f64,
    x_right: f64,
    hh_f: f64,
    max_top_x: Option<f64>,
    max_bot_x: Option<f64>,
) -> BTreeMap<i32, (f64, f64)> {
    let mut bends = BTreeMap::new();
    let span_x = x_right - x_left;

    for (is_top, max_tb_x) in [(true, max_top_x), (false, max_bot_x)] {
        let Some(strip_lo) = max_tb_x else {
            continue;
        };
        let mut colliding: Vec<i32> = Vec::new();
        let mut strip_hi = x_right;
        for &(_, py) in right_pins {
            if (is_top && py >= 0) || (!is_top && py <= 0) {
                continue;
            }
            let x_edge = x_right - (f64::from(py).abs() / hh_f) * span_x;
            if x_edge <= strip_lo + 1e-6 {
                colliding.push(py);
            } else {
                // Any straight horizontal stub in this half runs from `x_edge`
                // to `hw`; cap the bend strip left of the leftmost straight
                // attachment so bent stubs never cross straight right stubs.
                strip_hi = strip_hi.min(x_edge);
            }
        }
        // Innermost first (smallest |py|) gets the rightmost x_bend so outer
        // pins drop cleanly to the left of inner pins without crossing.
        colliding.sort_by_key(|py| py.abs());
        let k = colliding.len();
        for (j, py) in colliding.into_iter().enumerate() {
            let x_bend = strip_hi - (strip_hi - strip_lo) * ((j + 1) as f64) / ((k + 1) as f64);
            let u = (x_bend - x_left) / span_x;
            let y_edge = if is_top {
                -hh_f * (1.0 - u)
            } else {
                hh_f * (1.0 - u)
            };
            bends.insert(py, (x_bend, y_edge));
        }
    }

    bends
}

/// Computes centered 2-step-apart coordinates `-(n - 1) + 2*i` for non-empty
/// slots in a side list.
fn side_positions(side: &[Option<String>]) -> Vec<(&str, i32)> {
    let n = side.len() as i64;
    side.iter()
        .enumerate()
        .filter_map(|(i, slot)| {
            let name = slot.as_deref()?;
            let coord = -(n - 1) + 2 * (i as i64);
            let coord32 = i32::try_from(coord).ok()?;
            Some((name, coord32))
        })
        .collect()
}

fn pin_stub(from: Point, to: Point) -> proto::Shape {
    proto::Shape {
        css_class: "pin".to_string(),
        kind: Some(shape::Kind::Line(Box::new(proto::Line {
            from: MessageField::some(from.to_proto()),
            to: MessageField::some(to.to_proto()),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn pin_stub_polyline(points: &[Point]) -> proto::Shape {
    proto::Shape {
        css_class: "pin".to_string(),
        kind: Some(shape::Kind::Polyline(Box::new(proto::Polyline {
            points: points.iter().map(|p| p.to_proto()).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn make_symbol_pin(
    name: &str,
    at: GridPoint,
    direction: Direction,
    has_label: bool,
    label: String,
    label_at: Point,
    label_anchor: TextAnchor,
) -> proto::SymbolPin {
    proto::SymbolPin {
        name: name.to_string(),
        at: MessageField::some(at.to_proto()),
        direction: EnumValue::from(direction.to_proto()),
        label,
        has_label,
        label_at: if has_label {
            MessageField::some(label_at.to_proto())
        } else {
            MessageField::none()
        },
        label_anchor: if has_label {
            EnumValue::from(label_anchor.to_proto())
        } else {
            EnumValue::from(proto::TextAnchor::TEXT_ANCHOR_UNSPECIFIED)
        },
        ..Default::default()
    }
}
