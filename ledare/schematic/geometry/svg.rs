// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Checked SVG artwork subset parser using `roxmltree`
//! (proposals/done/schematic_geometry.md, "Symbols").
//!
//! Artwork is a bare run of SVG shape and `<text>` elements with no `<svg>`
//! root, no inline styles, no colors/strokes/fills/fonts, no `transform`, no
//! `id`, no links, no scripts, no XML declarations/DOCTYPE/PIs/comments.
//! Styling is exclusively through a curated allowlist of semantic `class`
//! values ([`ALLOWED_CLASSES`]).
//!
//! # Deliberate subset restrictions (stricter than full SVG 1.1)
//!
//! - Allowed elements: `path`, `line`, `polyline`, `polygon`, `rect`,
//!   `circle`, `ellipse`, and `text` (no `<g>`, `<defs>`, `<use>`, `<tspan>`,
//!   etc.).
//! - `<path>` commands: `M/m`, `L/l`, `H/h`, `V/v`, `C/c`, `Q/q`, `A/a`, and
//!   `Z/z` only (no smooth `S/s` or `T/t` shorthand). Every path must start
//!   with `M` or `m`.
//! - Positive dimensions and radii: `<rect>` requires `width > 0` and
//!   `height > 0` (`rx >= 0`, `ry >= 0`); `<circle>` requires `r > 0`;
//!   `<ellipse>` requires `rx > 0` and `ry > 0`; and `<path>` arc commands
//!   `A/a` require strictly positive radii `rx > 0` and `ry > 0` (unlike full
//!   SVG, which falls back to a straight line on zero radius and takes absolute
//!   values of negative radii).
//! - Finite coordinates and extents: every parsed number and every derived
//!   coordinate (relative path additions, `<rect>` far corners `x + width` /
//!   `y + height`, and `<circle>`/`<ellipse>` extents `cx ± r`, `cy ± r`,
//!   `cx ± rx`, `cy ± ry`) must remain a finite `f64`.

use std::fmt;

use buffa::{EnumValue, MessageField};
use roxmltree::{Document, Node, NodeType};
use symbol_rust_proto::ledare::schematic::{self as proto, path_segment, shape};

use crate::coords::{Point, TextAnchor, clean_zero};

/// Curated allowlist of `class` values permitted on symbol artwork elements:
///
/// - `outline`: primary symbol body stroke
/// - `fill`: filled mark or arrowhead
/// - `thin`: secondary/lighter stroke
/// - `pin`: lead/stub line reaching a pin coordinate
/// - `mark`: semantic mark (inversion bubble, clock wedge, `+`/`-`)
/// - `label`: text label on a symbol
pub const ALLOWED_CLASSES: [&str; 6] = ["outline", "fill", "thin", "pin", "mark", "label"];

/// Parsed symbol artwork: geometric shapes and upright text annotations.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParsedArt {
    /// Vector primitives in document order.
    pub shapes: Vec<proto::Shape>,
    /// Upright text elements in document order.
    pub texts: Vec<proto::SymbolText>,
}

/// An error reported when symbol artwork violates the SVG subset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtError {
    /// Human-readable reason naming the offending element, attribute or syntax.
    pub message: String,
}

impl ArtError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for ArtError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ArtError {}

const ROOT_TAG: &str = "__ledare_art_root__";

/// Parses symbol artwork in Ledare's SVG subset into typed shapes and texts.
pub fn parse_art(art: &str) -> Result<ParsedArt, ArtError> {
    let trimmed = art.trim();
    if trimmed.is_empty() {
        return Ok(ParsedArt::default());
    }
    if trimmed.starts_with("<?") {
        return Err(ArtError::new(
            "artwork must be a bare run of shape elements with no XML declaration or processing instruction",
        ));
    }
    if trimmed.starts_with("<!DOCTYPE") || trimmed.starts_with("<!doctype") {
        return Err(ArtError::new(
            "artwork must not contain a DOCTYPE declaration",
        ));
    }
    // Reject any attempt to close the synthetic wrapper tag.
    if art.contains(ROOT_TAG) {
        return Err(ArtError::new("artwork contains reserved internal tag name"));
    }

    let wrapped = format!("<{ROOT_TAG}>{art}</{ROOT_TAG}>");
    let doc = Document::parse(&wrapped)
        .map_err(|err| ArtError::new(format!("invalid artwork XML: {err}")))?;
    let root = doc.root_element();

    let mut out = ParsedArt::default();
    for child in root.children() {
        match child.node_type() {
            NodeType::Element => parse_element(child, &mut out)?,
            NodeType::Text => {
                if let Some(text) = child.text()
                    && !text.trim().is_empty()
                {
                    return Err(ArtError::new(format!(
                        "unexpected text `{}` outside a `<text>` element in artwork",
                        text.trim()
                    )));
                }
            }
            NodeType::Comment => {
                return Err(ArtError::new(
                    "XML comments are not allowed in symbol artwork",
                ));
            }
            NodeType::PI => {
                return Err(ArtError::new(
                    "XML processing instructions are not allowed in symbol artwork",
                ));
            }
            NodeType::Root => {}
        }
    }
    Ok(out)
}

