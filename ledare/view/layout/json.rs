// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Compact JSON serialization of a [`Scene`] for `ledare/view/layout/js/`,
//! using `serde` and [`view_common::json::to_script_json`] together with
//! [`gds_view::json`]'s KLayout layer and stipple serializers.

use std::collections::BTreeMap;

use gds_view::json::{LayerRecord, layer_records, stipple_rows};
use serde::Serialize;
use serde::ser::{SerializeSeq, Serializer};
use serde_json::value::RawValue;
use view_common::json::{finite, finite_pair, finite_rect};

use crate::scene::{
    AxisItem, ChildBoundaryScene, ColHeaderItem, DeviceItem, EntityItem, FrameBox, GapLabelItem,
    InstanceItem, InterfaceScene, LabelItem, MorphRect, NetItem, OverlayKind, PortGroupItem,
    PortItem, PortPinRect, RangeAxes, RowGroupItem, RowHeaderItem, Scene, StatementItem,
    TrackHeaderItem, UnionPoly, ViaGlyphItem,
};

/// Serializes `scene` (with optional embedded `gds_view` Mask JSON and
/// GDS `(layer, datatype) -> [mask layer indices]` lookup map) as inline
/// JSON safe inside `<script type="application/json">`.
#[must_use]
pub fn json(
    scene: &Scene,
    mask_json: Option<&str>,
    mask_key_layers: Option<&BTreeMap<(i32, i32), Vec<usize>>>,
) -> String {
    let mask_raw: Option<Box<RawValue>> =
        mask_json.map(|s| RawValue::from_string(s.to_owned()).expect("valid mask JSON"));
    let mask_keys: Option<BTreeMap<String, &[usize]>> = mask_key_layers.map(|map| {
        map.iter()
            .map(|((layer, dt), indices)| (format!("{layer}/{dt}"), indices.as_slice()))
            .collect()
    });
    let layer_indices: BTreeMap<&str, &[usize]> = scene
        .palette
        .all_by_name
        .iter()
        .map(|(name, indices)| (name.as_str(), indices.as_slice()))
        .collect();
    let interface = scene.interface.as_ref().map(sanitize_interface_scene);
    let child_boundaries: Vec<ChildBoundaryScene> = scene
        .child_boundaries
        .iter()
        .map(sanitize_child_boundary)
        .collect();
    let initial_mode = if scene.has_logical {
        "logical"
    } else if scene.has_interface && mask_raw.is_none() {
        "interface"
    } else {
        "mask"
    };
    let payload = ScenePayload {
        title: &scene.title,
        pdk: &scene.pdk,
        top_cell: &scene.top_cell,
        has_interface: scene.has_interface,
        has_logical: scene.has_logical,
        has_prop: scene.has_proportional,
        has_mask_geometry: scene.has_finished_mask,
        initial_mode,
        unit: finite(scene.unit_um_per_nm),
        l_extent: finite_rect(scene.l_extent),
        p_extent: finite_rect(scene.p_extent),
        cell_l: finite_rect(scene.cell_l),
        cell_p: finite_rect(scene.cell_p),
        layers: layer_records(&scene.palette.look.layers),
        layer_indices,
        stipples: stipple_rows(&scene.palette.look.stipples),
        groups: &scene.palette.look.groups,
        interface,
        child_boundaries,
        frames: scene.frames.iter().map(FrameOut::from).collect(),
        row_groups: scene.row_groups.iter().map(RowGroupOut::from).collect(),
        axes: scene.axes.iter().map(AxisOut::from).collect(),
        col_headers: scene.col_headers.iter().map(ColHeaderOut::from).collect(),
        track_headers: scene
            .track_headers
            .iter()
            .map(TrackHeaderOut::from)
            .collect(),
        row_headers: scene.row_headers.iter().map(RowHeaderOut::from).collect(),
        gap_labels: scene.gap_labels.iter().map(GapLabelOut::from).collect(),
        vias: scene.vias.iter().map(ViaOut::from).collect(),
        morph: scene.morph_rects.iter().map(MorphOut).collect(),
        l_polys: scene.l_polys.iter().map(UnionPolyOut).collect(),
        p_polys: scene.p_polys.iter().map(UnionPolyOut).collect(),
        l_merged: scene.l_merged.iter().map(UnionPolyOut).collect(),
        p_merged: scene.p_merged.iter().map(UnionPolyOut).collect(),
        mask_polys: scene.mask_polys.iter().map(UnionPolyOut).collect(),
        devices: scene.devices.iter().map(DeviceOut::from).collect(),
        nets: scene.nets.iter().map(NetOut::from).collect(),
        ports: scene.ports.iter().map(PortOut::from).collect(),
        port_groups: scene.port_groups.iter().map(PortGroupOut::from).collect(),
        instances: scene.instances.iter().map(InstanceOut).collect(),
        statements: scene.statements.iter().map(StatementOut::from).collect(),
        entities: scene.entities.iter().map(EntityOut::from).collect(),
        labels: scene.labels.iter().map(LabelOut).collect(),
        mask: mask_raw.as_deref(),
        mask_key_layers: mask_keys,
    };
    view_common::json::to_script_json(&payload)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ScenePayload<'a> {
    title: &'a str,
    pdk: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    top_cell: &'a str,
    has_interface: bool,
    has_logical: bool,
    has_prop: bool,
    has_mask_geometry: bool,
    initial_mode: &'static str,
    unit: f64,
    l_extent: [f64; 4],
    p_extent: [f64; 4],
    cell_l: [f64; 4],
    cell_p: [f64; 4],
    layers: Vec<LayerRecord<'a>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    layer_indices: BTreeMap<&'a str, &'a [usize]>,
    stipples: Vec<&'a [String]>,
    groups: &'a [String],
    #[serde(skip_serializing_if = "Option::is_none")]
    interface: Option<InterfaceScene>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    child_boundaries: Vec<ChildBoundaryScene>,
    frames: Vec<FrameOut<'a>>,
    row_groups: Vec<RowGroupOut<'a>>,
    axes: Vec<AxisOut>,
    col_headers: Vec<ColHeaderOut<'a>>,
    track_headers: Vec<TrackHeaderOut<'a>>,
    row_headers: Vec<RowHeaderOut<'a>>,
    gap_labels: Vec<GapLabelOut<'a>>,
    vias: Vec<ViaOut<'a>>,
    morph: Vec<MorphOut<'a>>,
    l_polys: Vec<UnionPolyOut<'a>>,
    p_polys: Vec<UnionPolyOut<'a>>,
    l_merged: Vec<UnionPolyOut<'a>>,
    p_merged: Vec<UnionPolyOut<'a>>,
    mask_polys: Vec<UnionPolyOut<'a>>,
    devices: Vec<DeviceOut<'a>>,
    nets: Vec<NetOut<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    ports: Vec<PortOut<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    port_groups: Vec<PortGroupOut<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    instances: Vec<InstanceOut<'a>>,
    statements: Vec<StatementOut<'a>>,
    entities: Vec<EntityOut<'a>>,
    labels: Vec<LabelOut<'a>>,
    mask: Option<&'a RawValue>,
    mask_key_layers: Option<BTreeMap<String, &'a [usize]>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FrameOut<'a> {
    name: &'a str,
    l: [f64; 4],
    p: [f64; 4],
    l_axis: f64,
    p_axis: f64,
}

impl<'a> From<&'a FrameBox> for FrameOut<'a> {
    fn from(f: &'a FrameBox) -> Self {
        Self {
            name: &f.name,
            l: finite_rect(f.l),
            p: finite_rect(f.p),
            l_axis: finite(f.l_axis_x),
            p_axis: finite(f.p_axis_x),
        }
    }
}

