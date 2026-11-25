//! The page's data as the script reads it: JSON in the page, which only the
//! page's own script reads, as `JSON.parse` reads it fastest. Arrays, not
//! objects, keep it compact, as the page's size is near its GDS's
//! (docs/proposals/layout_in_rust.md, "One file, no server"):
//!
//! ```text
//! {"unit": µm per database unit, "style": name, "extent": [x0, y0, x1, y1] or null,
//!  "layers": [[layer, datatype, name, fill, frame, visible 1 or 0, stipple,
//!              width, dash, transparent 1 or 0, xfill 1 or 0, group or null,
//!              [source index, ...], stipple offset], ...],
//!  "stipples": [[row, ...], ...], "groups": [name, ...],
//!  "structures": [[name, bounds or null, [layer index, ...], labelled 1 or 0,
//!                  [[layer index, [rectangle, ...], [[x, y, ...], ...],
//!                    [absolute path, ...] where it has one], ...],
//!                  [placement, ...], [[layer index, x, y, text, horizontal, vertical], ...]], ...],
//!  "tops": [structure index, ...]}
//! ```
//!
//! A structure's bounds are `[x0, y0, x1, y1]`, and a fifth number where its
//! paths of absolute width reach past them by as much, in database units
//! that no magnification scales. An absolute path is `[half width, begin,
//! end, x, y, u, v, ...]`: how far it reaches beside its spine and past its
//! ends, then each point of its spine and its outline's offset from it for
//! a half width of 1.
//!
//! A layer is what the view draws and lists, each of the layers and
//! datatypes that the file draws on, which shapes and labels name by their
//! index in that order, or each `.lyp` entry that selects some of them,
//! which it lists as its sources. A layer's stipple is its index in `stipples`, -1 where it draws no fill,
//! or null where it fills in a translucent colour, as a layer that no `.lyp`
//! lists does; its dash, the frame's pixels along the line, `*` drawn and
//! `.` left, or "" for a solid line.
//!
//! A rectangle is four numbers, `dx, dy, width, height`: its least corner
//! less the one of the rectangle before it in its list (the first's, less
//! the origin), so that most numbers are short, as the data sorts each
//! list by its rectangles' least y, then x. On the largest block's GDS,
//! buck_stage on sky130A, that holds its 25,269 rectangles in 60% of the
//! characters that their corners would take. A placement is `[structure, e, f]` where its matrix only moves,
//! `[structure, e, f, a, b, c, d]` otherwise, and, for an array, that
//! followed by `columns, rows, column x, column y, row x, row y`. Its
//! `<` are written `\u003c`, so that no `</script>` can end the element
//! that holds it.

use std::fmt::Write;

use crate::data::{Bounds, Data, Fill, Layer, Placement};
use crate::lyp::Stipple;

/// The data as JSON, with the style's name that the script draws in.
#[must_use]
pub fn json(data: &Data, style: &str) -> String {
    let mut out = String::with_capacity(1 << 16);
    out.push_str("{\"unit\":");
    write_number(&mut out, data.unit);
    out.push_str(",\"style\":");
    write_string(&mut out, style);
    out.push_str(",\"extent\":");
    bounds(&mut out, data.extent);
    out.push_str(",\"layers\":");
    write_layers(&mut out, &data.layers);
    out.push_str(",\"stipples\":");
    write_stipples(&mut out, &data.stipples);
    out.push_str(",\"groups\":");
    write_groups(&mut out, &data.groups);
    out.push_str(",\"structures\":[");
    for (index, structure) in data.structures.iter().enumerate() {
        comma(&mut out, index);
        out.push('[');
        string(&mut out, &structure.name);
        out.push(',');
        bounds(&mut out, structure.bounds);
        if structure.bounds.is_some() && structure.margin > 0.0 {
            out.pop();
            out.push(',');
            number(&mut out, structure.margin);
            out.push(']');
        }
        out.push_str(",[");
        integers(&mut out, structure.layers.iter().copied());
        out.push_str(if structure.labelled { "],1,[" } else { "],0,[" });
        for (index, shapes) in structure.shapes.iter().enumerate() {
            comma(&mut out, index);
            let _ = write!(out, "[{},[", shapes.layer);
            rectangles(&mut out, &shapes.rectangles);
            out.push_str("],[");
            for (index, polygon) in shapes.polygons.iter().enumerate() {
                comma(&mut out, index);
                out.push('[');
                for (index, &(x, y)) in polygon.iter().enumerate() {
                    comma(&mut out, index);
                    number(&mut out, x);
                    out.push(',');
                    number(&mut out, y);
                }
                out.push(']');
            }
            out.push(']');
            if !shapes.absolute.is_empty() {
                out.push_str(",[");
                for (index, path) in shapes.absolute.iter().enumerate() {
                    comma(&mut out, index);
                    out.push('[');
                    for (index, value) in [path.half, path.begin, path.end].into_iter().enumerate()
                    {
                        comma(&mut out, index);
                        number(&mut out, value);
                    }
                    for (&(x, y), &(u, v)) in path.points.iter().zip(&path.offsets) {
                        for value in [x, y, u, v] {
                            out.push(',');
                            number(&mut out, value);
                        }
                    }
                    out.push(']');
                }
                out.push(']');
            }
            out.push(']');
        }
        out.push_str("],[");
        for (index, placement) in structure.references.iter().enumerate() {
            comma(&mut out, index);
            write_placement(&mut out, placement);
        }
        out.push_str("],[");
        for (index, label) in structure.labels.iter().enumerate() {
            comma(&mut out, index);
            let _ = write!(
                out,
                "[{},{},{},",
                label.layer, label.position.0, label.position.1
            );
            string(&mut out, &label.text);
            let _ = write!(out, ",{},{}]", label.horizontal, label.vertical);
        }
        out.push_str("]]");
    }
    out.push_str("],\"tops\":[");
    integers(&mut out, data.tops.iter().copied());
    out.push_str("]}");
    out
}

