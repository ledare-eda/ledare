// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Scene assembly for the routing view: reads Ledare's expansion (`Expanded`),
//! placed rows (`Rows`, initial and optionally lowered), optional lowering
//! result (`Drawn`), declarations, statements, schematic circuit, finished
//! cells, source text, PDK descriptor and `.lyp`, and builds a complete
//! Logical + Proportional + Mask scene ready for Canvas 2D rendering.

pub mod child_boundary;
pub mod interface;
mod mask;
mod netlist;
mod overlays;
mod routing;
mod rows;
mod statements;
mod transistors;
mod types;

pub use child_boundary::{
    ChildAbuttingEdge, ChildBoundaryScene, ChildDesignatedStrip, ChildLandmarkItem,
    ChildLineAtTick, ChildMatingEndItem, ChildPortItem, ChildSiteAttachment, ChildSiteItem,
    ContinuedRouteItem, ContinuedRoutePiece, PhysicalDetailIndicator,
};
pub use interface::{
    AbuttingEdgeItem, AttachmentEventItem, CounterexampleItem, DesignatedStripItem, FeedPolicyRow,
    InspectorFields, InterfaceBuildOptions, InterfaceDiagnosticItem, InterfaceGuaranteeItem,
    InterfaceLandmarkItem, InterfacePortGroupItem, InterfacePortItem, InterfaceScene,
    InterfaceSiteItem, InternalNetCheckItem, LineAtTickItem, MatingEndMarkItem,
    MeasuredWitnessItem, MissingFeedItem, SelectionIdentity, SharedSourceLink, SideChoiceCoverage,
    SideCoverageItem, SiteOriginItem, build_interface_scene, hit_test_loops, hit_test_site,
};
pub use mask::{MaskInputs, build_mask_scene};
pub use types::{
    AxisItem, ColHeaderItem, DeviceItem, EntityItem, FrameBox, GapLabelItem, Inputs, InstanceItem,
    InterfaceOnlyInputs, LabelItem, MorphRect, NetItem, OverlayKind, PortGroupItem, PortItem,
    PortPinRect, RangeAxes, RowGroupItem, RowHeaderItem, Scene, StatementItem, SummaryStats,
    TrackHeaderItem, UnionPoly, ViaGlyphItem,
};

use std::collections::{BTreeMap, BTreeSet};

use cell_rust_proto::ledare::{Geometry, cell};
use circuit_rust_proto::ledare::Module;
use graph_rust_proto::ledare::routing::{Graph, node};
use placed_rust_proto::ledare::rows::Rows;

use crate::layers::{self, Palette};
use crate::logical::{self, LogicalLayout, RowKind};
use routing::cut_layer_between;
use statements::{byte_to_line, compute_line_starts};
use types::MaskRawShape;

/// Read-only indexed inputs shared across all scene-building phases.
pub(super) struct SceneInput<'a> {
    pub(super) inputs: &'a Inputs<'a>,
    pub(super) graph: &'a Graph,
    pub(super) rows_prop: &'a Rows,
    pub(super) has_proportional: bool,
    pub(super) logical: LogicalLayout,
    pub(super) line_starts: Vec<usize>,
    pub(super) origin_by_name: BTreeMap<&'a str, &'a expansion_rust_proto::ledare::stick::Origin>,
    pub(super) track_wire_start: BTreeMap<&'a str, u32>,
    pub(super) module_by_name: BTreeMap<&'a str, &'a Module>,
    pub(super) top_module: Option<&'a Module>,
    pub(super) cell_by_name: BTreeMap<&'a str, &'a Geometry>,
    pub(super) top_geom: Option<&'a Geometry>,
    pub(super) palette: Palette,
    pub(super) prop_points: BTreeMap<String, (f64, f64)>,
    pub(super) prop_pins: BTreeMap<&'a str, &'a cell_rust_proto::ledare::Shape>,
    pub(super) prop_row_by_name: BTreeMap<&'a str, &'a placed_rust_proto::ledare::rows::Row>,
    pub(super) prop_obj_rect: BTreeMap<String, [f64; 4]>,
    pub(super) resolved_children: Vec<child_boundary::ResolvedChildPlacement<'a>>,
    pub(super) resolved_children_by_inst:
        BTreeMap<String, child_boundary::ResolvedChildPlacement<'a>>,
}