#[derive(Serialize)]
struct RowGroupOut<'a> {
    label: &'a str,
    l: [f64; 4],
    p: [f64; 4],
}

impl<'a> From<&'a RowGroupItem> for RowGroupOut<'a> {
    fn from(rg: &'a RowGroupItem) -> Self {
        Self {
            label: &rg.label,
            l: finite_rect(rg.l),
            p: finite_rect(rg.p),
        }
    }
}

#[derive(Serialize)]
struct AxisOut {
    l: [f64; 4],
    p: [f64; 4],
}

impl From<&AxisItem> for AxisOut {
    fn from(ax: &AxisItem) -> Self {
        Self {
            l: finite_rect(ax.l),
            p: finite_rect(ax.p),
        }
    }
}

#[derive(Serialize)]
struct ColHeaderOut<'a> {
    entity: usize,
    name: &'a str,
    pin: bool,
    freedom: &'a str,
    lx: f64,
    px: f64,
    ly0: f64,
    ly1: f64,
    py0: f64,
    py1: f64,
    net: Option<usize>,
    layer: Option<usize>,
}

impl<'a> From<&'a ColHeaderItem> for ColHeaderOut<'a> {
    fn from(c: &'a ColHeaderItem) -> Self {
        Self {
            entity: c.entity,
            name: &c.name,
            pin: c.pin,
            freedom: &c.freedom,
            lx: finite(c.lx),
            px: finite(c.px),
            ly0: finite(c.l_y0),
            ly1: finite(c.l_y1),
            py0: finite(c.p_y0),
            py1: finite(c.p_y1),
            net: c.net,
            layer: c.layer,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TrackHeaderOut<'a> {
    entity: usize,
    name: &'a str,
    pin: bool,
    margin: bool,
    lx: f64,
    ly: f64,
    px: f64,
    py: f64,
    frame_lx: f64,
    frame_px: f64,
    net: Option<usize>,
}

impl<'a> From<&'a TrackHeaderItem> for TrackHeaderOut<'a> {
    fn from(tr: &'a TrackHeaderItem) -> Self {
        Self {
            entity: tr.entity,
            name: &tr.name,
            pin: tr.pin,
            margin: tr.margin,
            lx: finite(tr.lx),
            ly: finite(tr.ly),
            px: finite(tr.px),
            py: finite(tr.py),
            frame_lx: finite(tr.frame_lx),
            frame_px: finite(tr.frame_px),
            net: tr.net,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RowHeaderOut<'a> {
    entity: usize,
    name: &'a str,
    pin: bool,
    badge: &'a str,
    badge_kind: &'a str,
    lx: f64,
    ly: f64,
    px: f64,
    py: f64,
}

impl<'a> From<&'a RowHeaderItem> for RowHeaderOut<'a> {
    fn from(rh: &'a RowHeaderItem) -> Self {
        Self {
            entity: rh.entity,
            name: &rh.name,
            pin: rh.pin,
            badge: &rh.badge,
            badge_kind: &rh.badge_kind,
            lx: finite(rh.lx),
            ly: finite(rh.ly),
            px: finite(rh.px),
            py: finite(rh.py),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GapLabelOut<'a> {
    l_text: &'a str,
    p_text: &'a str,
    exact: bool,
    vert: bool,
    lx: f64,
    ly: f64,
    px: f64,
    py: f64,
}

impl<'a> From<&'a GapLabelItem> for GapLabelOut<'a> {
    fn from(g: &'a GapLabelItem) -> Self {
        Self {
            l_text: &g.l_text,
            p_text: &g.p_text,
            exact: g.exact,
            vert: g.vertical,
            lx: finite(g.lx),
            ly: finite(g.ly),
            px: finite(g.px),
            py: finite(g.py),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ViaOut<'a> {
    entity: usize,
    kind: &'a str,
    free_x: bool,
    col_via: bool,
    way: &'a str,
    no_end_pad: bool,
    lx: f64,
    ly: f64,
    px: f64,
    py: f64,
    net: Option<usize>,
}

impl<'a> From<&'a ViaGlyphItem> for ViaOut<'a> {
    fn from(v: &'a ViaGlyphItem) -> Self {
        Self {
            entity: v.entity,
            kind: &v.kind,
            free_x: v.free_x,
            col_via: v.col_via,
            way: &v.way,
            no_end_pad: v.no_end_pad,
            lx: finite(v.lx),
            ly: finite(v.ly),
            px: finite(v.px),
            py: finite(v.py),
            net: v.net,
        }
    }
}

struct MorphOut<'a>(&'a MorphRect);

impl Serialize for MorphOut<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let m = self.0;
        let l = finite_rect(m.l);
        let p = finite_rect(m.p);
        (
            m.layer, l[0], l[1], l[2], l[3], p[0], p[1], p[2], p[3], m.net, m.device, m.entity,
            m.group,
        )
            .serialize(serializer)
    }
}