fn write_placement(out: &mut String, placement: &Placement) {
    let [a, b, c, d, e, f] = placement.matrix;
    let _ = write!(out, "[{},", placement.structure);
    number(out, e);
    out.push(',');
    number(out, f);
    let moves_only = [a, b, c, d] == [1.0, 0.0, 0.0, 1.0];
    if !moves_only || placement.lattice.is_some() {
        for value in [a, b, c, d] {
            out.push(',');
            number(out, value);
        }
    }
    if let Some(lattice) = placement.lattice {
        let _ = write!(out, ",{},{}", lattice.columns, lattice.rows);
        for value in [
            lattice.column_step.0,
            lattice.column_step.1,
            lattice.row_step.0,
            lattice.row_step.1,
        ] {
            out.push(',');
            number(out, value);
        }
    }
    out.push(']');
}

fn rectangles(out: &mut String, rectangles: &[[i32; 4]]) {
    let (mut x, mut y) = (0i64, 0i64);
    for (index, &[x0, y0, x1, y1]) in rectangles.iter().enumerate() {
        comma(out, index);
        let (x0, y0) = (i64::from(x0), i64::from(y0));
        let _ = write!(
            out,
            "{},{},{},{}",
            x0 - x,
            y0 - y,
            i64::from(x1) - x0,
            i64::from(y1) - y0
        );
        (x, y) = (x0, y0);
    }
}

fn comma(out: &mut String, index: usize) {
    if index > 0 {
        out.push(',');
    }
}

fn integers<T: std::fmt::Display>(out: &mut String, values: impl Iterator<Item = T>) {
    for (index, value) in values.enumerate() {
        comma(out, index);
        let _ = write!(out, "{value}");
    }
}

fn bounds(out: &mut String, bounds: Option<Bounds>) {
    match bounds {
        Some(Bounds { x0, y0, x1, y1 }) => {
            out.push('[');
            for (index, value) in [x0, y0, x1, y1].into_iter().enumerate() {
                comma(out, index);
                number(out, value);
            }
            out.push(']');
        }
        None => out.push_str("null"),
    }
}

/// Writes `layers` as the compact JSON array of layer records read by
/// `layout_view.js` and `gds_render.js`.
pub fn write_layers(out: &mut String, layers: &[Layer]) {
    out.push('[');
    for (index, layer) in layers.iter().enumerate() {
        comma(out, index);
        let _ = write!(out, "[{},{},", layer.layer, layer.datatype);
        write_string(out, &layer.name);
        out.push(',');
        write_string(out, &layer.fill);
        out.push(',');
        write_string(out, &layer.frame);
        out.push_str(if layer.visible { ",1," } else { ",0," });
        match layer.stipple {
            Fill::Translucent => out.push_str("null"),
            Fill::Hollow => out.push_str("-1"),
            Fill::Stipple(stipple_index) => {
                let _ = write!(out, "{stipple_index}");
            }
        }
        let _ = write!(out, ",{},", layer.width);
        write_string(out, &layer.dash);
        let _ = write!(
            out,
            ",{},{},",
            u8::from(layer.transparent),
            u8::from(layer.xfill)
        );
        match layer.group {
            Some(group) => {
                let _ = write!(out, "{group},[");
            }
            None => out.push_str("null,["),
        }
        integers(out, layer.sources.iter().copied());
        let _ = write!(out, "],{}]", layer.offset);
    }
    out.push(']');
}

/// Writes `stipples` as the JSON array of string-row bitmaps read by
/// `layout_view.js` and `gds_render.js`.
pub fn write_stipples(out: &mut String, stipples: &[Stipple]) {
    out.push('[');
    for (index, stipple) in stipples.iter().enumerate() {
        comma(out, index);
        out.push('[');
        for (row_index, row) in stipple.rows.iter().enumerate() {
            comma(out, row_index);
            write_string(out, row);
        }
        out.push(']');
    }
    out.push(']');
}

/// Writes `groups` as a JSON array of group names.
pub fn write_groups(out: &mut String, groups: &[String]) {
    out.push('[');
    for (index, group) in groups.iter().enumerate() {
        comma(out, index);
        write_string(out, group);
    }
    out.push(']');
}

/// A number as JSON writes it: Rust's shortest form that reads back as the
/// same `f64`, which never has an exponent, and is an integer's digits alone
/// where it is one. A value that isn't finite, which no file's values make,
/// is written 0.
pub fn write_number(out: &mut String, value: f64) {
    if value.is_finite() {
        let _ = write!(out, "{}", value + 0.0);
    } else {
        out.push('0');
    }
}

/// A string as JSON writes it, its `<` escaped as `\u003c` so inline
/// `<script>` tags can never be closed prematurely.
pub fn write_string(out: &mut String, value: &str) {
    out.push('"');
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '<' => out.push_str("\\u003c"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            control if u32::from(control) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(control));
            }
            other => out.push(other),
        }
    }
    out.push('"');
}

fn number(out: &mut String, value: f64) {
    write_number(out, value);
}

fn string(out: &mut String, value: &str) {
    write_string(out, value);
}