fn parse_element(node: Node<'_, '_>, out: &mut ParsedArt) -> Result<(), ArtError> {
    if node.tag_name().namespace().is_some() {
        return Err(ArtError::new(format!(
            "namespaced element `{}` is not allowed in symbol artwork",
            node.tag_name().name()
        )));
    }
    if node.namespaces().len() > 0 {
        return Err(ArtError::new(
            "XML namespace declarations (`xmlns`) are not allowed in symbol artwork",
        ));
    }

    let tag = node.tag_name().name();
    match tag {
        "svg" => {
            return Err(ArtError::new(
                "artwork must be a bare run of shape elements with no `<svg>` root element",
            ));
        }
        "path" => {
            check_no_children(node, tag)?;
            check_attrs(node, tag, &["d", "class"])?;
            let css_class = parse_class(node, "outline")?;
            let d = required_attr(node, tag, "d")?;
            let segments = parse_path_d(d)?;
            out.shapes.push(proto::Shape {
                css_class,
                kind: Some(shape::Kind::Path(Box::new(proto::Path {
                    segments,
                    ..Default::default()
                }))),
                ..Default::default()
            });
        }
        "line" => {
            check_no_children(node, tag)?;
            check_attrs(node, tag, &["x1", "y1", "x2", "y2", "class"])?;
            let css_class = parse_class(node, "outline")?;
            let x1 = required_num(node, tag, "x1")?;
            let y1 = required_num(node, tag, "y1")?;
            let x2 = required_num(node, tag, "x2")?;
            let y2 = required_num(node, tag, "y2")?;
            out.shapes.push(proto::Shape {
                css_class,
                kind: Some(shape::Kind::Line(Box::new(proto::Line {
                    from: MessageField::some(Point::new(x1, y1).to_proto()),
                    to: MessageField::some(Point::new(x2, y2).to_proto()),
                    ..Default::default()
                }))),
                ..Default::default()
            });
        }
        "polyline" => {
            check_no_children(node, tag)?;
            check_attrs(node, tag, &["points", "class"])?;
            let css_class = parse_class(node, "outline")?;
            let raw = required_attr(node, tag, "points")?;
            let points = parse_points(raw, tag, 2)?;
            out.shapes.push(proto::Shape {
                css_class,
                kind: Some(shape::Kind::Polyline(Box::new(proto::Polyline {
                    points,
                    ..Default::default()
                }))),
                ..Default::default()
            });
        }
        "polygon" => {
            check_no_children(node, tag)?;
            check_attrs(node, tag, &["points", "class"])?;
            let css_class = parse_class(node, "outline")?;
            let raw = required_attr(node, tag, "points")?;
            let points = parse_points(raw, tag, 3)?;
            out.shapes.push(proto::Shape {
                css_class,
                kind: Some(shape::Kind::Polygon(Box::new(proto::Polygon {
                    points,
                    ..Default::default()
                }))),
                ..Default::default()
            });
        }
        "rect" => {
            check_no_children(node, tag)?;
            check_attrs(
                node,
                tag,
                &["x", "y", "width", "height", "rx", "ry", "class"],
            )?;
            let css_class = parse_class(node, "outline")?;
            let x = required_num(node, tag, "x")?;
            let y = required_num(node, tag, "y")?;
            let width = required_positive_num(node, tag, "width")?;
            let height = required_positive_num(node, tag, "height")?;
            let rx_opt = optional_nonneg_num(node, tag, "rx")?;
            let ry_opt = optional_nonneg_num(node, tag, "ry")?;
            let (rx, ry) = match (rx_opt, ry_opt) {
                (Some(rx), Some(ry)) => (rx, ry),
                (Some(r), None) | (None, Some(r)) => (r, r),
                (None, None) => (0.0, 0.0),
            };
            check_finite(x + width, "`<rect>` right edge `x + width`")?;
            check_finite(y + height, "`<rect>` bottom edge `y + height`")?;
            out.shapes.push(proto::Shape {
                css_class,
                kind: Some(shape::Kind::Rect(Box::new(proto::Rect {
                    x: clean_zero(x),
                    y: clean_zero(y),
                    width: clean_zero(width),
                    height: clean_zero(height),
                    rx: clean_zero(rx),
                    ry: clean_zero(ry),
                    ..Default::default()
                }))),
                ..Default::default()
            });
        }
        "circle" => {
            check_no_children(node, tag)?;
            check_attrs(node, tag, &["cx", "cy", "r", "class"])?;
            let css_class = parse_class(node, "outline")?;
            let cx = required_num(node, tag, "cx")?;
            let cy = required_num(node, tag, "cy")?;
            let r = required_positive_num(node, tag, "r")?;
            check_finite(cx + r, "`<circle>` right extent `cx + r`")?;
            check_finite(cx - r, "`<circle>` left extent `cx - r`")?;
            check_finite(cy + r, "`<circle>` bottom extent `cy + r`")?;
            check_finite(cy - r, "`<circle>` top extent `cy - r`")?;
            out.shapes.push(proto::Shape {
                css_class,
                kind: Some(shape::Kind::Circle(Box::new(proto::Circle {
                    cx: clean_zero(cx),
                    cy: clean_zero(cy),
                    r: clean_zero(r),
                    ..Default::default()
                }))),
                ..Default::default()
            });
        }
        "ellipse" => {
            check_no_children(node, tag)?;
            check_attrs(node, tag, &["cx", "cy", "rx", "ry", "class"])?;
            let css_class = parse_class(node, "outline")?;
            let cx = required_num(node, tag, "cx")?;
            let cy = required_num(node, tag, "cy")?;
            let rx = required_positive_num(node, tag, "rx")?;
            let ry = required_positive_num(node, tag, "ry")?;
            check_finite(cx + rx, "`<ellipse>` right extent `cx + rx`")?;
            check_finite(cx - rx, "`<ellipse>` left extent `cx - rx`")?;
            check_finite(cy + ry, "`<ellipse>` bottom extent `cy + ry`")?;
            check_finite(cy - ry, "`<ellipse>` top extent `cy - ry`")?;
            out.shapes.push(proto::Shape {
                css_class,
                kind: Some(shape::Kind::Ellipse(Box::new(proto::Ellipse {
                    cx: clean_zero(cx),
                    cy: clean_zero(cy),
                    rx: clean_zero(rx),
                    ry: clean_zero(ry),
                    ..Default::default()
                }))),
                ..Default::default()
            });
        }
        "text" => {
            check_attrs(node, tag, &["x", "y", "text-anchor", "class"])?;
            let css_class = parse_class(node, "label")?;
            let x = required_num(node, tag, "x")?;
            let y = required_num(node, tag, "y")?;
            let anchor = match node.attribute("text-anchor") {
                Some(raw) => TextAnchor::parse(raw).ok_or_else(|| {
                    ArtError::new(format!(
                        "`<text>` has invalid `text-anchor=\"{raw}\"`: expected `start`, `middle` or `end`"
                    ))
                })?,
                None => TextAnchor::Start,
            };
            let mut content = String::new();
            for child in node.children() {
                match child.node_type() {
                    NodeType::Text => {
                        if let Some(t) = child.text() {
                            content.push_str(t);
                        }
                    }
                    NodeType::Element => {
                        return Err(ArtError::new(format!(
                            "`<text>` must not contain child element `<{}>`",
                            child.tag_name().name()
                        )));
                    }
                    NodeType::Comment => {
                        return Err(ArtError::new(
                            "XML comments are not allowed inside `<text>` in symbol artwork",
                        ));
                    }
                    NodeType::PI => {
                        return Err(ArtError::new(
                            "XML processing instructions are not allowed inside `<text>` in symbol artwork",
                        ));
                    }
                    NodeType::Root => {}
                }
            }
            let text = content.trim().to_string();
            if text.is_empty() {
                return Err(ArtError::new(
                    "`<text>` element in symbol artwork must not be empty",
                ));
            }
            out.texts.push(proto::SymbolText {
                x: clean_zero(x),
                y: clean_zero(y),
                anchor: EnumValue::from(anchor.to_proto()),
                text,
                css_class,
                ..Default::default()
            });
        }
        other => {
            return Err(ArtError::new(format!(
                "element `<{other}>` is not allowed in symbol artwork (allowed: `path`, `line`, `polyline`, `polygon`, `rect`, `circle`, `ellipse`, `text`)"
            )));
        }
    }
    Ok(())
}