struct FlatRing<'a>(&'a [(f64, f64)]);

impl Serialize for FlatRing<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.0.len() * 2))?;
        for &(x, y) in self.0 {
            seq.serialize_element(&finite(x))?;
            seq.serialize_element(&finite(y))?;
        }
        seq.end()
    }
}

struct UnionPolyOut<'a>(&'a UnionPoly);

impl Serialize for UnionPolyOut<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let p = self.0;
        let loops: Vec<FlatRing<'_>> = p.loops.iter().map(|r| FlatRing(r)).collect();
        if let Some((gl, gdt)) = p.gds_key {
            (
                p.layer,
                loops,
                p.net,
                p.device,
                p.entity,
                format!("{gl}/{gdt}"),
            )
                .serialize(serializer)
        } else {
            (p.layer, loops, p.net, p.device, p.entity).serialize(serializer)
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeviceOut<'a> {
    name: &'a str,
    kind: &'a str,
    summary: &'a str,
    row: &'a str,
    nets: &'a [String],
    mate: &'a str,
    matched: bool,
    l_box: [f64; 4],
    p_box: [f64; 4],
    detail: &'a str,
}

impl<'a> From<&'a DeviceItem> for DeviceOut<'a> {
    fn from(d: &'a DeviceItem) -> Self {
        Self {
            name: &d.name,
            kind: &d.kind,
            summary: &d.summary,
            row: &d.row,
            nets: &d.nets,
            mate: &d.mate,
            matched: d.matched,
            l_box: finite_rect(d.l_box),
            p_box: finite_rect(d.p_box),
            detail: &d.detail,
        }
    }
}

