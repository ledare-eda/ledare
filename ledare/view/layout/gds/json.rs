// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The page's data as the script reads it: compact JSON serialized through
//! `serde` and [`view_common::json::to_script_json`]. Arrays, not objects,
//! keep it compact, as the page's size is near its GDS's
//! (docs/proposals/done/layout_in_rust.md, "One file, no server"):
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

use serde::Serialize;
use serde::ser::{SerializeSeq, Serializer};
use view_common::json::finite;

use crate::data::{AbsolutePath, Bounds, Data, Fill, Label, Layer, Placement, Shapes, Structure};
use crate::lyp::Stipple;

/// Serializable compact tuple record for one KLayout [`Layer`], shared with
/// `layout_view`.
#[derive(Serialize)]
pub struct LayerRecord<'a>(
    i32,
    i32,
    &'a str,
    &'a str,
    &'a str,
    u8,
    Option<i64>,
    u32,
    &'a str,
    u8,
    u8,
    Option<usize>,
    &'a [usize],
    u32,
);

/// Converts `layers` into compact serializable records for
/// `ledare/view/layout/js/` and `gds_render.mjs`.
#[must_use]
pub fn layer_records(layers: &[Layer]) -> Vec<LayerRecord<'_>> {
    layers
        .iter()
        .map(|layer| {
            let stipple = match layer.stipple {
                Fill::Translucent => None,
                Fill::Hollow => Some(-1),
                Fill::Stipple(index) => Some(i64::try_from(index).unwrap_or(-1)),
            };
            LayerRecord(
                layer.layer,
                layer.datatype,
                &layer.name,
                &layer.fill,
                &layer.frame,
                u8::from(layer.visible),
                stipple,
                layer.width,
                &layer.dash,
                u8::from(layer.transparent),
                u8::from(layer.xfill),
                layer.group,
                &layer.sources,
                layer.offset,
            )
        })
        .collect()
}

/// Converts `stipples` into serializable row slices for
/// `ledare/view/layout/js/` and `gds_render.mjs`.
#[must_use]
pub fn stipple_rows(stipples: &[Stipple]) -> Vec<&[String]> {
    stipples.iter().map(|s| s.rows.as_slice()).collect()
}

/// The data as inline-script-safe JSON, with the style's name that the script
/// draws in.
#[must_use]
pub fn json(data: &Data, style: &str) -> String {
    let payload = GdsPayload {
        unit: finite(data.unit),
        style,
        extent: data.extent.map(BoundsOut::Plain),
        layers: layer_records(&data.layers),
        stipples: stipple_rows(&data.stipples),
        groups: &data.groups,
        structures: data.structures.iter().map(StructureOut).collect(),
        tops: &data.tops,
    };
    view_common::json::to_script_json(&payload)
}

#[derive(Serialize)]
struct GdsPayload<'a> {
    unit: f64,
    style: &'a str,
    extent: Option<BoundsOut>,
    layers: Vec<LayerRecord<'a>>,
    stipples: Vec<&'a [String]>,
    groups: &'a [String],
    structures: Vec<StructureOut<'a>>,
    tops: &'a [usize],
}

enum BoundsOut {
    Plain(Bounds),
    WithMargin(Bounds, f64),
}

impl Serialize for BoundsOut {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match *self {
            Self::Plain(Bounds { x0, y0, x1, y1 }) => {
                [finite(x0), finite(y0), finite(x1), finite(y1)].serialize(serializer)
            }
            Self::WithMargin(Bounds { x0, y0, x1, y1 }, margin) => [
                finite(x0),
                finite(y0),
                finite(x1),
                finite(y1),
                finite(margin),
            ]
            .serialize(serializer),
        }
    }
}

struct StructureOut<'a>(&'a Structure);

impl Serialize for StructureOut<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let s = self.0;
        let bounds = s.bounds.map(|b| {
            if s.margin > 0.0 {
                BoundsOut::WithMargin(b, s.margin)
            } else {
                BoundsOut::Plain(b)
            }
        });
        let shapes: Vec<ShapesOut<'_>> = s.shapes.iter().map(ShapesOut).collect();
        let refs: Vec<PlacementOut<'_>> = s.references.iter().map(PlacementOut).collect();
        let labels: Vec<LabelOut<'_>> = s.labels.iter().map(LabelOut).collect();
        (
            &s.name,
            bounds,
            &s.layers,
            u8::from(s.labelled),
            shapes,
            refs,
            labels,
        )
            .serialize(serializer)
    }
}