impl<'a> SceneInput<'a> {
    fn new(inputs: &'a Inputs<'a>, graph: &'a Graph) -> Result<Self, String> {
        let rows_prop = inputs.rows_lowered.unwrap_or(inputs.rows_initial);
        let has_proportional = inputs.drawn.is_some() || inputs.rows_lowered.is_some();

        // Extract schematic module map & finished cell hierarchy early so
        // placed child interface boundaries participate in logical placement.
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

        let (resolved_children, logical_child_inputs) = child_boundary::prepare_child_placements(
            inputs.child_interfaces,
            inputs.expanded,
            inputs.rows_initial,
            rows_prop,
            inputs.declarations,
            top_module,
            top_geom,
            inputs.drawing_bindings,
        );
        let resolved_children_by_inst: BTreeMap<
            String,
            child_boundary::ResolvedChildPlacement<'a>,
        > = resolved_children
            .iter()
            .cloned()
            .map(|rc| (rc.instance.clone(), rc))
            .collect();

        let logical = logical::place_with_children(
            inputs.expanded,
            inputs.rows_initial,
            inputs.declarations,
            &logical_child_inputs,
        );
        let row_kinds = logical::classify_rows(inputs.rows_initial, inputs.declarations);

        // Line-offset lookup for source locations (`Origin.start` -> `file:line`).
        let line_starts = compute_line_starts(inputs.source_text.unwrap_or(""));
        let origin_by_name: BTreeMap<&str, &expansion_rust_proto::ledare::stick::Origin> = inputs
            .expanded
            .provenance
            .iter()
            .map(|o| (o.name.as_str(), o))
            .collect();

        // Map expanded track label -> first wire's source offset (for `.stk` provenance).
        let mut track_wire_start: BTreeMap<&str, u32> = BTreeMap::new();
        for frame in &inputs.expanded.frames {
            for tr in &frame.tracks {
                if let Some(w) = tr.wires.first() {
                    track_wire_start.insert(tr.label.as_str(), w.start);
                }
            }
        }

        // Collect every logical layer name referenced anywhere in rows, graph, or
        // drawn shapes so `Palette` resolves all of them via the PDK & `.lyp`.
        let mut used_layers: BTreeSet<String> = BTreeSet::new();
        for s in &rows_prop.shapes {
            if !s.layer.is_empty() {
                used_layers.insert(s.layer.clone());
            }
        }
        for s in &inputs.rows_initial.shapes {
            if !s.layer.is_empty() {
                used_layers.insert(s.layer.clone());
            }
        }
        for seg in &graph.segments {
            if !seg.layer.is_empty() {
                used_layers.insert(seg.layer.clone());
            }
        }
        for n in &graph.nodes {
            match &n.kind {
                Some(node::Kind::Via(v)) => {
                    if !v.bottom.is_empty() {
                        used_layers.insert(v.bottom.clone());
                    }
                    if !v.top.is_empty() {
                        used_layers.insert(v.top.clone());
                    }
                    if let Some(cut) = cut_layer_between(&v.bottom, &v.top) {
                        used_layers.insert(cut.to_owned());
                    }
                }
                Some(node::Kind::Junction(j)) if !j.layer.is_empty() => {
                    used_layers.insert(j.layer.clone());
                }
                Some(node::Kind::Boundary(b)) if !b.layer.is_empty() => {
                    used_layers.insert(b.layer.clone());
                }
                _ => {}
            }
        }
        if let Some(drawn) = inputs.drawn {
            for owned in &drawn.shapes {
                if let Some(s) = owned.shape.as_option()
                    && !s.layer.is_empty()
                {
                    used_layers.insert(s.layer.clone());
                }
            }
        }
        if let Some(iface) = inputs.physical_interface {
            for p in &iface.ports {
                for s in &p.sites {
                    if !s.layer.is_empty() {
                        used_layers.insert(s.layer.clone());
                    }
                }
            }
        }
        if let Some(child_map) = inputs.child_interfaces {
            for ci in child_map.values() {
                for p in &ci.ports {
                    for s in &p.sites {
                        if !s.layer.is_empty() {
                            used_layers.insert(s.layer.clone());
                        }
                    }
                }
            }
        }
        if row_kinds.values().any(|&k| k == RowKind::Transistors) {
            used_layers.insert("diff".to_owned());
            used_layers.insert("poly".to_owned());
            used_layers.insert("m1".to_owned());
        }
        if row_kinds.values().any(|&k| k == RowKind::Taps) {
            used_layers.insert("tap".to_owned());
            used_layers.insert("m1".to_owned());
        }
        if row_kinds.values().any(|&k| k == RowKind::Instances)
            || top_geom.is_some_and(|g| !g.placements.is_empty())
        {
            used_layers.insert("cell".to_owned());
        }
        if used_layers.is_empty() {
            used_layers.insert("m1".to_owned());
        }

        let palette = layers::resolve(&used_layers, inputs.pdk_layers, inputs.layer_properties)?;

        // Build lowered point map from `Drawn.points`.
        let mut prop_points: BTreeMap<String, (f64, f64)> = BTreeMap::new();
        if let Some(drawn) = inputs.drawn {
            for pt in &drawn.points {
                prop_points.insert(pt.name.clone(), (pt.x as f64, pt.y as f64));
            }
        }
        let prop_pins: BTreeMap<&str, &cell_rust_proto::ledare::Shape> = rows_prop
            .pins
            .iter()
            .filter_map(|p| Some((p.name.as_str(), p.shape.as_option()?)))
            .collect();
        for n in &graph.nodes {
            if let Some(node::Kind::Pin(p)) = &n.kind
                && !prop_points.contains_key(&p.name)
                && let Some(shape) = prop_pins.get(p.source.as_str())
                && let Some(r) = shape.rect.as_option()
            {
                prop_points.insert(
                    p.name.clone(),
                    ((r.x0 + r.x1) as f64 * 0.5, (r.y0 + r.y1) as f64 * 0.5),
                );
            }
        }

        // Build proportional row envelope and object/anchor maps.
        let prop_row_by_name: BTreeMap<&str, &placed_rust_proto::ledare::rows::Row> = rows_prop
            .rows
            .iter()
            .map(|r| (r.name.as_str(), r))
            .collect();
        let mut prop_obj_rect: BTreeMap<String, [f64; 4]> = BTreeMap::new();
        for obj in &rows_prop.objects {
            if let Some(r) = obj.rect.as_option() {
                prop_obj_rect.insert(
                    obj.name.clone(),
                    [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64],
                );
            }
        }
        for pin in &rows_prop.pins {
            if let Some(s) = pin.shape.as_option()
                && let Some(r) = s.rect.as_option()
            {
                prop_obj_rect.entry(pin.name.clone()).or_insert([
                    r.x0 as f64,
                    r.y0 as f64,
                    r.x1 as f64,
                    r.y1 as f64,
                ]);
            }
        }
        for r in &rows_prop.rows {
            if let Some(e) = r.envelope.as_option() {
                prop_obj_rect.entry(format!("row.{}", r.name)).or_insert([
                    e.x0 as f64,
                    e.y0 as f64,
                    e.x1 as f64,
                    e.y1 as f64,
                ]);
            }
        }
        Ok(Self {
            inputs,
            graph,
            rows_prop,
            has_proportional,
            logical,
            line_starts,
            origin_by_name,
            track_wire_start,
            module_by_name,
            top_module,
            cell_by_name,
            top_geom,
            palette,
            prop_points,
            prop_pins,
            prop_row_by_name,
            prop_obj_rect,
            resolved_children,
            resolved_children_by_inst,
        })
    }