#[derive(Serialize)]
struct PortPinOut<'a> {
    layer: &'a str,
    rect: [f64; 4],
}

impl<'a> From<&'a PortPinRect> for PortPinOut<'a> {
    fn from(p: &'a PortPinRect) -> Self {
        Self {
            layer: &p.layer,
            rect: finite_rect(p.rect),
        }
    }
}

#[derive(Serialize)]
struct PortOut<'a> {
    name: &'a str,
    role: &'a str,
    dir: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    group: &'a str,
    net: Option<usize>,
    pins: Vec<PortPinOut<'a>>,
}

impl<'a> From<&'a PortItem> for PortOut<'a> {
    fn from(p: &'a PortItem) -> Self {
        Self {
            name: &p.name,
            role: &p.role,
            dir: &p.direction,
            group: &p.group,
            net: p.net,
            pins: p.pins.iter().map(PortPinOut::from).collect(),
        }
    }
}

#[derive(Serialize)]
struct PortGroupOut<'a> {
    name: &'a str,
    ports: &'a [usize],
}

impl<'a> From<&'a PortGroupItem> for PortGroupOut<'a> {
    fn from(g: &'a PortGroupItem) -> Self {
        Self {
            name: &g.name,
            ports: &g.ports,
        }
    }
}

#[derive(Serialize)]
struct NetOut<'a> {
    name: &'a str,
    role: &'a str,
    dir: &'a str,
    color: &'a str,
    mate: &'a str,
    rules: &'a [String],
    devices: &'a [String],
}

impl<'a> From<&'a NetItem> for NetOut<'a> {
    fn from(n: &'a NetItem) -> Self {
        Self {
            name: &n.name,
            role: &n.role,
            dir: &n.direction,
            color: &n.color,
            mate: &n.mate,
            rules: &n.rules,
            devices: &n.devices,
        }
    }
}

#[derive(Serialize)]
struct StatementOut<'a> {
    id: &'a str,
    kind: &'a str,
    badge: &'a str,
    title: &'a str,
    source: &'a str,
    why: &'a str,
    detail: &'a str,
    nets: &'a [usize],
    devices: &'a [usize],
    entities: &'a [usize],
    overlays: Vec<OverlayOut<'a>>,
}

