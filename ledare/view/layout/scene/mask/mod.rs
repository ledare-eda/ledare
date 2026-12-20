// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Mask-only scene builder (`build_mask_scene`), hierarchical cell transforms,
//! and finished-cell mask polygon unioning.

pub(super) mod passives;

use std::collections::{BTreeMap, BTreeSet};

use cell_rust_proto::ledare::{Geometry, Library, cell};
use circuit_rust_proto::ledare::{Module, Package, intent, module, port};
use gds_view::PdkLayers;
use gds_view::lyp::LayerProperties;

pub(super) use passives::collect_mask_highlights;

use super::netlist::{collect_ports, describe_device, net_accent_color};
use super::routing::union_morph_rects;
use super::types::{
    DeviceItem, InstanceItem, MaskRawShape, MorphRect, NetItem, Scene, SummaryStats, UnionPoly,
};
use crate::layers::{self, Palette};

/// Inputs to build a Mask-only [`Scene`] from a GDS extent plus optional
/// Ledare `cells.binpb` (`Library`) and `circuit.binpb` (`Package`) metadata.
pub struct MaskInputs<'a> {
    pub title: &'a str,
    pub pdk_name: &'a str,
    pub gds_extent_nm: [f64; 4],
    pub circuit: Option<&'a Package>,
    pub cells: Option<&'a Library>,
    pub pdk_layers: Option<&'a PdkLayers>,
    pub layer_properties: Option<&'a LayerProperties>,
}

/// Exact integer-nm cell transform (`cell.proto`, `Placement` / `SubcellScope`):
/// mirror about the x axis if `mirror`, then rotate counterclockwise by
/// `rotation` (0, 90, 180, or 270 degrees), then translate by `(x, y)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CellTransform {
    pub(crate) x: i64,
    pub(crate) y: i64,
    pub(crate) rotation: i32,
    pub(crate) mirror: bool,
}

impl CellTransform {
    pub(crate) const IDENTITY: Self = Self {
        x: 0,
        y: 0,
        rotation: 0,
        mirror: false,
    };

    #[must_use]
    pub(crate) const fn new(x: i64, y: i64, rotation: i32, mirror: bool) -> Self {
        Self {
            x,
            y,
            rotation,
            mirror,
        }
    }

    pub(crate) fn linear(self, x: i64, y: i64) -> (i64, i64) {
        let y = if self.mirror { -y } else { y };
        match self.rotation.rem_euclid(360) {
            90 => (-y, x),
            180 => (-x, -y),
            270 => (y, -x),
            _ => (x, y),
        }
    }

    pub(crate) fn point(self, x: i64, y: i64) -> (i64, i64) {
        let (rx, ry) = self.linear(x, y);
        (rx + self.x, ry + self.y)
    }

    pub(crate) fn rect_i64(self, r: [i64; 4]) -> [i64; 4] {
        let (ax, ay) = self.point(r[0], r[1]);
        let (bx, by) = self.point(r[2], r[3]);
        [ax.min(bx), ay.min(by), ax.max(bx), ay.max(by)]
    }

    pub(crate) fn rect(self, r: &cell_rust_proto::ledare::Rect) -> [f64; 4] {
        let [x0, y0, x1, y1] = self.rect_i64([r.x0, r.y0, r.x1, r.y1]);
        [x0 as f64, y0 as f64, x1 as f64, y1 as f64]
    }

    pub(crate) fn then(self, outer: Self) -> Self {
        let image = |x: i64, y: i64| {
            let (ix, iy) = self.linear(x, y);
            outer.linear(ix, iy)
        };
        let (ex, ey) = (image(1, 0), image(0, 1));
        let mirror = ex.0 * ey.1 - ex.1 * ey.0 < 0;
        let rotation = match ex {
            (0, 1) => 90,
            (-1, 0) => 180,
            (0, -1) => 270,
            _ => 0,
        };
        let (x, y) = outer.point(self.x, self.y);
        Self {
            x,
            y,
            rotation,
            mirror,
        }
    }
}