struct ShapesOut<'a>(&'a Shapes);

impl Serialize for ShapesOut<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let s = self.0;
        let polys: Vec<PolygonOut<'_>> = s.polygons.iter().map(|p| PolygonOut(p)).collect();
        if s.absolute.is_empty() {
            (s.layer, DeltaRects(&s.rectangles), polys).serialize(serializer)
        } else {
            let abs: Vec<AbsolutePathOut<'_>> = s.absolute.iter().map(AbsolutePathOut).collect();
            (s.layer, DeltaRects(&s.rectangles), polys, abs).serialize(serializer)
        }
    }
}

struct DeltaRects<'a>(&'a [[i32; 4]]);

impl Serialize for DeltaRects<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.0.len() * 4))?;
        let (mut x, mut y) = (0i64, 0i64);
        for &[x0, y0, x1, y1] in self.0 {
            let (x0, y0) = (i64::from(x0), i64::from(y0));
            seq.serialize_element(&(x0 - x))?;
            seq.serialize_element(&(y0 - y))?;
            seq.serialize_element(&(i64::from(x1) - x0))?;
            seq.serialize_element(&(i64::from(y1) - y0))?;
            (x, y) = (x0, y0);
        }
        seq.end()
    }
}

struct PolygonOut<'a>(&'a [(f64, f64)]);

impl Serialize for PolygonOut<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.0.len() * 2))?;
        for &(x, y) in self.0 {
            seq.serialize_element(&finite(x))?;
            seq.serialize_element(&finite(y))?;
        }
        seq.end()
    }
}

struct AbsolutePathOut<'a>(&'a AbsolutePath);

impl Serialize for AbsolutePathOut<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let path = self.0;
        let mut seq = serializer.serialize_seq(Some(3 + path.points.len() * 4))?;
        seq.serialize_element(&finite(path.half))?;
        seq.serialize_element(&finite(path.begin))?;
        seq.serialize_element(&finite(path.end))?;
        for (&(x, y), &(u, v)) in path.points.iter().zip(&path.offsets) {
            seq.serialize_element(&finite(x))?;
            seq.serialize_element(&finite(y))?;
            seq.serialize_element(&finite(u))?;
            seq.serialize_element(&finite(v))?;
        }
        seq.end()
    }
}

struct PlacementOut<'a>(&'a Placement);

impl Serialize for PlacementOut<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let placement = self.0;
        let [a, b, c, d, e, f] = placement.matrix;
        let moves_only = [a, b, c, d] == [1.0, 0.0, 0.0, 1.0];
        let include_matrix = !moves_only || placement.lattice.is_some();
        let len = 3
            + if include_matrix { 4 } else { 0 }
            + if placement.lattice.is_some() { 6 } else { 0 };
        let mut seq = serializer.serialize_seq(Some(len))?;
        seq.serialize_element(&placement.structure)?;
        seq.serialize_element(&finite(e))?;
        seq.serialize_element(&finite(f))?;
        if include_matrix {
            for value in [a, b, c, d] {
                seq.serialize_element(&finite(value))?;
            }
        }
        if let Some(lattice) = placement.lattice {
            seq.serialize_element(&lattice.columns)?;
            seq.serialize_element(&lattice.rows)?;
            for value in [
                lattice.column_step.0,
                lattice.column_step.1,
                lattice.row_step.0,
                lattice.row_step.1,
            ] {
                seq.serialize_element(&finite(value))?;
            }
        }
        seq.end()
    }
}

struct LabelOut<'a>(&'a Label);

impl Serialize for LabelOut<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let l = self.0;
        (
            l.layer,
            l.position.0,
            l.position.1,
            &l.text,
            l.horizontal,
            l.vertical,
        )
            .serialize(serializer)
    }
}

#[cfg(test)]
#[path = "json_tests.rs"]
mod tests;