impl<'a> From<&'a StatementItem> for StatementOut<'a> {
    fn from(s: &'a StatementItem) -> Self {
        Self {
            id: &s.id,
            kind: &s.kind,
            badge: &s.badge,
            title: &s.title,
            source: &s.source,
            why: &s.why,
            detail: &s.detail,
            nets: &s.nets,
            devices: &s.devices,
            entities: &s.entities,
            overlays: s.overlays.iter().map(OverlayOut::from).collect(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EntityOut<'a> {
    name: &'a str,
    kind: &'a str,
    title: &'a str,
    source: &'a str,
    net: Option<usize>,
    device: Option<usize>,
    layer: Option<usize>,
    anchored: Option<bool>,
    freedom: &'a str,
    l_box: [f64; 4],
    p_box: [f64; 4],
    detail: &'a str,
    held_by: &'a [String],
    left_open: &'a [String],
    prop_note: &'a str,
    mates: &'a [usize],
    nbrs: &'a [usize],
    unord: &'a [usize],
    #[serde(skip_serializing_if = "<[usize]>::is_empty")]
    listed: &'a [usize],
    #[serde(skip_serializing_if = "<[usize]>::is_empty")]
    mask_nbrs: &'a [usize],
    statements: &'a [usize],
    overlays: Vec<OverlayOut<'a>>,
}

impl<'a> From<&'a EntityItem> for EntityOut<'a> {
    fn from(e: &'a EntityItem) -> Self {
        Self {
            name: &e.name,
            kind: &e.kind,
            title: &e.title,
            source: &e.source,
            net: e.net,
            device: e.device,
            layer: e.layer,
            anchored: e.anchored,
            freedom: &e.freedom,
            l_box: finite_rect(e.l_box),
            p_box: finite_rect(e.p_box),
            detail: &e.detail,
            held_by: &e.held_by,
            left_open: &e.left_open,
            prop_note: &e.prop_note,
            mates: &e.mates,
            nbrs: &e.nbrs,
            unord: &e.unord,
            listed: &e.listed,
            mask_nbrs: &e.mask_nbrs,
            statements: &e.statements,
            overlays: e.overlays.iter().map(OverlayOut::from).collect(),
        }
    }
}

#[derive(Serialize)]
struct ListedOut {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    contacts: bool,
    places: Vec<[[f64; 4]; 2]>,
}

#[derive(Serialize)]
#[serde(tag = "k")]
enum OverlayOut<'a> {
    #[serde(rename = "range")]
    Range {
        l: [f64; 4],
        p: [f64; 4],
        /// "x", "y" or "xy": the directions in which the item is free.
        axes: &'static str,
        #[serde(rename = "hardL", skip_serializing_if = "Option::is_none")]
        hard_l: Option<[f64; 4]>,
        #[serde(rename = "hardP", skip_serializing_if = "Option::is_none")]
        hard_p: Option<[f64; 4]>,
    },
    #[serde(rename = "axis")]
    Axis {
        l: [f64; 4],
        p: [f64; 4],
        label: &'a str,
    },
    #[serde(rename = "mate")]
    Mate {
        l: [f64; 4],
        p: [f64; 4],
        label: &'a str,
    },
    #[serde(rename = "wall")]
    Wall {
        l: [f64; 4],
        p: [f64; 4],
        label: &'a str,
        horiz: bool,
        side: i8,
    },
    #[serde(rename = "arrow")]
    Arrow {
        l: [f64; 4],
        p: [f64; 4],
        label: &'a str,
        /// Whether an ordered list's line stands for it.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        listed: bool,
    },
    /// An ordered list: of each item, where it stands in Logical and in
    /// Proportional, and `at` the ones that are hovered.
    #[serde(rename = "list")]
    List {
        things: Vec<ListedOut>,
        at: &'a [usize],
        across: bool,
    },
    #[serde(rename = "band")]
    Band {
        l: [f64; 4],
        p: [f64; 4],
        label: &'a str,
        tone: &'a str,
    },
    #[serde(rename = "badge")]
    Badge {
        l: [f64; 2],
        p: [f64; 2],
        label: &'a str,
        tone: &'a str,
    },
}