pub(super) fn is_well_layer(layer: &str) -> bool {
    matches!(layer, "nwell" | "pwell" | "dnwell")
}

pub(super) fn rects_overlap_f64(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1]
}

pub(super) fn rects_touch_f64(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] <= b[2] + 1.0 && a[2] >= b[0] - 1.0 && a[1] <= b[3] + 1.0 && a[3] >= b[1] - 1.0
}

pub(super) fn expand_box(target: &mut Option<[f64; 4]>, r: [f64; 4]) {
    match target {
        Some(b) => {
            b[0] = b[0].min(r[0]);
            b[1] = b[1].min(r[1]);
            b[2] = b[2].max(r[2]);
            b[3] = b[3].max(r[3]);
        }
        None => *target = Some(r),
    }
}

pub(super) fn top_cell_name(cells: Option<&Library>) -> String {
    let Some(lib) = cells else {
        return String::new();
    };
    if !lib.top.is_empty() {
        return lib.top.clone();
    }
    lib.cells
        .first()
        .map(|c| c.name.clone())
        .unwrap_or_default()
}

pub(super) fn collect_instances(top_geom: &Geometry) -> Vec<InstanceItem> {
    top_geom
        .placements
        .iter()
        .map(|pl| InstanceItem {
            path: pl.name.clone(),
            cell: pl.cell.clone(),
            x: pl.x,
            y: pl.y,
            rotation: pl.rotation.rem_euclid(360),
            mirror: pl.mirror,
        })
        .collect()
}

pub(super) fn cell_transformed_bbox(
    geom: &Geometry,
    xform: CellTransform,
    cell_by_name: &BTreeMap<&str, &Geometry>,
    depth: usize,
) -> Option<[f64; 4]> {
    if depth > 32 {
        return None;
    }
    let mut bbox: Option<[f64; 4]> = None;
    for s in &geom.shapes {
        if let Some(r) = s.rect.as_option() {
            expand_box(&mut bbox, xform.rect(r));
        }
    }
    for p in &geom.pins {
        if let Some(r) = p.rect.as_option() {
            expand_box(&mut bbox, xform.rect(r));
        }
    }
    for pl in &geom.placements {
        if let Some(child_geom) = cell_by_name.get(pl.cell.as_str()) {
            let child_xf = CellTransform {
                x: pl.x,
                y: pl.y,
                rotation: pl.rotation,
                mirror: pl.mirror,
            }
            .then(xform);
            if let Some(cb) = cell_transformed_bbox(child_geom, child_xf, cell_by_name, depth + 1) {
                expand_box(&mut bbox, cb);
            }
        }
    }
    bbox
}

#[allow(clippy::too_many_arguments)]
pub(super) fn collect_child_net_shapes(
    geom: &Geometry,
    module: Option<&Module>,
    xform: CellTransform,
    net_map: &BTreeMap<String, usize>,
    cell_by_name: &BTreeMap<&str, &Geometry>,
    module_by_name: &BTreeMap<&str, &Module>,
    raw_shapes: &mut Vec<MaskRawShape>,
    depth: usize,
) {
    if depth > 32 || net_map.is_empty() {
        return;
    }
    for s in &geom.shapes {
        if s.net.is_empty() || is_well_layer(&s.layer) {
            continue;
        }
        if let Some(&parent_ni) = net_map.get(&s.net)
            && let Some(r) = s.rect.as_option()
        {
            raw_shapes.push(MaskRawShape {
                layer: s.layer.clone(),
                rect: xform.rect(r),
                net: Some(parent_ni),
                device: None,
            });
        }
    }
    let inst_by_name: BTreeMap<&str, &circuit_rust_proto::ledare::Instance> = module
        .and_then(|m| match &m.body {
            Some(module::Body::Netlist(nl)) => {
                Some(nl.instances.iter().map(|i| (i.name.as_str(), i)).collect())
            }
            _ => None,
        })
        .unwrap_or_default();

    for pl in &geom.placements {
        let Some(child_geom) = cell_by_name.get(pl.cell.as_str()) else {
            continue;
        };
        let Some(inst) = inst_by_name.get(pl.name.as_str()) else {
            continue;
        };
        let mut child_map = BTreeMap::new();
        for conn in &inst.connections {
            if let Some(&parent_ni) = net_map.get(&conn.net) {
                child_map.insert(conn.port.clone(), parent_ni);
            }
        }
        if child_map.is_empty() {
            continue;
        }
        let child_xf = CellTransform {
            x: pl.x,
            y: pl.y,
            rotation: pl.rotation,
            mirror: pl.mirror,
        }
        .then(xform);
        let child_mod = module_by_name.get(inst.module.as_str()).copied();
        collect_child_net_shapes(
            child_geom,
            child_mod,
            child_xf,
            &child_map,
            cell_by_name,
            module_by_name,
            raw_shapes,
            depth + 1,
        );
    }
}