    pub(super) fn format_loc(&self, start: u32) -> String {
        if self.inputs.source_name.is_empty() || self.inputs.source_text.is_none() {
            return String::new();
        }
        let line = byte_to_line(&self.line_starts, start as usize);
        format!("{}:{line}", self.inputs.source_name)
    }

    pub(super) fn format_origin(&self, o: &expansion_rust_proto::ledare::stick::Origin) -> String {
        let base = self.format_loc(o.start);
        if o.callers.is_empty() || base.is_empty() {
            return base;
        }
        let stack: Vec<String> = o
            .callers
            .iter()
            .take(3)
            .map(|c| {
                let line = byte_to_line(&self.line_starts, c.start as usize);
                format!(":{line}")
            })
            .collect();
        format!("{base} (via {})", stack.join(" <- "))
    }

    pub(super) fn layer_idx(&self, name: &str) -> usize {
        self.palette
            .by_name
            .get(name)
            .copied()
            .or_else(|| self.palette.by_name.get("m1").copied())
            .unwrap_or(0)
    }

    pub(super) fn gds_key(&self, name: &str) -> Option<(i32, i32)> {
        self.inputs
            .pdk_layers
            .and_then(|p| p.named.get(name).copied())
    }
}

/// Builds the complete [`Scene`] from `inputs`.
///
/// # Errors
///
/// Returns an error if layer resolution via KLayout's `.lyp` fails.
pub fn build(inputs: &Inputs<'_>) -> Result<Scene, String> {
    let graph = inputs
        .expanded
        .graph
        .as_option()
        .cloned()
        .unwrap_or_default();
    let ctx = SceneInput::new(inputs, &graph)?;
    let mut netlist = netlist::collect(&ctx);
    let mut geom = rows::build(&ctx, &mut netlist);
    let routing_out = routing::build(&ctx, &netlist, &mut geom);
    overlays::attach_constraint_overlays(
        &ctx.logical,
        &ctx.prop_points,
        &ctx.prop_obj_rect,
        &routing_out.track_prop_y,
        &routing_out.col_prop_x,
        geom.cell_l,
        geom.cell_p,
        &geom.entity_by_name,
        &mut geom.entities,
    );
    let (statements, stats) = statements::build(&ctx, &mut netlist, &mut geom, &routing_out);

    let interface = if inputs.physical_interface.is_some() || inputs.interface_report.is_some() {
        Some(interface::build_interface_scene(
            &interface::InterfaceBuildOptions {
                interface: inputs.physical_interface,
                drawing_bindings: inputs.drawing_bindings,
                authored_interface: inputs.expanded.authored_interface.as_option(),
                report: inputs.interface_report,
                occurrence_path: inputs.private_subcell.unwrap_or(""),
                is_private_subcell: inputs.private_subcell.is_some(),
                enclosing_wiring_check: inputs.enclosing_wiring_check,
                title_fallback: inputs.title,
                pdk_fallback: inputs.pdk_name,
            },
        ))
    } else {
        None
    };

    let child_boundaries = child_boundary::build_child_boundaries(
        &ctx.resolved_children,
        &ctx.logical,
        ctx.graph,
        inputs.drawn,
        inputs.drawing_bindings,
        inputs.interface_report,
        &netlist.net_index,
        &ctx.prop_points,
        &ctx.prop_pins,
        inputs.pdk_layers,
    );
    overlays::attach_child_boundary_overlays(
        &child_boundaries,
        &geom.entity_by_name,
        &mut geom.entities,
    );

    let has_proportional = ctx.has_proportional;
    let top_module = ctx.top_module;
    let top_geom = ctx.top_geom;
    let cell_by_name = &ctx.cell_by_name;
    let module_by_name = &ctx.module_by_name;
    let palette = &ctx.palette;
    let netlist::NetlistData {
        net_index,
        nets,
        devices,
        device_index,
        ..
    } = netlist;
    let net_index = &net_index;
    let device_index = &device_index;
    let rows::SceneGeom {
        morph_rects,
        prop_only_rects,
        entities,
        labels,
        col_headers,
        track_headers,
        row_headers,
        gap_labels,
        vias,
        frames,
        cell_p,
        cell_l,
        axes,
        passive_mask_shapes,
        passive_mask_devices,
        ..
    } = geom;
    let row_groups = routing_out.row_groups;
    let limits = limit_lines(&ctx.logical);
    // -------------------------------------------------------------------------
    // 7. Orthogonal Rectangle Unions & Clean Tight Extents
    // -------------------------------------------------------------------------
    let l_polys = routing::union_morph_rects(&morph_rects, false, 10.0, true);
    let p_polys =
        routing::union_morph_rects(morph_rects.iter().chain(&prop_only_rects), true, 1.0, true);
    let l_merged = routing::union_morph_rects(&morph_rects, false, 10.0, false);
    let p_merged =
        routing::union_morph_rects(morph_rects.iter().chain(&prop_only_rects), true, 1.0, false);

    // Physical Mask highlight polygons derived from the finished cell hierarchy
    // (`cells.binpb`, including recursively placed child blocks) so switching
    // the full viewer to Mask matches `<block>_<pdk>_gds_view` 1:1. Only pass
    // row-placed passive shapes when lowered rows were supplied; pre-lowering
    // `rows_initial` coordinates must never override finished-cell coordinates.
    let (extra_passive_shapes, extra_passive_devices): (&[MaskRawShape], BTreeSet<usize>) =
        if inputs.rows_lowered.is_some() {
            (&passive_mask_shapes, passive_mask_devices)
        } else {
            (&[], BTreeSet::new())
        };
    let mask_polys = if let Some(geom) = top_geom {
        let (raw_mask_shapes, _) = mask::collect_mask_highlights(
            geom,
            top_module,
            cell_by_name,
            module_by_name,
            net_index,
            device_index,
            inputs.pdk_layers,
            extra_passive_shapes,
            &extra_passive_devices,
        );
        mask::union_mask_raw_shapes(&raw_mask_shapes, palette, inputs.pdk_layers)
    } else {
        Vec::new()
    };

    let mut p_extent = cell_p;
    for mr in morph_rects.iter().chain(&prop_only_rects) {
        p_extent[0] = p_extent[0].min(mr.p[0]);
        p_extent[1] = p_extent[1].min(mr.p[1]);
        p_extent[2] = p_extent[2].max(mr.p[2]);
        p_extent[3] = p_extent[3].max(mr.p[3]);
    }
    for cb in &child_boundaries {
        p_extent[0] = p_extent[0].min(cb.p_outline[0]);
        p_extent[1] = p_extent[1].min(cb.p_outline[1]);
        p_extent[2] = p_extent[2].max(cb.p_outline[2]);
        p_extent[3] = p_extent[3].max(cb.p_outline[3]);
    }
    let pad_x = ((p_extent[2] - p_extent[0]) * 0.025).max(160.0);
    let pad_y = ((p_extent[3] - p_extent[1]) * 0.025).max(160.0);
    p_extent = [
        p_extent[0] - pad_x,
        p_extent[1] - pad_y,
        p_extent[2] + pad_x,
        p_extent[3] + pad_y,
    ];
    let l_extent = [
        cell_l[0] - 8.0,
        cell_l[1] - 8.0,
        cell_l[2] + 8.0,
        cell_l[3] + 8.0,
    ];

    let top_cell = mask::top_cell_name(inputs.cells);
    let instances = top_geom.map(mask::collect_instances).unwrap_or_default();
    let (ports, port_groups) = netlist::collect_ports(top_module, top_geom, net_index);

    let has_interface = interface.is_some();
    Ok(Scene {
        title: inputs.title.to_owned(),
        pdk: inputs.pdk_name.to_owned(),
        top_cell,
        has_interface,
        has_logical: true,
        has_proportional,
        has_finished_mask: top_geom.is_some(),
        unit_um_per_nm: 1e-3,
        l_extent,
        p_extent,
        cell_l,
        cell_p,
        palette: ctx.palette,
        interface,
        child_boundaries,
        frames,
        row_groups,
        axes,
        col_headers,
        track_headers,
        row_headers,
        gap_labels,
        vias,
        morph_rects,
        l_polys,
        p_polys,
        l_merged,
        p_merged,
        mask_polys,
        devices,
        nets,
        ports,
        port_groups,
        instances,
        statements,
        entities,
        labels,
        limits,
        stats,
    })
}