impl<'a> From<&'a OverlayKind> for OverlayOut<'a> {
    fn from(ov: &'a OverlayKind) -> Self {
        match ov {
            OverlayKind::RangeBand {
                l,
                p,
                axes,
                hard_l,
                hard_p,
            } => {
                let (hard_l, hard_p) = match (*hard_l, *hard_p) {
                    (Some(hl), Some(hp)) => (Some(finite_rect(hl)), Some(finite_rect(hp))),
                    _ => (None, None),
                };
                Self::Range {
                    l: finite_rect(*l),
                    p: finite_rect(*p),
                    axes: match axes {
                        RangeAxes::Across => "x",
                        RangeAxes::UpDown => "y",
                        RangeAxes::Both => "xy",
                    },
                    hard_l,
                    hard_p,
                }
            }
            OverlayKind::Axis { l, p, label } => Self::Axis {
                l: finite_rect(*l),
                p: finite_rect(*p),
                label,
            },
            OverlayKind::Mate { l, p, label } => Self::Mate {
                l: finite_rect(*l),
                p: finite_rect(*p),
                label,
            },
            OverlayKind::HardLimit {
                l,
                p,
                label,
                horizontal,
                side,
            } => Self::Wall {
                l: finite_rect(*l),
                p: finite_rect(*p),
                label,
                horiz: *horizontal,
                side: *side,
            },
            OverlayKind::OrderArrow {
                l,
                p,
                label,
                listed,
                ..
            } => Self::Arrow {
                listed: *listed,
                l: finite_rect(*l),
                p: finite_rect(*p),
                label,
            },
            OverlayKind::List { things, at, across } => Self::List {
                things: (things.iter())
                    .map(|thing| ListedOut {
                        contacts: thing.contacts,
                        places: (thing.places.iter())
                            .map(|&(l, p)| [finite_rect(l), finite_rect(p)])
                            .collect(),
                    })
                    .collect(),
                at,
                across: *across,
            },
            OverlayKind::Band { l, p, label, tone } => Self::Band {
                l: finite_rect(*l),
                p: finite_rect(*p),
                label,
                tone,
            },
            OverlayKind::Badge { l, p, label, tone } => Self::Badge {
                l: finite_pair(*l),
                p: finite_pair(*p),
                label,
                tone,
            },
        }
    }
}

struct InstanceOut<'a>(&'a InstanceItem);

impl Serialize for InstanceOut<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let inst = self.0;
        (
            &inst.path,
            &inst.cell,
            inst.x,
            inst.y,
            inst.rotation,
            u8::from(inst.mirror),
        )
            .serialize(serializer)
    }
}

struct LabelOut<'a>(&'a LabelItem);

impl Serialize for LabelOut<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let l = self.0;
        let lp = finite_pair(l.l);
        let pp = finite_pair(l.p);
        (
            &l.text, &l.kind, lp[0], lp[1], pp[0], pp[1], &l.color, l.layer, l.net, l.device,
            l.entity, l.priority,
        )
            .serialize(serializer)
    }
}

fn sanitize_loops(loops: &mut [Vec<(f64, f64)>]) {
    for ring in loops {
        for pt in ring {
            pt.0 = finite(pt.0);
            pt.1 = finite(pt.1);
        }
    }
}