fn check_no_children(node: Node<'_, '_>, tag: &str) -> Result<(), ArtError> {
    for child in node.children() {
        match child.node_type() {
            NodeType::Text if child.text().is_none_or(|t| t.trim().is_empty()) => {}
            NodeType::Element => {
                return Err(ArtError::new(format!(
                    "`<{tag}>` must not contain child element `<{}>`",
                    child.tag_name().name()
                )));
            }
            NodeType::Comment => {
                return Err(ArtError::new(format!(
                    "XML comments are not allowed inside `<{tag}>` in symbol artwork"
                )));
            }
            NodeType::PI => {
                return Err(ArtError::new(format!(
                    "XML processing instructions are not allowed inside `<{tag}>` in symbol artwork"
                )));
            }
            NodeType::Text => {
                return Err(ArtError::new(format!(
                    "`<{tag}>` must not contain text content"
                )));
            }
            NodeType::Root => {}
        }
    }
    Ok(())
}

fn check_attrs(node: Node<'_, '_>, tag: &str, allowed: &[&str]) -> Result<(), ArtError> {
    for attr in node.attributes() {
        if attr.namespace().is_some() {
            return Err(ArtError::new(format!(
                "namespaced attribute `{}` is not allowed on `<{tag}>` in symbol artwork",
                attr.name()
            )));
        }
        let name = attr.name();
        if !allowed.contains(&name) {
            return Err(ArtError::new(format!(
                "attribute `{name}` is not allowed on `<{tag}>` in symbol artwork"
            )));
        }
    }
    Ok(())
}