/// Builds a standalone Interface-only (or failed-drawing declaration-only)
/// [`Scene`] from a [`physical_interface_rust_proto::ledare::PhysicalInterface`]
/// and/or [`physical_interface_rust_proto::ledare::InterfaceReport`] alone,
/// requiring no routing IR, cells, or GDS.
///
/// # Errors
///
/// Returns an error if layer resolution via KLayout's `.lyp` fails.
pub fn build_interface_only_scene(inputs: &InterfaceOnlyInputs<'_>) -> Result<Scene, String> {
    let iface_scene = interface::build_interface_scene(&interface::InterfaceBuildOptions {
        interface: inputs.physical_interface,
        drawing_bindings: inputs.drawing_bindings,
        authored_interface: None,
        report: inputs.interface_report,
        occurrence_path: inputs.private_subcell.unwrap_or(""),
        is_private_subcell: inputs.private_subcell.is_some(),
        enclosing_wiring_check: inputs.enclosing_wiring_check,
        title_fallback: inputs.title,
        pdk_fallback: inputs.pdk_name,
    });
    let mut used_layers: BTreeSet<String> = BTreeSet::new();
    for p in &iface_scene.ports {
        for s in &p.sites {
            if !s.layer.is_empty() {
                used_layers.insert(s.layer.clone());
            }
            if let Some(d) = &s.designated
                && !d.layer.is_empty()
            {
                used_layers.insert(d.layer.clone());
            }
            for att in &s.attachments {
                if !att.layer.is_empty() {
                    used_layers.insert(att.layer.clone());
                }
            }
        }
        for row in &p.policy_rows {
            for att in &row.attachments {
                if !att.layer.is_empty() {
                    used_layers.insert(att.layer.clone());
                }
            }
        }
    }
    for chk in &iface_scene.internal_checks {
        for att in &chk.attachments {
            if !att.layer.is_empty() {
                used_layers.insert(att.layer.clone());
            }
        }
    }
    let palette = layers::resolve(&used_layers, inputs.pdk_layers, inputs.layer_properties)?;

    let (cell_box, extent) = if let Some(out) = iface_scene.outline {
        let pad_x = ((out[2] - out[0]) * 0.05).max(120.0);
        let pad_y = ((out[3] - out[1]) * 0.05).max(120.0);
        (
            out,
            [
                out[0] - pad_x,
                out[1] - pad_y,
                out[2] + pad_x,
                out[3] + pad_y,
            ],
        )
    } else {
        // Failed-drawing declaration-only fallback: do not invent geometry.
        ([0.0; 4], [0.0; 4])
    };

    let top_cell = iface_scene.top_cell.clone();
    Ok(Scene {
        title: if inputs.title.is_empty() {
            iface_scene.target_label.clone()
        } else {
            inputs.title.to_owned()
        },
        pdk: if inputs.pdk_name.is_empty() {
            iface_scene.pdk.clone()
        } else {
            inputs.pdk_name.to_owned()
        },
        top_cell,
        has_interface: true,
        has_logical: false,
        has_proportional: false,
        has_finished_mask: false,
        unit_um_per_nm: 1e-3,
        l_extent: extent,
        p_extent: extent,
        cell_l: cell_box,
        cell_p: cell_box,
        palette,
        interface: Some(iface_scene),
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
        mask_polys: Vec::new(),
        devices: Vec::new(),
        nets: Vec::new(),
        ports: Vec::new(),
        port_groups: Vec::new(),
        instances: Vec::new(),
        statements: Vec::new(),
        entities: Vec::new(),
        labels: Vec::new(),
        limits: Vec::new(),
        stats: SummaryStats::default(),
    })
}

/// The summary's lines of what limits the items that the lowering places:
/// each row's gaps to its frame's neighbours, top to bottom, then each
/// track's nearest limits, in the tracks' order.
fn limit_lines(logical: &LogicalLayout) -> Vec<String> {
    let mut lines = Vec::new();
    let mut seen = BTreeSet::new();
    for frame in &logical.frames {
        for rname in &frame.rows_top_down {
            if let Some(row) = logical.rows.get(rname)
                && let Some(g) = &row.gap_below
                && seen.insert((rname.clone(), g.row.clone()))
            {
                lines.push(format!(
                    "gap row `{rname}` to row `{}`: {}",
                    g.row,
                    g.mode.clause()
                ));
            }
        }
    }
    for tname in &logical.track_order {
        if let Some(t) = logical.tracks.get(tname)
            && let Some(yb) = &t.y_bounds
        {
            lines.push(format!(
                "track `{}`: nearest limit {}",
                t.display,
                yb.describe_y()
            ));
        }
    }
    lines
}