fn sanitize_interface_scene(src: &InterfaceScene) -> InterfaceScene {
    let mut out = src.clone();
    out.outline = out.outline.map(finite_rect);
    for abut in &mut out.abutting_edges {
        abut.line = abut.line.map(finite_rect);
    }
    for lm in &mut out.landmarks {
        lm.coordinate_nm = finite(lm.coordinate_nm);
        lm.line = lm.line.map(finite_rect);
        if let Some(tick) = &mut lm.published_position {
            tick.actual_nm = finite(tick.actual_nm);
            tick.local_origin_nm = finite_pair(tick.local_origin_nm);
            tick.tick_point = tick.tick_point.map(finite_pair);
        }
    }
    for port in &mut out.ports {
        for pin in &mut port.pins {
            sanitize_loops(&mut pin.loops);
            for r in &mut pin.hit_rects {
                *r = finite_rect(*r);
            }
            pin.bounds = pin.bounds.map(finite_rect);
            pin.anchor = pin.anchor.map(finite_pair);
            if let Some(des) = &mut pin.designated {
                des.rect = finite_rect(des.rect);
                for end in &mut des.mating_ends {
                    end.end_segment = finite_rect(end.end_segment);
                }
            }
            for att in &mut pin.attachments {
                att.rect = finite_rect(att.rect);
                for r in &mut att.pad_rects {
                    *r = finite_rect(*r);
                }
                for r in &mut att.cut_rects {
                    *r = finite_rect(*r);
                }
            }
        }
        for row in &mut port.policy_rows {
            for att in &mut row.attachments {
                att.rect = finite_rect(att.rect);
                for r in &mut att.pad_rects {
                    *r = finite_rect(*r);
                }
                for r in &mut att.cut_rects {
                    *r = finite_rect(*r);
                }
            }
        }
    }
    for ic in &mut out.internal_checks {
        for att in &mut ic.attachments {
            att.rect = finite_rect(att.rect);
            for r in &mut att.pad_rects {
                *r = finite_rect(*r);
            }
            for r in &mut att.cut_rects {
                *r = finite_rect(*r);
            }
        }
    }
    out
}

fn sanitize_child_boundary(src: &ChildBoundaryScene) -> ChildBoundaryScene {
    let mut out = src.clone();
    out.local_origin_p = finite_pair(out.local_origin_p);
    out.l_outline = finite_rect(out.l_outline);
    out.p_outline = finite_rect(out.p_outline);
    for abut in &mut out.abutting_edges {
        abut.l_line = finite_rect(abut.l_line);
        abut.p_line = finite_rect(abut.p_line);
    }
    for lm in &mut out.landmarks {
        lm.coordinate_nm = finite(lm.coordinate_nm);
        lm.l_line = finite_rect(lm.l_line);
        lm.p_line = finite_rect(lm.p_line);
        if let Some(tick) = &mut lm.published_position {
            tick.actual_nm = finite(tick.actual_nm);
            tick.local_origin_p = finite_pair(tick.local_origin_p);
            tick.l_tick = finite_pair(tick.l_tick);
            tick.p_tick = finite_pair(tick.p_tick);
        }
    }
    for port in &mut out.ports {
        for pin in &mut port.pins {
            sanitize_loops(&mut pin.p_loops);
            for r in &mut pin.p_hit_rects {
                *r = finite_rect(*r);
            }
            pin.p_bounds = pin.p_bounds.map(finite_rect);
            pin.p_anchor = pin.p_anchor.map(finite_pair);
            pin.l_box = finite_rect(pin.l_box);
            pin.l_anchor = finite_pair(pin.l_anchor);
            pin.label_l = finite_pair(pin.label_l);
            pin.leader_l = pin.leader_l.map(finite_pair);
            if let Some(des) = &mut pin.designated {
                des.p_rect = finite_rect(des.p_rect);
                for end in &mut des.mating_ends {
                    end.l_end_segment = finite_rect(end.l_end_segment);
                    end.p_end_segment = finite_rect(end.p_end_segment);
                }
            }
            for att in &mut pin.attachments {
                att.p_rect = finite_rect(att.p_rect);
                att.l_point = finite_pair(att.l_point);
                for r in &mut att.pad_rects {
                    *r = finite_rect(*r);
                }
                for r in &mut att.cut_rects {
                    *r = finite_rect(*r);
                }
            }
        }
        for row in &mut port.policy_rows {
            for att in &mut row.attachments {
                att.rect = finite_rect(att.rect);
                for r in &mut att.pad_rects {
                    *r = finite_rect(*r);
                }
                for r in &mut att.cut_rects {
                    *r = finite_rect(*r);
                }
            }
        }
    }
    for cr in &mut out.continued_routes {
        for piece in &mut cr.pieces {
            piece.l_rect = finite_rect(piece.l_rect);
            piece.p_rect = finite_rect(piece.p_rect);
        }
    }
    for ind in &mut out.detail_indicators {
        ind.p_box = finite_rect(ind.p_box);
        ind.l_anchor = finite_pair(ind.l_anchor);
    }
    out
}