fn parse_class(node: Node<'_, '_>, default: &str) -> Result<String, ArtError> {
    match node.attribute("class") {
        None => Ok(default.to_string()),
        Some(raw) => {
            if ALLOWED_CLASSES.contains(&raw) {
                Ok(raw.to_string())
            } else {
                Err(ArtError::new(format!(
                    "unknown artwork class `{raw}` (allowed: {})",
                    ALLOWED_CLASSES
                        .iter()
                        .map(|c| format!("`{c}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                )))
            }
        }
    }
}

fn required_attr<'a>(node: Node<'a, '_>, tag: &str, attr: &str) -> Result<&'a str, ArtError> {
    node.attribute(attr)
        .ok_or_else(|| ArtError::new(format!("`<{tag}>` is missing required attribute `{attr}`")))
}

fn check_finite(v: f64, context: &str) -> Result<f64, ArtError> {
    if !v.is_finite() {
        return Err(ArtError::new(format!(
            "{context} overflows to a non-finite coordinate"
        )));
    }
    Ok(clean_zero(v))
}

fn parse_finite_f64(raw: &str, context: &str) -> Result<f64, ArtError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ArtError::new(format!(
            "{context} must be a number, got empty string"
        )));
    }
    // Reject non-numeric literals like "NaN", "inf", "infinity".
    if trimmed.eq_ignore_ascii_case("nan")
        || trimmed.eq_ignore_ascii_case("inf")
        || trimmed.eq_ignore_ascii_case("+inf")
        || trimmed.eq_ignore_ascii_case("-inf")
        || trimmed.eq_ignore_ascii_case("infinity")
        || trimmed.eq_ignore_ascii_case("+infinity")
        || trimmed.eq_ignore_ascii_case("-infinity")
    {
        return Err(ArtError::new(format!(
            "{context} must be a finite number, got `{raw}`"
        )));
    }
    let v: f64 = trimmed
        .parse()
        .map_err(|_| ArtError::new(format!("{context} must be a finite number, got `{raw}`")))?;
    if !v.is_finite() {
        return Err(ArtError::new(format!(
            "{context} must be a finite number, got `{raw}`"
        )));
    }
    Ok(clean_zero(v))
}

fn required_num(node: Node<'_, '_>, tag: &str, attr: &str) -> Result<f64, ArtError> {
    let raw = required_attr(node, tag, attr)?;
    parse_finite_f64(raw, &format!("`<{tag}>` attribute `{attr}`"))
}

fn required_positive_num(node: Node<'_, '_>, tag: &str, attr: &str) -> Result<f64, ArtError> {
    let v = required_num(node, tag, attr)?;
    if v <= 0.0 {
        return Err(ArtError::new(format!(
            "`<{tag}>` attribute `{attr}` must be positive, got {v}"
        )));
    }
    Ok(v)
}

fn optional_nonneg_num(node: Node<'_, '_>, tag: &str, attr: &str) -> Result<Option<f64>, ArtError> {
    match node.attribute(attr) {
        None => Ok(None),
        Some(raw) => {
            let v = parse_finite_f64(raw, &format!("`<{tag}>` attribute `{attr}`"))?;
            if v < 0.0 {
                return Err(ArtError::new(format!(
                    "`<{tag}>` attribute `{attr}` must not be negative, got {v}"
                )));
            }
            Ok(Some(v))
        }
    }
}

/// Parses SVG `points` attribute (`x1,y1 x2,y2 ...`) strictly.
fn parse_points(raw: &str, tag: &str, min_points: usize) -> Result<Vec<proto::Point>, ArtError> {
    let mut cursor = NumCursor::new(raw);
    cursor.skip_ws();
    if cursor.is_eof() {
        return Err(ArtError::new(format!(
            "`<{tag}>` attribute `points` must not be empty"
        )));
    }
    let mut coords = Vec::new();
    let mut first = true;
    while !cursor.is_eof() {
        if !first {
            cursor.skip_comma_wsp()?;
            if cursor.is_eof() {
                return Err(ArtError::new(format!(
                    "`<{tag}>` attribute `points` has trailing comma"
                )));
            }
        }
        first = false;
        let num = cursor
            .read_number()
            .map_err(|e| ArtError::new(format!("`<{tag}>` attribute `points`: {e}")))?;
        coords.push(num);
        cursor.skip_ws();
    }
    if coords.len() % 2 != 0 {
        return Err(ArtError::new(format!(
            "`<{tag}>` attribute `points` must have an even number of coordinates, got {}",
            coords.len()
        )));
    }
    let pts: Vec<proto::Point> = coords
        .chunks_exact(2)
        .map(|pair| Point::new(pair[0], pair[1]).to_proto())
        .collect();
    if pts.len() < min_points {
        return Err(ArtError::new(format!(
            "`<{tag}>` needs at least {min_points} points, got {}",
            pts.len()
        )));
    }
    Ok(pts)
}

/// Parses an SVG `path` `d` string supporting `M/m`, `L/l`, `H/h`, `V/v`,
/// `C/c`, `Q/q`, `A/a`, `Z/z`, resolving all relative commands to absolute
/// segments.
fn parse_path_d(d: &str) -> Result<Vec<proto::PathSegment>, ArtError> {
    let mut cursor = NumCursor::new(d);
    cursor.skip_ws();
    if cursor.is_eof() {
        return Err(ArtError::new("`<path>` attribute `d` must not be empty"));
    }

    let mut segments = Vec::new();
    let mut cur = (0.0_f64, 0.0_f64);
    let mut start = (0.0_f64, 0.0_f64);
    let mut first_cmd = true;

    while !cursor.is_eof() {
        let cmd_byte = cursor
            .peek()
            .ok_or_else(|| ArtError::new("unexpected end of `<path>` attribute `d`"))?;
        if !cmd_byte.is_ascii_alphabetic() {
            return Err(ArtError::new(format!(
                "`<path>` attribute `d`: expected command letter, got `{}`",
                cmd_byte as char
            )));
        }
        let cmd = cmd_byte as char;
        cursor.pos += 1;

        if first_cmd && !matches!(cmd, 'M' | 'm') {
            return Err(ArtError::new(format!(
                "`<path>` attribute `d` must start with `M` or `m`, got `{cmd}`"
            )));
        }
        first_cmd = false;

        match cmd {
            'Z' | 'z' => {
                segments.push(proto::PathSegment {
                    kind: Some(path_segment::Kind::Close(Box::default())),
                    ..Default::default()
                });
                cur = start;
                cursor.skip_ws();
            }
            'M' | 'm' => {
                let relative = cmd == 'm';
                let mut is_first_pair = true;
                cursor.skip_ws();
                let mut parsed_any = false;
                while cursor.starts_number() {
                    let x = cursor.read_number()?;
                    cursor.skip_comma_wsp()?;
                    let y = cursor.read_number()?;
                    let (nx, ny) = if relative {
                        (
                            check_finite(cur.0 + x, "`<path>` command `m` x")?,
                            check_finite(cur.1 + y, "`<path>` command `m` y")?,
                        )
                    } else {
                        (clean_zero(x), clean_zero(y))
                    };
                    cur = (nx, ny);
                    if is_first_pair {
                        start = cur;
                        segments.push(proto::PathSegment {
                            kind: Some(path_segment::Kind::MoveTo(Box::new(proto::MoveTo {
                                to: MessageField::some(Point::new(cur.0, cur.1).to_proto()),
                                ..Default::default()
                            }))),
                            ..Default::default()
                        });
                        is_first_pair = false;
                    } else {
                        segments.push(proto::PathSegment {
                            kind: Some(path_segment::Kind::LineTo(Box::new(proto::LineTo {
                                to: MessageField::some(Point::new(cur.0, cur.1).to_proto()),
                                ..Default::default()
                            }))),
                            ..Default::default()
                        });
                    }
                    parsed_any = true;
                    if !cursor.skip_optional_comma_before_more()? {
                        break;
                    }
                }
                if !parsed_any {
                    return Err(ArtError::new(format!(
                        "`<path>` command `{cmd}` requires at least one coordinate pair"
                    )));
                }
            }
            'L' | 'l' => {
                let relative = cmd == 'l';
                cursor.skip_ws();
                let mut parsed_any = false;
                while cursor.starts_number() {
                    let x = cursor.read_number()?;
                    cursor.skip_comma_wsp()?;
                    let y = cursor.read_number()?;
                    cur = if relative {
                        (
                            check_finite(cur.0 + x, "`<path>` command `l` x")?,
                            check_finite(cur.1 + y, "`<path>` command `l` y")?,
                        )
                    } else {
                        (clean_zero(x), clean_zero(y))
                    };
                    segments.push(proto::PathSegment {
                        kind: Some(path_segment::Kind::LineTo(Box::new(proto::LineTo {
                            to: MessageField::some(Point::new(cur.0, cur.1).to_proto()),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    });
                    parsed_any = true;
                    if !cursor.skip_optional_comma_before_more()? {
                        break;
                    }
                }
                if !parsed_any {
                    return Err(ArtError::new(format!(
                        "`<path>` command `{cmd}` requires at least one coordinate pair"
                    )));
                }
            }
            'H' | 'h' => {
                let relative = cmd == 'h';
                cursor.skip_ws();
                let mut parsed_any = false;
                while cursor.starts_number() {
                    let x = cursor.read_number()?;
                    cur.0 = if relative {
                        check_finite(cur.0 + x, "`<path>` command `h` x")?
                    } else {
                        clean_zero(x)
                    };
                    segments.push(proto::PathSegment {
                        kind: Some(path_segment::Kind::LineTo(Box::new(proto::LineTo {
                            to: MessageField::some(Point::new(cur.0, cur.1).to_proto()),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    });
                    parsed_any = true;
                    if !cursor.skip_optional_comma_before_more()? {
                        break;
                    }
                }
                if !parsed_any {
                    return Err(ArtError::new(format!(
                        "`<path>` command `{cmd}` requires at least one coordinate"
                    )));
                }
            }
            'V' | 'v' => {
                let relative = cmd == 'v';
                cursor.skip_ws();
                let mut parsed_any = false;
                while cursor.starts_number() {
                    let y = cursor.read_number()?;
                    cur.1 = if relative {
                        check_finite(cur.1 + y, "`<path>` command `v` y")?
                    } else {
                        clean_zero(y)
                    };
                    segments.push(proto::PathSegment {
                        kind: Some(path_segment::Kind::LineTo(Box::new(proto::LineTo {
                            to: MessageField::some(Point::new(cur.0, cur.1).to_proto()),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    });
                    parsed_any = true;
                    if !cursor.skip_optional_comma_before_more()? {
                        break;
                    }
                }
                if !parsed_any {
                    return Err(ArtError::new(format!(
                        "`<path>` command `{cmd}` requires at least one coordinate"
                    )));
                }
            }
            'C' | 'c' => {
                let relative = cmd == 'c';
                cursor.skip_ws();
                let mut parsed_any = false;
                while cursor.starts_number() {
                    let x1 = cursor.read_number()?;
                    cursor.skip_comma_wsp()?;
                    let y1 = cursor.read_number()?;
                    cursor.skip_comma_wsp()?;
                    let x2 = cursor.read_number()?;
                    cursor.skip_comma_wsp()?;
                    let y2 = cursor.read_number()?;
                    cursor.skip_comma_wsp()?;
                    let x = cursor.read_number()?;
                    cursor.skip_comma_wsp()?;
                    let y = cursor.read_number()?;
                    let (c1, c2, to) = if relative {
                        (
                            Point::new(
                                check_finite(cur.0 + x1, "`<path>` command `c` x1")?,
                                check_finite(cur.1 + y1, "`<path>` command `c` y1")?,
                            ),
                            Point::new(
                                check_finite(cur.0 + x2, "`<path>` command `c` x2")?,
                                check_finite(cur.1 + y2, "`<path>` command `c` y2")?,
                            ),
                            Point::new(
                                check_finite(cur.0 + x, "`<path>` command `c` x")?,
                                check_finite(cur.1 + y, "`<path>` command `c` y")?,
                            ),
                        )
                    } else {
                        (Point::new(x1, y1), Point::new(x2, y2), Point::new(x, y))
                    };
                    cur = (to.x, to.y);
                    segments.push(proto::PathSegment {
                        kind: Some(path_segment::Kind::CubicTo(Box::new(proto::CubicTo {
                            c1: MessageField::some(c1.to_proto()),
                            c2: MessageField::some(c2.to_proto()),
                            to: MessageField::some(to.to_proto()),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    });
                    parsed_any = true;
                    if !cursor.skip_optional_comma_before_more()? {
                        break;
                    }
                }
                if !parsed_any {
                    return Err(ArtError::new(format!(
                        "`<path>` command `{cmd}` requires at least 6 arguments"
                    )));
                }
            }
            'Q' | 'q' => {
                let relative = cmd == 'q';
                cursor.skip_ws();
                let mut parsed_any = false;
                while cursor.starts_number() {
                    let x1 = cursor.read_number()?;
                    cursor.skip_comma_wsp()?;
                    let y1 = cursor.read_number()?;
                    cursor.skip_comma_wsp()?;
                    let x = cursor.read_number()?;
                    cursor.skip_comma_wsp()?;
                    let y = cursor.read_number()?;
                    let (c, to) = if relative {
                        (
                            Point::new(
                                check_finite(cur.0 + x1, "`<path>` command `q` x1")?,
                                check_finite(cur.1 + y1, "`<path>` command `q` y1")?,
                            ),
                            Point::new(
                                check_finite(cur.0 + x, "`<path>` command `q` x")?,
                                check_finite(cur.1 + y, "`<path>` command `q` y")?,
                            ),
                        )
                    } else {
                        (Point::new(x1, y1), Point::new(x, y))
                    };
                    cur = (to.x, to.y);
                    segments.push(proto::PathSegment {
                        kind: Some(path_segment::Kind::QuadTo(Box::new(proto::QuadTo {
                            c: MessageField::some(c.to_proto()),
                            to: MessageField::some(to.to_proto()),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    });
                    parsed_any = true;
                    if !cursor.skip_optional_comma_before_more()? {
                        break;
                    }
                }
                if !parsed_any {
                    return Err(ArtError::new(format!(
                        "`<path>` command `{cmd}` requires at least 4 arguments"
                    )));
                }
            }
            'A' | 'a' => {
                let relative = cmd == 'a';
                cursor.skip_ws();
                let mut parsed_any = false;
                while cursor.starts_number() {
                    let rx = cursor.read_number()?;
                    cursor.skip_comma_wsp()?;
                    let ry = cursor.read_number()?;
                    if rx <= 0.0 || ry <= 0.0 {
                        return Err(ArtError::new(format!(
                            "`<path>` arc command `{cmd}` radii must be positive, got ({rx}, {ry})"
                        )));
                    }
                    cursor.skip_comma_wsp()?;
                    let x_rotation = cursor.read_number()?;
                    cursor.skip_comma_wsp()?;
                    let large_arc = cursor.read_flag()?;
                    cursor.skip_comma_wsp()?;
                    let sweep = cursor.read_flag()?;
                    cursor.skip_comma_wsp()?;
                    let x = cursor.read_number()?;
                    cursor.skip_comma_wsp()?;
                    let y = cursor.read_number()?;
                    let to = if relative {
                        Point::new(
                            check_finite(cur.0 + x, "`<path>` command `a` x")?,
                            check_finite(cur.1 + y, "`<path>` command `a` y")?,
                        )
                    } else {
                        Point::new(x, y)
                    };
                    cur = (to.x, to.y);
                    segments.push(proto::PathSegment {
                        kind: Some(path_segment::Kind::ArcTo(Box::new(proto::ArcTo {
                            rx: clean_zero(rx),
                            ry: clean_zero(ry),
                            x_rotation: clean_zero(x_rotation),
                            large_arc,
                            sweep,
                            to: MessageField::some(to.to_proto()),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    });
                    parsed_any = true;
                    if !cursor.skip_optional_comma_before_more()? {
                        break;
                    }
                }
                if !parsed_any {
                    return Err(ArtError::new(format!(
                        "`<path>` command `{cmd}` requires at least 7 arguments"
                    )));
                }
            }
            other => {
                return Err(ArtError::new(format!(
                    "`<path>` command `{other}` is not allowed in symbol artwork (allowed: M/m, L/l, H/h, V/v, C/c, Q/q, A/a, Z/z)"
                )));
            }
        }
    }

    Ok(segments)
}

/// Cursor over ASCII SVG number/flag lists (`points` and `path d`).
struct NumCursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> NumCursor<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            bytes: s.as_bytes(),
            pos: 0,
        }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    /// Skips optional whitespace, at most one comma, and optional whitespace.
    /// Refuses double commas (`,,`).
    fn skip_comma_wsp(&mut self) -> Result<(), ArtError> {
        self.skip_ws();
        if self.peek() == Some(b',') {
            self.pos += 1;
            self.skip_ws();
            if self.peek() == Some(b',') {
                return Err(ArtError::new("unexpected consecutive commas `,`"));
            }
        }
        Ok(())
    }

    /// After finishing a tuple of command arguments, skips whitespace and an
    /// optional comma; if a comma was present, requires another number to
    /// follow (refusing trailing commas before a command or EOF). Returns
    /// whether another number immediately follows.
    fn skip_optional_comma_before_more(&mut self) -> Result<bool, ArtError> {
        self.skip_ws();
        if self.peek() == Some(b',') {
            self.pos += 1;
            self.skip_ws();
            if !self.starts_number() {
                return Err(ArtError::new(
                    "trailing comma with no following number in `<path>` attribute `d`",
                ));
            }
            return Ok(true);
        }
        Ok(self.starts_number())
    }

    fn starts_number(&self) -> bool {
        matches!(self.peek(), Some(b'0'..=b'9' | b'+' | b'-' | b'.'))
    }

    /// Reads an SVG arc flag (`0` or `1`).
    fn read_flag(&mut self) -> Result<bool, ArtError> {
        match self.peek() {
            Some(b'0') => {
                self.pos += 1;
                Ok(false)
            }
            Some(b'1') => {
                self.pos += 1;
                Ok(true)
            }
            Some(b) => Err(ArtError::new(format!(
                "expected arc flag `0` or `1`, got `{}`",
                b as char
            ))),
            None => Err(ArtError::new(
                "expected arc flag `0` or `1`, got end of path",
            )),
        }
    }

    /// Reads one SVG floating-point number per SVG path number grammar
    /// (`[+-]? (digit+ ('.' digit*)? | '.' digit+) ([eE] [+-]? digit+)?`).
    fn read_number(&mut self) -> Result<f64, ArtError> {
        let start = self.pos;
        if matches!(self.peek(), Some(b'+' | b'-')) {
            self.pos += 1;
        }
        let mut saw_digit = false;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            saw_digit = true;
            self.pos += 1;
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                saw_digit = true;
                self.pos += 1;
            }
        }
        if !saw_digit {
            return Err(ArtError::new("expected number in SVG path/points"));
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            let mut exp_digit = false;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                exp_digit = true;
                self.pos += 1;
            }
            if !exp_digit {
                return Err(ArtError::new("malformed exponent in SVG number"));
            }
        }
        let slice = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| ArtError::new("invalid UTF-8 in SVG number"))?;
        let value: f64 = slice
            .parse()
            .map_err(|_| ArtError::new(format!("invalid SVG number `{slice}`")))?;
        if !value.is_finite() {
            return Err(ArtError::new(format!("non-finite SVG number `{slice}`")));
        }
        Ok(clean_zero(value))
    }
}

#[cfg(test)]
#[path = "svg_tests.rs"]
mod tests;