/// Builds a Mask-only [`Scene`] from a GDS extent plus optional `Library`
/// (`cells.binpb`) and `Package` (`circuit.binpb`) metadata, populating
/// **Devices**, **Nets**, and exact unioned Mask highlight polygons (`p_merged`)
/// without requiring any stick diagram or routing IR.
///
/// # Errors
///
/// Returns an error if layer resolution via KLayout's `.lyp` fails.
pub fn build_mask_scene(inputs: &MaskInputs<'_>) -> Result<Scene, String> {
    let module_by_name: BTreeMap<&str, &Module> = inputs
        .circuit
        .map(|pkg| pkg.modules.iter().map(|m| (m.name.as_str(), m)).collect())
        .unwrap_or_default();
    let top_module = inputs.circuit.and_then(|pkg| {
        pkg.modules
            .iter()
            .find(|m| m.name == pkg.top)
            .or_else(|| pkg.modules.first())
    });

    let cell_by_name: BTreeMap<&str, &Geometry> = inputs
        .cells
        .map(|lib| {
            lib.cells
                .iter()
                .filter_map(|c| match &c.body {
                    Some(cell::Body::Geometry(g)) => Some((c.name.as_str(), g.as_ref())),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    let top_geom = inputs.cells.and_then(|lib| {
        cell_by_name
            .get(lib.top.as_str())
            .copied()
            .or_else(|| cell_by_name.values().next().copied())
    });

    // 1. Collect Nets & port metadata.
    let mut net_names: BTreeSet<String> = BTreeSet::new();
    let mut port_meta: BTreeMap<String, (String, String, String)> = BTreeMap::new();
    if let Some(mod_) = top_module {
        for p in &mod_.ports {
            net_names.insert(p.name.clone());
            let role = match p.role.as_known() {
                Some(port::Role::SUPPLY) => "PWR",
                Some(port::Role::GROUND) => "GND",
                Some(port::Role::BIAS) => "BIAS",
                Some(port::Role::CLOCK) => "CLK",
                _ => "SIG",
            };
            let dir = match p.direction.as_known() {
                Some(port::Direction::INPUT) => "IN",
                Some(port::Direction::OUTPUT) => "OUT",
                Some(port::Direction::INOUT) => "IO",
                _ => "",
            };
            let edge = match p.edge.as_known() {
                Some(port::Edge::TOP) => "top",
                Some(port::Edge::BOTTOM) => "bottom",
                Some(port::Edge::LEFT) => "left",
                Some(port::Edge::RIGHT) => "right",
                _ => "",
            };
            port_meta.insert(
                p.name.clone(),
                (role.to_owned(), dir.to_owned(), edge.to_owned()),
            );
        }
        if let Some(module::Body::Netlist(nl)) = &mod_.body {
            for net in &nl.nets {
                net_names.insert(net.clone());
            }
        }
    }
    if let Some(geom) = top_geom {
        for pin in &geom.pins {
            if !pin.net.is_empty() {
                net_names.insert(pin.net.clone());
            }
        }
        for s in &geom.shapes {
            if !s.net.is_empty() && !s.net.contains('/') && !is_well_layer(&s.layer) {
                net_names.insert(s.net.clone());
            }
        }
    }

    let mut ordered_nets: Vec<String> = net_names.into_iter().collect();
    ordered_nets.sort_by_key(|name| {
        let rank = match port_meta.get(name).map(|(r, _, _)| r.as_str()) {
            Some("PWR") => 0,
            Some("GND") => 1,
            Some("SIG") => 2,
            Some("CLK") => 3,
            Some("BIAS") => 4,
            _ => 5,
        };
        (rank, name.clone())
    });
    let net_index: BTreeMap<String, usize> = ordered_nets
        .iter()
        .enumerate()
        .map(|(i, n)| (n.clone(), i))
        .collect();
    let mut nets: Vec<NetItem> = ordered_nets
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let (role, direction, edge) = port_meta
                .get(name)
                .cloned()
                .unwrap_or_else(|| ("INT".to_owned(), String::new(), String::new()));
            NetItem {
                name: name.clone(),
                role,
                direction,
                edge,
                color: net_accent_color(i, name),
                mate: String::new(),
                rules: Vec::new(),
                devices: Vec::new(),
            }
        })
        .collect();

    // 2. Collect schematic Devices, Instances, and Intents.
    let mut devices: Vec<DeviceItem> = Vec::new();
    let mut device_index: BTreeMap<String, usize> = BTreeMap::new();
    let mut matched_devices: BTreeSet<String> = BTreeSet::new();
    let mut dev_mate: BTreeMap<String, String> = BTreeMap::new();

    if let Some(mod_) = top_module
        && let Some(module::Body::Netlist(nl)) = &mod_.body
    {
        for it in &nl.intents {
            match &it.kind {
                Some(intent::Kind::Match(mg)) => {
                    for m in &mg.members {
                        matched_devices.insert(m.clone());
                    }
                }
                Some(intent::Kind::Symmetry(sp)) => {
                    dev_mate.insert(sp.a.clone(), sp.b.clone());
                    dev_mate.insert(sp.b.clone(), sp.a.clone());
                }
                Some(intent::Kind::Mirrored(mp)) => {
                    dev_mate.insert(mp.a.clone(), mp.b.clone());
                    dev_mate.insert(mp.b.clone(), mp.a.clone());
                }
                Some(intent::Kind::Sensitive(s)) => {
                    if let Some(&ni) = net_index.get(&s.net) {
                        nets[ni].rules.push("sensitive".to_owned());
                    }
                }
                Some(intent::Kind::Aggressor(a)) => {
                    if let Some(&ni) = net_index.get(&a.net) {
                        nets[ni].rules.push("aggressor".to_owned());
                    }
                }
                Some(intent::Kind::SpeedCritical(sc)) => {
                    if let Some(&ni) = net_index.get(&sc.net) {
                        nets[ni].rules.push("speed_critical".to_owned());
                    }
                }
                Some(intent::Kind::ResistanceCritical(rc)) => {
                    if let Some(&ni) = net_index.get(&rc.net) {
                        nets[ni].rules.push("resistance_critical".to_owned());
                    }
                }
                _ => {}
            }
        }
        for dev in &nl.devices {
            let (kind, summary, dev_nets, detail) = describe_device(dev);
            let idx = devices.len();
            for n in &dev_nets {
                if let Some(&ni) = net_index.get(n)
                    && !nets[ni].devices.contains(&dev.name)
                {
                    nets[ni].devices.push(dev.name.clone());
                }
            }
            device_index.insert(dev.name.clone(), idx);
            devices.push(DeviceItem {
                name: dev.name.clone(),
                kind,
                summary,
                row: String::new(),
                nets: dev_nets,
                mate: dev_mate.get(&dev.name).cloned().unwrap_or_default(),
                matched: matched_devices.contains(&dev.name),
                l_box: [0.0; 4],
                p_box: [0.0; 4],
                detail,
            });
        }
        for inst in &nl.instances {
            let idx = devices.len();
            let inst_nets: Vec<String> = inst
                .connections
                .iter()
                .map(|c| c.net.clone())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            for n in &inst_nets {
                if let Some(&ni) = net_index.get(n)
                    && !nets[ni].devices.contains(&inst.name)
                {
                    nets[ni].devices.push(inst.name.clone());
                }
            }
            device_index.insert(inst.name.clone(), idx);
            devices.push(DeviceItem {
                name: inst.name.clone(),
                kind: "CELL".to_owned(),
                summary: inst.module.clone(),
                row: String::new(),
                nets: inst_nets,
                mate: dev_mate.get(&inst.name).cloned().unwrap_or_default(),
                matched: matched_devices.contains(&inst.name),
                l_box: [0.0; 4],
                p_box: [0.0; 4],
                detail: format!(
                    "Child block instance {} ({}) with {} port connections.",
                    inst.name,
                    inst.module,
                    inst.connections.len()
                ),
            });
        }
    }

    if let Some(geom) = top_geom {
        for sc in &geom.single_cuts {
            for n in &sc.nets {
                if let Some(&ni) = net_index.get(n)
                    && !nets[ni].rules.iter().any(|r| r == "single_cuts")
                {
                    nets[ni].rules.push("single_cuts".to_owned());
                }
            }
        }
    }

    // 3. Collect exact physical shapes for Nets & Devices from `top_geom` and
    //    recursively placed child cells.
    let (raw_shapes, dev_p_bounds) = if let Some(geom) = top_geom {
        collect_mask_highlights(
            geom,
            top_module,
            &cell_by_name,
            &module_by_name,
            &net_index,
            &device_index,
            inputs.pdk_layers,
            &[],
            &BTreeSet::new(),
        )
    } else {
        (Vec::new(), BTreeMap::new())
    };

    for (di, b) in dev_p_bounds {
        if let Some(dev) = devices.get_mut(di) {
            dev.l_box = b;
            dev.p_box = b;
        }
    }

    let mut used_layers: BTreeSet<String> = BTreeSet::new();
    for shape in &raw_shapes {
        used_layers.insert(shape.layer.clone());
    }
    let palette = layers::resolve(&used_layers, inputs.pdk_layers, inputs.layer_properties)?;
    let mask_polys = union_mask_raw_shapes(&raw_shapes, &palette, inputs.pdk_layers);
    let top_cell = top_cell_name(inputs.cells);
    let instances = top_geom.map(collect_instances).unwrap_or_default();
    let (ports, port_groups) = collect_ports(top_module, top_geom, &net_index);

    Ok(Scene {
        title: inputs.title.to_owned(),
        pdk: inputs.pdk_name.to_owned(),
        top_cell,
        has_interface: false,
        has_logical: false,
        has_proportional: false,
        has_finished_mask: top_geom.is_some(),
        unit_um_per_nm: 1e-3,
        l_extent: inputs.gds_extent_nm,
        p_extent: inputs.gds_extent_nm,
        cell_l: inputs.gds_extent_nm,
        cell_p: inputs.gds_extent_nm,
        palette,
        interface: None,
        child_boundaries: Vec::new(),
        frames: Vec::new(),
        row_groups: Vec::new(),
        axes: Vec::new(),
        col_headers: Vec::new(),
        track_headers: Vec::new(),
        row_headers: Vec::new(),
        gap_labels: Vec::new(),
        vias: Vec::new(),
        morph_rects: Vec::new(),
        l_polys: Vec::new(),
        p_polys: Vec::new(),
        l_merged: Vec::new(),
        p_merged: Vec::new(),
        mask_polys,
        devices,
        nets,
        ports,
        port_groups,
        instances,
        statements: Vec::new(),
        entities: Vec::new(),
        labels: Vec::new(),
        limits: Vec::new(),
        stats: SummaryStats::default(),
    })
}

pub(super) fn union_mask_raw_shapes(
    raw_shapes: &[MaskRawShape],
    palette: &Palette,
    pdk_layers: Option<&PdkLayers>,
) -> Vec<UnionPoly> {
    let rects: Vec<MorphRect> = raw_shapes
        .iter()
        .filter_map(|shape| {
            let gds_key = pdk_layers.and_then(|p| p.named.get(&shape.layer).copied());
            let li = match palette.by_name.get(&shape.layer).copied() {
                Some(i) => i,
                None if gds_key.is_some() => 0,
                None => return None,
            };
            let group = if let Some(ni) = shape.net {
                10_000 + ni
            } else if let Some(di) = shape.device {
                40_000 + di
            } else {
                0
            };
            Some(MorphRect {
                layer: li,
                l: shape.rect,
                p: shape.rect,
                net: shape.net,
                device: shape.device,
                entity: None,
                group,
                gds_key,
            })
        })
        .collect();
    union_morph_rects(&rects, true, 1.0, false)
}

#[cfg(test)]
mod tests {
    use cell_rust_proto::ledare::{Cell, Geometry, Library, Placement, Rect};

    use super::{CellTransform, collect_instances, top_cell_name};

    #[test]
    fn cell_transform_mirrors_rotates_translates_and_composes() {
        let t = CellTransform {
            x: 2000,
            y: 1000,
            rotation: 90,
            mirror: true,
        };
        let r = Rect {
            x0: 100,
            y0: 200,
            x1: 500,
            y1: 400,
            ..Default::default()
        };
        assert_eq!(t.rect(&r), [2200.0, 1100.0, 2400.0, 1500.0]);

        let inner = CellTransform {
            x: 10,
            y: 20,
            rotation: 90,
            mirror: false,
        };
        let composed = inner.then(t);
        let p = inner.point(5, 7);
        assert_eq!(composed.point(5, 7), t.point(p.0, p.1));
    }

    #[test]
    fn collect_instances_emits_top_level_placements_and_normalizes_rotation() {
        let top = Geometry {
            placements: vec![
                Placement {
                    name: "X1".to_owned(),
                    cell: "mid".to_owned(),
                    x: 2000,
                    y: 1000,
                    rotation: -270,
                    mirror: true,
                    ..Default::default()
                },
                Placement {
                    name: "X2".to_owned(),
                    cell: "leaf".to_owned(),
                    x: 5000,
                    y: 0,
                    rotation: 0,
                    mirror: false,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let instances = collect_instances(&top);
        assert_eq!(instances.len(), 2);

        assert_eq!(instances[0].path, "X1");
        assert_eq!(instances[0].cell, "mid");
        assert_eq!(
            (
                instances[0].x,
                instances[0].y,
                instances[0].rotation,
                instances[0].mirror
            ),
            (2000, 1000, 90, true)
        );

        assert_eq!(instances[1].path, "X2");
        assert_eq!(instances[1].cell, "leaf");
        assert_eq!(
            (
                instances[1].x,
                instances[1].y,
                instances[1].rotation,
                instances[1].mirror
            ),
            (5000, 0, 0, false)
        );

        let lib_named = Library {
            top: "my_top".to_owned(),
            cells: vec![Cell {
                name: "other".to_owned(),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(top_cell_name(Some(&lib_named)), "my_top");

        let lib_fallback = Library {
            top: String::new(),
            cells: vec![Cell {
                name: "first_cell".to_owned(),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(top_cell_name(Some(&lib_fallback)), "first_cell");
        assert_eq!(top_cell_name(None), "");
    }
}
