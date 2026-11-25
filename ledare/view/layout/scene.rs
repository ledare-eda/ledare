//! Scene assembly for the routing view: reads Ledare's expansion (`Expanded`),
//! placed rows (`Rows`, initial and optionally lowered), optional lowering
//! result (`Drawn`), declarations, statements, schematic circuit, finished
//! cells, source text, PDK descriptor and `.lyp`, and builds a complete
//! Logical + Proportional scene ready for Canvas 2D rendering.

use std::collections::{BTreeMap, BTreeSet};

use cell_rust_proto::ledare::{Geometry, Library, RelaxationStatement, cell};
use circuit_rust_proto::ledare::{Device, Module, Package, Polarity, device, intent, module, port};
use expansion_rust_proto::ledare::stick::Expanded;
use gds_view::PdkLayers;
use gds_view::lyp::LayerProperties;
use graph_rust_proto::ledare::routing::{
    Graph, boundary, correspondence, node, same_metal, segment,
};
use lowering_rust_proto::ledare::lowering::{Drawn, cut_choice, room_taken};
use placed_rust_proto::ledare::rows::{Rows, contact, gap};
use placement_rust_proto::ledare::rows::{Declarations, declared_row};
use statements_rust_proto::ledare::{Statements, cut_choices, ordered, statement, two_cuts};

use crate::layers::{self, Palette};
use crate::logical::{
    self, AxisBounds, BoundKind, BoundSide, Freedom, LogicalLayout, LogicalRow, RowKind,
};
use crate::union;

/// All optional and required inputs to build a routing [`Scene`].
pub struct Inputs<'a> {
    pub title: &'a str,
    pub pdk_name: &'a str,
    pub expanded: &'a Expanded,
    pub rows_initial: &'a Rows,
    pub rows_lowered: Option<&'a Rows>,
    pub drawn: Option<&'a Drawn>,
    pub declarations: Option<&'a Declarations>,
    pub rows_statements: Option<&'a Statements>,
    pub circuit: Option<&'a Package>,
    pub cells: Option<&'a Library>,
    pub source_name: &'a str,
    pub source_text: Option<&'a str>,
    pub pdk_layers: Option<&'a PdkLayers>,
    pub layer_properties: Option<&'a LayerProperties>,
}

/// One primitive shape that morphs 1:1 between Logical (`l`) and Proportional
/// (`p`) coordinates.
#[derive(Debug, Clone)]
pub struct MorphRect {
    pub layer: usize,
    pub l: [f64; 4],
    pub p: [f64; 4],
    pub net: Option<usize>,
    pub device: Option<usize>,
    pub entity: Option<usize>,
    pub group: usize,
    pub gds_key: Option<(i32, i32)>,
}

/// One orthogonal-unioned polygon rendered cleanly without interior seams at
/// rest (`t = 0` for Logical or `t = 1` for Proportional).
#[derive(Debug, Clone)]
pub struct UnionPoly {
    pub layer: usize,
    pub loops: Vec<Vec<(f64, f64)>>,
    pub net: Option<usize>,
    pub device: Option<usize>,
    pub entity: Option<usize>,
    pub gds_key: Option<(i32, i32)>,
}

/// Schematic device entry for the **Devices** tab and hover attribution.
#[derive(Debug, Clone)]
pub struct DeviceItem {
    pub name: String,
    pub kind: String,
    pub summary: String,
    pub row: String,
    pub nets: Vec<String>,
    pub mate: String,
    pub matched: bool,
    pub l_box: [f64; 4],
    pub p_box: [f64; 4],
    pub detail: String,
}

/// Net entry for the **Nets** tab.
#[derive(Debug, Clone)]
pub struct NetItem {
    pub name: String,
    pub role: String,
    pub direction: String,
    pub edge: String,
    pub color: String,
    pub mate: String,
    pub rules: Vec<String>,
    pub devices: Vec<String>,
}

/// Visual overlay drawn on canvas when hovering or pinning a statement or
/// interactive entity.
#[derive(Debug, Clone)]
pub enum OverlayKind {
    /// Translucent feasible range band (plus optional wider transitive hard
    /// anchor envelope when an immediate bound is a coupled free neighbor).
    RangeBand {
        l: [f64; 4],
        p: [f64; 4],
        hard_l: Option<[f64; 4]>,
        hard_p: Option<[f64; 4]>,
    },
    /// Symmetry axis line (`x0, y0, x1, y1` in L and P) + label.
    Axis {
        l: [f64; 4],
        p: [f64; 4],
        label: String,
    },
    /// Mate connector arc/segment between two mirrored items.
    Mate {
        l: [f64; 4],
        p: [f64; 4],
        label: String,
    },
    /// Hard anchor wall line (`within`, `over`, row/contact anchor) with
    /// outward diagonal hatch ticks (`side = -1` left/top, `+1` right/bottom).
    HardWall {
        l: [f64; 4],
        p: [f64; 4],
        label: String,
        horizontal: bool,
        side: i8,
    },
    /// Free neighbor coupling arrow (`left_of`/`above` between free peers).
    FreeArrow {
        l: [f64; 4],
        p: [f64; 4],
        label: String,
    },
    /// Highlighted bounding box (cleared band, fill exclusion, meet seam,
    /// guard ring, frame boundary, row envelope).
    Band {
        l: [f64; 4],
        p: [f64; 4],
        label: String,
        tone: String,
    },
    /// Point badge (e.g. unpaired pin, via pad side, pin mark).
    Badge {
        l: [f64; 2],
        p: [f64; 2],
        label: String,
        tone: String,
    },
}

/// Statement / constraint / solver choice entry for the **Statements** tab.
#[derive(Debug, Clone)]
pub struct StatementItem {
    pub id: String,
    pub kind: String,
    pub badge: String,
    pub title: String,
    pub source: String,
    pub why: String,
    pub detail: String,
    pub nets: Vec<usize>,
    pub devices: Vec<usize>,
    pub entities: Vec<usize>,
    pub overlays: Vec<OverlayKind>,
}

/// Interactive hit-testable entity on the canvas (row, column, track, via,
/// free end, edge pin).
#[derive(Debug, Clone)]
pub struct EntityItem {
    pub name: String,
    pub kind: String,
    pub title: String,
    pub source: String,
    pub net: Option<usize>,
    pub device: Option<usize>,
    pub layer: Option<usize>,
    pub anchored: Option<bool>,
    pub freedom: String,
    pub l_box: [f64; 4],
    pub p_box: [f64; 4],
    pub detail: String,
    pub held_by: Vec<String>,
    pub left_open: Vec<String>,
    pub prop_note: String,
    pub mates: Vec<usize>,
    pub nbrs: Vec<usize>,
    pub unord: Vec<usize>,
    pub statements: Vec<usize>,
    pub overlays: Vec<OverlayKind>,
}

/// Screen-space label drawn over the canvas with collision avoidance
/// (devices, dummies, contact net labels).
#[derive(Debug, Clone)]
pub struct LabelItem {
    pub text: String,
    pub kind: String,
    pub l: [f64; 2],
    pub p: [f64; 2],
    pub color: String,
    pub layer: Option<usize>,
    pub net: Option<usize>,
    pub device: Option<usize>,
    pub entity: Option<usize>,
    pub priority: u8,
}

/// Frame outline shown as subtle background context.
#[derive(Debug, Clone)]
pub struct FrameBox {
    pub name: String,
    pub l: [f64; 4],
    pub p: [f64; 4],
    pub l_axis_x: f64,
    pub p_axis_x: f64,
}

/// Row-owned track territory box (`{row} + own tracks`).
#[derive(Debug, Clone)]
pub struct RowGroupItem {
    pub label: String,
    pub l: [f64; 4],
    pub p: [f64; 4],
}

/// Always-visible faint dash-dot symmetry axis line.
#[derive(Debug, Clone)]
pub struct AxisItem {
    pub l: [f64; 4],
    pub p: [f64; 4],
}

/// Top column margin header with 3-state freedom glyph and dotted guide line.
#[derive(Debug, Clone)]
pub struct ColHeaderItem {
    pub entity: usize,
    pub name: String,
    pub pin: bool,
    pub freedom: String,
    pub lx: f64,
    pub px: f64,
    pub l_y0: f64,
    pub l_y1: f64,
    pub p_y0: f64,
    pub p_y1: f64,
    pub net: Option<usize>,
    pub layer: Option<usize>,
}

/// Track margin label (outer left margin for frame 0; halo-stroked inline for
/// interior frames).
#[derive(Debug, Clone)]
pub struct TrackHeaderItem {
    pub entity: usize,
    pub name: String,
    pub pin: bool,
    pub margin: bool,
    pub lx: f64,
    pub ly: f64,
    pub px: f64,
    pub py: f64,
    pub frame_lx: f64,
    pub frame_px: f64,
    pub net: Option<usize>,
}

/// Row margin label with colored polarity/kind badge (outer right margin for
/// rightmost/single frame; halo-stroked inline for interior frames).
#[derive(Debug, Clone)]
pub struct RowHeaderItem {
    pub entity: usize,
    pub name: String,
    pub pin: bool,
    pub badge: String,
    pub badge_kind: String,
    pub margin: bool,
    pub lx: f64,
    pub ly: f64,
    pub px: f64,
    pub py: f64,
    pub l_top: f64,
    pub p_top: f64,
}

/// Row gap annotation (`↕ auto` / `gap=0.50 µm`) or inter-frame gap badge.
#[derive(Debug, Clone)]
pub struct GapLabelItem {
    pub l_text: String,
    pub p_text: String,
    pub exact: bool,
    pub vertical: bool,
    pub lx: f64,
    pub ly: f64,
    pub px: f64,
    pub py: f64,
}

/// Static calm informative via, free-end, or edge-triangle glyph.
#[derive(Debug, Clone)]
pub struct ViaGlyphItem {
    pub entity: usize,
    pub kind: String,
    pub free_x: bool,
    pub col_via: bool,
    pub way: String,
    pub no_end_pad: bool,
    pub lx: f64,
    pub ly: f64,
    pub px: f64,
    pub py: f64,
    pub net: Option<usize>,
}

/// Aggregate structural, freedom, and solver-choice counters for static agent
/// summaries ([`crate::summary`]).
#[derive(Debug, Clone, Default)]
pub struct SummaryStats {
    pub row_count: usize,
    pub track_count: usize,
    pub anchored_columns: usize,
    pub slot_columns: usize,
    pub free_columns: usize,
    pub via_count: usize,
    pub segment_count: usize,
    pub unordered_pairs: usize,
    pub unpaired_pins: usize,
    pub rooms_decided: usize,
    pub cuts_kept: usize,
    pub open_orders_taken: usize,
    pub sides_taken: usize,
    pub end_rooms_count: usize,
    pub no_cut_notes: Vec<String>,
}

/// Complete serializable scene for `layout_view.js`.
#[derive(Debug, Clone)]
pub struct Scene {
    pub title: String,
    pub pdk: String,
    pub has_logical: bool,
    pub has_proportional: bool,
    pub has_finished_mask: bool,
    pub unit_um_per_nm: f64,
    pub l_extent: [f64; 4],
    pub p_extent: [f64; 4],
    pub cell_l: [f64; 4],
    pub cell_p: [f64; 4],
    pub palette: Palette,
    pub frames: Vec<FrameBox>,
    pub row_groups: Vec<RowGroupItem>,
    pub axes: Vec<AxisItem>,
    pub col_headers: Vec<ColHeaderItem>,
    pub track_headers: Vec<TrackHeaderItem>,
    pub row_headers: Vec<RowHeaderItem>,
    pub gap_labels: Vec<GapLabelItem>,
    pub vias: Vec<ViaGlyphItem>,
    pub morph_rects: Vec<MorphRect>,
    pub l_polys: Vec<UnionPoly>,
    pub p_polys: Vec<UnionPoly>,
    pub l_merged: Vec<UnionPoly>,
    pub p_merged: Vec<UnionPoly>,
    pub mask_polys: Vec<UnionPoly>,
    pub devices: Vec<DeviceItem>,
    pub nets: Vec<NetItem>,
    pub statements: Vec<StatementItem>,
    pub entities: Vec<EntityItem>,
    pub labels: Vec<LabelItem>,
    pub stats: SummaryStats,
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
    let rows_prop = inputs.rows_lowered.unwrap_or(inputs.rows_initial);
    let has_proportional = inputs.drawn.is_some() || inputs.rows_lowered.is_some();

    let logical = logical::place(inputs.expanded, inputs.rows_initial, inputs.declarations);
    let row_kinds = logical::classify_rows(inputs.rows_initial, inputs.declarations);

    // Line-offset lookup for source locations (`Origin.start` -> `file:line`).
    let line_starts = compute_line_starts(inputs.source_text.unwrap_or(""));
    let origin_by_name: BTreeMap<&str, &expansion_rust_proto::ledare::stick::Origin> = inputs
        .expanded
        .provenance
        .iter()
        .map(|o| (o.name.as_str(), o))
        .collect();
    let format_loc = |start: u32| -> String {
        if inputs.source_text.is_some() && !inputs.source_name.is_empty() {
            let line = byte_to_line(&line_starts, start as usize);
            format!("{}:{line}", inputs.source_name)
        } else {
            String::new()
        }
    };
    let format_origin = |o: &expansion_rust_proto::ledare::stick::Origin| -> String {
        let base = format_loc(o.start);
        if o.callers.is_empty() || base.is_empty() {
            return base;
        }
        let stack: Vec<String> = o
            .callers
            .iter()
            .take(3)
            .map(|c| {
                let line = byte_to_line(&line_starts, c.start as usize);
                format!(":{line}")
            })
            .collect();
        format!("{base} (via {})", stack.join(" <- "))
    };

    // Map expanded track label -> first wire's source offset (for `.stk` provenance).
    let mut track_wire_start: BTreeMap<&str, u32> = BTreeMap::new();
    for frame in &inputs.expanded.frames {
        for tr in &frame.tracks {
            if let Some(w) = tr.wires.first() {
                track_wire_start.insert(tr.label.as_str(), w.start);
            }
        }
    }

    // Extract schematic module map & finished cell hierarchy (for Mask mode
    // physical highlights across child placements as well as top-cell lookup).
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
    let layer_idx = |name: &str| -> usize {
        palette
            .by_name
            .get(name)
            .copied()
            .or_else(|| palette.by_name.get("m1").copied())
            .unwrap_or(0)
    };
    let gds_key = |name: &str| -> Option<(i32, i32)> {
        inputs.pdk_layers.and_then(|p| p.named.get(name).copied())
    };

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

    // -------------------------------------------------------------------------
    // 1. Collect Nets (from schematic module + rows + logical columns/tracks)
    // -------------------------------------------------------------------------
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
    for c in logical.columns.values() {
        if !c.net.is_empty() {
            net_names.insert(c.net.clone());
        }
    }
    for tr in logical.tracks.values() {
        for n in &tr.nets {
            if !n.is_empty() {
                net_names.insert(n.clone());
            }
        }
    }
    for s in &rows_prop.shapes {
        if !s.net.is_empty() {
            net_names.insert(s.net.clone());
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

    // -------------------------------------------------------------------------
    // 2. Collect Schematic Devices & Intents (for the Devices tab)
    // -------------------------------------------------------------------------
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

    let row_devices = collect_row_devices(inputs.declarations, top_geom, rows_prop);
    for (rname, devs) in &row_devices {
        for d in devs {
            if let Some(&di) = device_index.get(d) {
                if devices[di].row.is_empty() {
                    devices[di].row = rname.clone();
                } else if !devices[di].row.split(", ").any(|x| x == rname) {
                    devices[di].row.push_str(", ");
                    devices[di].row.push_str(rname);
                }
            }
        }
    }

    // Detect nwell overlap per row so even blocks without `--circuit` get [P]/[N] badges.
    let nwell_rects_p: Vec<[f64; 4]> = rows_prop
        .shapes
        .iter()
        .filter(|s| s.layer == "nwell")
        .filter_map(|s| s.rect.as_option())
        .map(|r| [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64])
        .collect();

    // -------------------------------------------------------------------------
    // 3. Build Frames, Axes, Rows, Row Headers, Contacts, and Nwell
    // -------------------------------------------------------------------------
    let mut morph_rects: Vec<MorphRect> = Vec::new();
    let mut entities: Vec<EntityItem> = Vec::new();
    let mut entity_by_name: BTreeMap<String, usize> = BTreeMap::new();
    let mut labels: Vec<LabelItem> = Vec::new();
    let mut col_headers: Vec<ColHeaderItem> = Vec::new();
    let mut track_headers: Vec<TrackHeaderItem> = Vec::new();
    let mut row_headers: Vec<RowHeaderItem> = Vec::new();
    let mut gap_labels: Vec<GapLabelItem> = Vec::new();
    let mut vias: Vec<ViaGlyphItem> = Vec::new();
    let mut next_group = 1usize;

    let multi_frame = logical.frames.len() > 1;
    let first_frame_key = logical
        .frames
        .first()
        .map(|f| f.name.clone())
        .unwrap_or_default();
    let last_frame_key = logical
        .frames
        .last()
        .map(|f| f.name.clone())
        .unwrap_or_default();

    let mut frames: Vec<FrameBox> = Vec::new();
    let mut frame_p_by_key: BTreeMap<String, [f64; 4]> = BTreeMap::new();
    let mut frame_l_by_key: BTreeMap<String, [f64; 4]> = BTreeMap::new();
    for (idx, lf) in logical.frames.iter().enumerate() {
        let (p_box, p_axis_x) = if let Some(pf) = rows_prop.frames.get(idx) {
            let env = pf.envelope.as_option().or(pf.extent.as_option());
            if let Some(e) = env {
                (
                    [e.x0 as f64, e.y0 as f64, e.x1 as f64, e.y1 as f64],
                    pf.offset as f64,
                )
            } else {
                ([lf.x0, lf.y0, lf.x1, lf.y1], lf.axis_x)
            }
        } else {
            let b = rows_envelope(rows_prop).unwrap_or([lf.x0, lf.y0, lf.x1, lf.y1]);
            (b, lf.centre_nm.unwrap_or((b[0] + b[2]) * 0.5))
        };
        frame_l_by_key.insert(lf.name.clone(), [lf.x0, lf.y0, lf.x1, lf.y1]);
        frame_p_by_key.insert(lf.name.clone(), p_box);
        frames.push(FrameBox {
            name: if !lf.label.is_empty() {
                lf.label.clone()
            } else {
                lf.name.clone()
            },
            l: [lf.x0, lf.y0, lf.x1, lf.y1],
            p: p_box,
            l_axis_x: lf.axis_x,
            p_axis_x,
        });
    }

    // Proportional cell bounding box (rows + lowered points, cleanly framed).
    let mut cell_p = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for r in &rows_prop.rows {
        if let Some(e) = r.envelope.as_option() {
            cell_p[0] = cell_p[0].min(e.x0 as f64);
            cell_p[1] = cell_p[1].min(e.y0 as f64);
            cell_p[2] = cell_p[2].max(e.x1 as f64);
            cell_p[3] = cell_p[3].max(e.y1 as f64);
        }
    }
    for &(px, py) in prop_points.values() {
        cell_p[0] = cell_p[0].min(px);
        cell_p[1] = cell_p[1].min(py);
        cell_p[2] = cell_p[2].max(px);
        cell_p[3] = cell_p[3].max(py);
    }
    if !cell_p[0].is_finite() {
        cell_p = logical.cell_box;
    } else {
        cell_p = [
            cell_p[0] - 240.0,
            cell_p[1] - 240.0,
            cell_p[2] + 240.0,
            cell_p[3] + 240.0,
        ];
    }
    let cell_l = logical.cell_box;

    // Always-visible faint dash-dot symmetry axis line(s).
    let mut axes: Vec<AxisItem> = Vec::new();
    for (idx, lf) in logical.frames.iter().enumerate() {
        if lf.has_axis {
            let p_ax = lf
                .centre_nm
                .or_else(|| frames.get(idx).map(|f| f.p_axis_x))
                .unwrap_or(0.0);
            let pf = frames
                .get(idx)
                .map_or(cell_p, |f| [f.p[0], f.p[1], f.p[2], f.p[3]]);
            axes.push(AxisItem {
                l: [lf.axis_x, cell_l[1] - 6.0, lf.axis_x, cell_l[3] + 6.0],
                p: [
                    p_ax,
                    pf[1].min(cell_p[1]) - 180.0,
                    p_ax,
                    pf[3].max(cell_p[3]) + 180.0,
                ],
            });
        }
    }

    // Emit Rows (Transistors with piecewise-linear Logical X & per-finger
    // attribution, Taps, Capacitors, Resistors, Diodes, Child Cells).
    //
    // Build a lookup from row name -> exact placed shapes from `rows_prop.shapes`
    // (via `rows_prop.owners`) so Proportional mode renders true lowered silicon
    // geometry (channel lengths, poly overhangs & gate straps, split diffusions,
    // tap heights, row metal straps, and passive plates/bodies) instead of
    // synthetic approximations.
    let mut shape_owner: BTreeMap<usize, &str> = BTreeMap::new();
    for o in &rows_prop.owners {
        if o.shape >= 0 {
            shape_owner.insert(o.shape as usize, o.row.as_str());
        }
    }
    let mut row_shapes_by_name: BTreeMap<&str, Vec<&cell_rust_proto::ledare::Shape>> =
        BTreeMap::new();
    let mut unowned_taps: Vec<&cell_rust_proto::ledare::Shape> = Vec::new();
    for (idx, sh) in rows_prop.shapes.iter().enumerate() {
        if let Some(&rname) = shape_owner.get(&idx) {
            row_shapes_by_name.entry(rname).or_default().push(sh);
        } else if sh.layer == "tap" {
            unowned_taps.push(sh);
        }
    }

    // Extra Proportional-only shapes (e.g. poly gate straps, row M1 jumpers,
    // `$native_join` / `$pad_join` bridges) that union into `p_polys`/`p_merged`
    // without cluttering Logical mode or distorting the Logical <-> Proportional
    // 1-to-1 morph.
    let mut prop_only_rects: Vec<MorphRect> = Vec::new();
    let mut passive_mask_shapes: Vec<MaskRawShape> = Vec::new();
    let mut passive_mask_devices: BTreeSet<usize> = BTreeSet::new();

    let mut dev_l_bounds: BTreeMap<usize, [f64; 4]> = BTreeMap::new();
    let mut dev_p_bounds: BTreeMap<usize, [f64; 4]> = BTreeMap::new();

    for (rname, lrow) in &logical.rows {
        let p_row = prop_row_by_name.get(rname.as_str()).copied();
        let p_env = p_row
            .and_then(|r| r.envelope.as_option())
            .map(|e| [e.x0 as f64, e.y0 as f64, e.x1 as f64, e.y1 as f64])
            .unwrap_or([lrow.x0, lrow.y0, lrow.x1, lrow.y1]);
        let l_env = [lrow.x0, lrow.y0, lrow.x1, lrow.y1];

        let origin_key = format!("row.{rname}");
        let src = origin_by_name
            .get(origin_key.as_str())
            .map(|o| format_loc(o.start))
            .unwrap_or_default();
        let kind_str = row_kind_name(lrow.kind);

        let ent_idx = entities.len();
        entity_by_name.insert(format!("row.{rname}"), ent_idx);
        entity_by_name.insert(rname.clone(), ent_idx);

        let row_net = p_row
            .and_then(|r| r.rail.as_option())
            .and_then(|c| c.shape.as_option())
            .and_then(|s| net_index.get(&s.net).copied());

        let rdevs = row_devices.get(rname).cloned().unwrap_or_default();
        let mut held_by = lrow.held_by.clone();
        if !rdevs.is_empty() {
            held_by.insert(0, format!("Holds {}.", rdevs.join(", ")));
        }
        if held_by.is_empty() {
            held_by.push(format!("{kind_str} placed by rows."));
        }
        let mut left_open = lrow.left_open.clone();
        if left_open.is_empty() {
            left_open.push("Vertical gap to adjacent rows chosen by lowering.".to_owned());
        }
        let prop_note = format!(
            "Silicon box: {:.2} × {:.2} µm (y = {:.2}..{:.2} µm).",
            (p_env[2] - p_env[0]) * 1e-3,
            (p_env[3] - p_env[1]) * 1e-3,
            p_env[1] * 1e-3,
            p_env[3] * 1e-3
        );
        let detail = if rdevs.is_empty() {
            format!("{kind_str} `{rname}`. {prop_note}")
        } else {
            format!(
                "{kind_str} `{rname}` holding {}. {prop_note}",
                rdevs.join(", ")
            )
        };

        entities.push(EntityItem {
            name: rname.clone(),
            kind: kind_str.to_owned(),
            title: format!("{kind_str} `{rname}`"),
            source: src,
            net: row_net,
            device: None,
            layer: None,
            anchored: Some(true),
            freedom: "anchored".to_owned(),
            l_box: l_env,
            p_box: p_env,
            detail,
            held_by,
            left_open,
            prop_note,
            mates: Vec::new(),
            nbrs: Vec::new(),
            unord: Vec::new(),
            statements: Vec::new(),
            overlays: Vec::new(),
        });

        // Row header badge (`[P]`, `[N]`, `[C]`, `[R]`, `[D]`, `[X]`, or rail).
        let (badge, badge_kind) = row_badge(
            lrow.kind,
            &rdevs,
            &device_index,
            &devices,
            p_env,
            &nwell_rects_p,
        );
        let on_right_margin = !multi_frame || lrow.frame == last_frame_key;
        let frame_l_box = frame_l_by_key.get(&lrow.frame).copied().unwrap_or(cell_l);
        let frame_p_box = frame_p_by_key.get(&lrow.frame).copied().unwrap_or(cell_p);
        row_headers.push(RowHeaderItem {
            entity: ent_idx,
            name: rname.clone(),
            pin: lrow.pinned,
            badge: badge.to_owned(),
            badge_kind: badge_kind.to_owned(),
            margin: on_right_margin,
            lx: if on_right_margin {
                frame_l_box[2]
            } else {
                l_env[0]
            },
            ly: (l_env[1] + l_env[3]) * 0.5,
            px: if on_right_margin {
                frame_p_box[2]
            } else {
                p_env[0]
            },
            py: (p_env[1] + p_env[3]) * 0.5,
            l_top: l_env[3],
            p_top: p_env[3],
        });

        // Draw row shapes per kind.
        let row_shapes = row_shapes_by_name
            .get(rname.as_str())
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let mut emitted_row_metal: Vec<[f64; 4]> = Vec::new();
        match lrow.kind {
            RowKind::Transistors => {
                emit_transistor_row(
                    rname,
                    lrow,
                    l_env,
                    p_env,
                    ent_idx,
                    p_row,
                    row_shapes,
                    inputs.declarations,
                    top_module,
                    top_geom,
                    &device_index,
                    &net_index,
                    &layer_idx,
                    &gds_key,
                    &mut next_group,
                    &mut morph_rects,
                    &mut prop_only_rects,
                    &mut labels,
                    &mut dev_l_bounds,
                    &mut dev_p_bounds,
                );
            }
            RowKind::Taps => {
                let tap_l = layer_idx("tap");
                let m1_l = layer_idx("m1");
                let g = next_group;
                next_group += 1;
                let cy_l = (l_env[1] + l_env[3]) * 0.5;
                let cy_p = (p_env[1] + p_env[3]) * 0.5;
                let ph = ((p_env[3] - p_env[1]) * 0.42).max(120.0);
                let p_tap = row_shapes
                    .iter()
                    .copied()
                    .chain(unowned_taps.iter().copied())
                    .filter(|s| s.layer == "tap")
                    .filter_map(|s| s.rect.as_option())
                    .map(|r| [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64])
                    .find(|r| {
                        let ry = (r[1] + r[3]) * 0.5;
                        ry >= p_env[1] - 50.0 && ry <= p_env[3] + 50.0
                    })
                    .unwrap_or(p_env);
                morph_rects.push(MorphRect {
                    layer: tap_l,
                    l: [l_env[0], l_env[1] + 2.0, l_env[2], l_env[3] - 2.0],
                    p: p_tap,
                    net: row_net,
                    device: None,
                    entity: Some(ent_idx),
                    group: g,
                    gds_key: gds_key("tap"),
                });
                let p_rail = p_row
                    .and_then(|r| r.rail.as_option())
                    .and_then(|c| c.shape.as_option())
                    .and_then(|s| s.rect.as_option())
                    .map(|r| [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64])
                    .unwrap_or([p_env[0], cy_p - ph * 0.5, p_env[2], cy_p + ph * 0.5]);
                emitted_row_metal.push(p_rail);
                morph_rects.push(MorphRect {
                    layer: m1_l,
                    l: [l_env[0], cy_l - 4.5, l_env[2], cy_l + 4.5],
                    p: p_rail,
                    net: row_net,
                    device: None,
                    entity: Some(ent_idx),
                    group: g,
                    gds_key: gds_key("m1"),
                });
            }
            RowKind::Capacitors => {
                let (cap_name, cap_l) = palette
                    .by_name
                    .get("capm")
                    .map(|&i| ("capm", i))
                    .or_else(|| palette.by_name.get("cap2m").map(|&i| ("cap2m", i)))
                    .or_else(|| palette.by_name.get("m3").map(|&i| ("m3", i)))
                    .unwrap_or_else(|| ("m1", layer_idx("m1")));
                let (bot_name, bot_l) = palette
                    .by_name
                    .get("m3")
                    .map(|&i| ("m3", i))
                    .or_else(|| palette.by_name.get("m4").map(|&i| ("m4", i)))
                    .unwrap_or_else(|| ("m1", layer_idx("m1")));
                let dev_term_p = passive_contact_rects(rname, p_row, &device_index);
                let row_dev_ids: Vec<usize> = rdevs
                    .iter()
                    .filter_map(|d| device_index.get(d).copied())
                    .collect();
                let cap_shapes: Vec<(&cell_rust_proto::ledare::Shape, [f64; 4])> = {
                    let mut v: Vec<_> = row_shapes
                        .iter()
                        .copied()
                        .filter(|s| matches!(s.layer.as_str(), "capm" | "cap2m"))
                        .filter_map(|s| {
                            s.rect
                                .as_option()
                                .map(|r| (s, [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64]))
                        })
                        .collect();
                    v.sort_by(|(_, a), (_, b)| {
                        (a[0] + a[2])
                            .total_cmp(&(b[0] + b[2]))
                            .then_with(|| (a[1] + a[3]).total_cmp(&(b[1] + b[3])))
                    });
                    v
                };
                let plate_metals: Vec<(&cell_rust_proto::ledare::Shape, [f64; 4])> = {
                    let mut v: Vec<_> = row_shapes
                        .iter()
                        .copied()
                        .filter(|s| matches!(s.layer.as_str(), "m3" | "m4" | "m5"))
                        .filter_map(|s| {
                            s.rect
                                .as_option()
                                .map(|r| (s, [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64]))
                        })
                        .collect();
                    v.sort_by(|(_, a), (_, b)| {
                        (a[0] + a[2])
                            .total_cmp(&(b[0] + b[2]))
                            .then_with(|| (a[1] + a[3]).total_cmp(&(b[1] + b[3])))
                    });
                    v
                };
                let g = next_group;
                next_group += 1;

                if !cap_shapes.is_empty() || !plate_metals.is_empty() {
                    let mut cap_owners: Vec<Option<usize>> = Vec::with_capacity(cap_shapes.len());
                    for (idx, &(_, cr)) in cap_shapes.iter().enumerate() {
                        let owner = if row_dev_ids.len() == 1 {
                            Some(row_dev_ids[0])
                        } else {
                            let matched: Vec<usize> = dev_term_p
                                .iter()
                                .filter(|(_, pads)| {
                                    pads.iter().any(|pad| rects_overlap_f64(cr, *pad))
                                })
                                .map(|(&di, _)| di)
                                .collect();
                            if matched.len() == 1 {
                                Some(matched[0])
                            } else if cap_shapes.len() == row_dev_ids.len() {
                                Some(row_dev_ids[idx])
                            } else {
                                None
                            }
                        };
                        cap_owners.push(owner);
                    }

                    // Emit bottom/top plate metals attributed per device.
                    let n_bot = plate_metals.len().max(1);
                    let l_bot_step = (l_env[2] - l_env[0]) / n_bot as f64;
                    for (idx, &(s, pr)) in plate_metals.iter().enumerate() {
                        let owner = if row_dev_ids.len() == 1 {
                            Some(row_dev_ids[0])
                        } else {
                            let mut cand: BTreeSet<usize> = BTreeSet::new();
                            for (&di, pads) in &dev_term_p {
                                if pads.iter().any(|pad| rects_overlap_f64(pr, *pad)) {
                                    cand.insert(di);
                                }
                            }
                            for (ci, &(_, cr)) in cap_shapes.iter().enumerate() {
                                if rects_overlap_f64(pr, cr)
                                    && let Some(di) = cap_owners[ci]
                                {
                                    cand.insert(di);
                                }
                            }
                            if cand.len() == 1 {
                                cand.into_iter().next()
                            } else {
                                None
                            }
                        };
                        let lx0 = lrow.map_x(pr[0]).clamp(l_env[0], l_env[2] - 4.0);
                        let lx1 = lrow.map_x(pr[2]).clamp(lx0 + 4.0, l_env[2]);
                        let lr = if lx1 - lx0 >= 4.0 {
                            [lx0, l_env[1], lx1, l_env[3]]
                        } else {
                            [
                                l_env[0] + idx as f64 * l_bot_step,
                                l_env[1],
                                l_env[0] + (idx + 1) as f64 * l_bot_step,
                                l_env[3],
                            ]
                        };
                        let ni = net_index.get(&s.net).copied();
                        let grp =
                            ni.map_or_else(|| owner.map_or(g, |di| 40_000 + di), |n| 10_000 + n);
                        morph_rects.push(MorphRect {
                            layer: layer_idx(&s.layer),
                            l: lr,
                            p: pr,
                            net: ni,
                            device: owner,
                            entity: Some(ent_idx),
                            group: grp,
                            gds_key: gds_key(&s.layer),
                        });
                        if let Some(di) = owner {
                            union_box(&mut dev_l_bounds, di, lr);
                            union_box(&mut dev_p_bounds, di, pr);
                            passive_mask_shapes.push(MaskRawShape {
                                layer: s.layer.clone(),
                                rect: pr,
                                net: None,
                                device: Some(di),
                            });
                            passive_mask_devices.insert(di);
                        }
                    }

                    // Emit top plates (`capm`/`cap2m`) attributed per device.
                    let n_cap = cap_shapes.len().max(1);
                    let l_cap_step = (l_env[2] - l_env[0]) / n_cap as f64;
                    for (idx, &(s, pr)) in cap_shapes.iter().enumerate() {
                        let owner = cap_owners[idx];
                        let lx0 = lrow.map_x(pr[0]).clamp(l_env[0] + 4.0, l_env[2] - 8.0);
                        let lx1 = lrow.map_x(pr[2]).clamp(lx0 + 4.0, l_env[2] - 4.0);
                        let lr = if lx1 - lx0 >= 4.0 {
                            [lx0, l_env[1] + 6.0, lx1, l_env[3] - 6.0]
                        } else {
                            [
                                l_env[0] + idx as f64 * l_cap_step + 4.0,
                                l_env[1] + 6.0,
                                (l_env[0] + (idx + 1) as f64 * l_cap_step - 4.0)
                                    .max(l_env[0] + idx as f64 * l_cap_step + 8.0),
                                l_env[3] - 6.0,
                            ]
                        };
                        let ni = net_index.get(&s.net).copied();
                        let grp =
                            ni.map_or_else(|| owner.map_or(g, |di| 40_000 + di), |n| 10_000 + n);
                        morph_rects.push(MorphRect {
                            layer: layer_idx(&s.layer),
                            l: lr,
                            p: pr,
                            net: ni,
                            device: owner,
                            entity: Some(ent_idx),
                            group: grp,
                            gds_key: gds_key(&s.layer),
                        });
                        if let Some(di) = owner {
                            union_box(&mut dev_l_bounds, di, lr);
                            union_box(&mut dev_p_bounds, di, pr);
                            passive_mask_shapes.push(MaskRawShape {
                                layer: s.layer.clone(),
                                rect: pr,
                                net: None,
                                device: Some(di),
                            });
                            passive_mask_devices.insert(di);
                        }
                    }
                } else {
                    // Synthetic fallback when no placed shapes exist in `row_shapes`.
                    let count = row_dev_ids.len().max(1);
                    let l_step = (l_env[2] - l_env[0]) / count as f64;
                    let p_step = (p_env[2] - p_env[0]) / count as f64;
                    for idx in 0..count {
                        let owner = row_dev_ids.get(idx).copied();
                        let l_box = [
                            l_env[0] + idx as f64 * l_step,
                            l_env[1],
                            l_env[0] + (idx + 1) as f64 * l_step,
                            l_env[3],
                        ];
                        let p_box = [
                            p_env[0] + idx as f64 * p_step,
                            p_env[1],
                            p_env[0] + (idx + 1) as f64 * p_step,
                            p_env[3],
                        ];
                        let dg = owner.map_or(g, |di| 40_000 + di);
                        morph_rects.push(MorphRect {
                            layer: bot_l,
                            l: l_box,
                            p: p_box,
                            net: None,
                            device: owner,
                            entity: Some(ent_idx),
                            group: dg,
                            gds_key: gds_key(bot_name),
                        });
                        morph_rects.push(MorphRect {
                            layer: cap_l,
                            l: [
                                l_box[0] + 6.0,
                                l_box[1] + 6.0,
                                (l_box[2] - 6.0).max(l_box[0] + 8.0),
                                (l_box[3] - 6.0).max(l_box[1] + 8.0),
                            ],
                            p: [
                                p_box[0] + (p_box[2] - p_box[0]) * 0.08,
                                p_box[1] + (p_box[3] - p_box[1]) * 0.08,
                                p_box[2] - (p_box[2] - p_box[0]) * 0.08,
                                p_box[3] - (p_box[3] - p_box[1]) * 0.08,
                            ],
                            net: None,
                            device: owner,
                            entity: Some(ent_idx),
                            group: dg,
                            gds_key: gds_key(cap_name),
                        });
                        if let Some(di) = owner {
                            union_box(&mut dev_l_bounds, di, l_box);
                            union_box(&mut dev_p_bounds, di, p_box);
                        }
                    }
                }
                for &di in &row_dev_ids {
                    let lb = dev_l_bounds.get(&di).copied().unwrap_or(l_env);
                    let pb = dev_p_bounds.get(&di).copied().unwrap_or(p_env);
                    labels.push(LabelItem {
                        text: devices[di].name.clone(),
                        kind: "device".to_owned(),
                        l: [(lb[0] + lb[2]) * 0.5, (lb[1] + lb[3]) * 0.5],
                        p: [(pb[0] + pb[2]) * 0.5, (pb[1] + pb[3]) * 0.5],
                        color: "#f8fafc".to_owned(),
                        layer: Some(cap_l),
                        net: None,
                        device: Some(di),
                        entity: Some(ent_idx),
                        priority: 8,
                    });
                }
            }
            RowKind::CapacitorUnits => {
                let (cap_name, cap_l) = palette
                    .by_name
                    .get("capm")
                    .map(|&i| ("capm", i))
                    .or_else(|| palette.by_name.get("cap2m").map(|&i| ("cap2m", i)))
                    .or_else(|| palette.by_name.get("m3").map(|&i| ("m3", i)))
                    .unwrap_or_else(|| ("m1", layer_idx("m1")));
                let (bot_name, bot_l) = palette
                    .by_name
                    .get("m3")
                    .map(|&i| ("m3", i))
                    .or_else(|| palette.by_name.get("m4").map(|&i| ("m4", i)))
                    .unwrap_or_else(|| ("m1", layer_idx("m1")));
                let places: Vec<String> = inputs
                    .declarations
                    .and_then(|decl| {
                        decl.frames
                            .iter()
                            .flat_map(|f| f.rows.iter())
                            .find_map(|r| {
                                if let Some(declared_row::Row::CapacitorUnits(cu)) = &r.row
                                    && decl_str(cu.name.as_option()).as_deref()
                                        == Some(rname.as_str())
                                {
                                    Some(cu.places.clone())
                                } else {
                                    None
                                }
                            })
                    })
                    .unwrap_or_default();
                let contact_by_name: BTreeMap<&str, ([f64; 4], &str)> = p_row
                    .map(|pr| {
                        pr.contacts
                            .iter()
                            .filter_map(|c| {
                                let s = c.shape.as_option()?;
                                let r = s.rect.as_option()?;
                                Some((
                                    c.name.as_str(),
                                    (
                                        [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64],
                                        s.net.as_str(),
                                    ),
                                ))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let cap_shapes: Vec<(&cell_rust_proto::ledare::Shape, [f64; 4])> = row_shapes
                    .iter()
                    .copied()
                    .filter(|s| matches!(s.layer.as_str(), "capm" | "cap2m"))
                    .filter_map(|s| {
                        s.rect
                            .as_option()
                            .map(|r| (s, [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64]))
                    })
                    .collect();
                let bot_shapes: Vec<(&cell_rust_proto::ledare::Shape, [f64; 4])> = row_shapes
                    .iter()
                    .copied()
                    .filter(|s| matches!(s.layer.as_str(), "m3" | "m4" | "m5"))
                    .filter_map(|s| {
                        s.rect
                            .as_option()
                            .map(|r| (s, [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64]))
                    })
                    .collect();
                let count = places.len().max(1);
                let p_step = (p_env[2] - p_env[0]) / count as f64;
                let p_pad = (p_step * 0.08).min(240.0);
                let l_step = (l_env[2] - l_env[0]) / count as f64;
                let mut dev_unit_count: BTreeMap<&str, usize> = BTreeMap::new();
                for idx in 0..count {
                    let place = places.get(idx).map(String::as_str).unwrap_or("");
                    if place == "-" {
                        continue;
                    }
                    let unit_k = *dev_unit_count.entry(place).or_insert(0);
                    *dev_unit_count.entry(place).or_insert(0) += 1;
                    let a_key = format!("{rname}.{place}.a.{unit_k}");
                    let b_key = format!("{rname}.{place}.b.{unit_k}");
                    let a_pad = contact_by_name.get(a_key.as_str()).copied();
                    let b_pad = contact_by_name.get(b_key.as_str()).copied();

                    let px0 = p_env[0] + idx as f64 * p_step + p_pad;
                    let px1 = p_env[0] + (idx + 1) as f64 * p_step - p_pad;
                    let lx0 = l_env[0] + idx as f64 * l_step + 2.5;
                    let lx1 = l_env[0] + (idx + 1) as f64 * l_step - 2.5;
                    let l_tile = [lx0, l_env[1] + 4.0, lx1.max(lx0 + 6.0), l_env[3] - 4.0];
                    let fallback_p_tile = [px0, p_env[1], px1.max(px0 + 100.0), p_env[3]];

                    let matched_cap = a_pad.and_then(|(ap, _)| {
                        cap_shapes
                            .iter()
                            .copied()
                            .find(|&(_, cr)| rects_overlap_f64(cr, ap))
                    });
                    let (p_top, top_layer_name, top_l, top_net) = match matched_cap {
                        Some((s, cr)) => (
                            cr,
                            s.layer.as_str(),
                            layer_idx(&s.layer),
                            net_index.get(&s.net).copied(),
                        ),
                        None => (
                            [
                                fallback_p_tile[0]
                                    + (fallback_p_tile[2] - fallback_p_tile[0]) * 0.1,
                                fallback_p_tile[1]
                                    + (fallback_p_tile[3] - fallback_p_tile[1]) * 0.1,
                                fallback_p_tile[2]
                                    - (fallback_p_tile[2] - fallback_p_tile[0]) * 0.1,
                                fallback_p_tile[3]
                                    - (fallback_p_tile[3] - fallback_p_tile[1]) * 0.1,
                            ],
                            cap_name,
                            cap_l,
                            a_pad.and_then(|(_, n)| net_index.get(n).copied()),
                        ),
                    };
                    let matched_bot = bot_shapes
                        .iter()
                        .copied()
                        .filter(|&(s, br)| {
                            rects_enclose_f64(br, p_top) && b_pad.is_none_or(|(_, bn)| s.net == bn)
                        })
                        .min_by(|(_, a), (_, b)| {
                            let aa = (a[2] - a[0]) * (a[3] - a[1]);
                            let bb = (b[2] - b[0]) * (b[3] - b[1]);
                            aa.total_cmp(&bb)
                        });
                    let (p_bot, bot_layer_name, bot_l_used, bot_net) = match matched_bot {
                        Some((s, br)) => (
                            br,
                            s.layer.as_str(),
                            layer_idx(&s.layer),
                            net_index.get(&s.net).copied(),
                        ),
                        None => (
                            fallback_p_tile,
                            bot_name,
                            bot_l,
                            b_pad.and_then(|(_, n)| net_index.get(n).copied()),
                        ),
                    };
                    let di = device_index.get(place).copied();
                    let g = next_group;
                    next_group += 1;
                    morph_rects.push(MorphRect {
                        layer: bot_l_used,
                        l: l_tile,
                        p: p_bot,
                        net: bot_net,
                        device: di,
                        entity: Some(ent_idx),
                        group: g,
                        gds_key: gds_key(bot_layer_name),
                    });
                    morph_rects.push(MorphRect {
                        layer: top_l,
                        l: [
                            l_tile[0] + 2.5,
                            l_tile[1] + 3.0,
                            l_tile[2] - 2.5,
                            l_tile[3] - 3.0,
                        ],
                        p: p_top,
                        net: top_net,
                        device: di,
                        entity: Some(ent_idx),
                        group: g,
                        gds_key: gds_key(top_layer_name),
                    });
                    if let Some(di) = di {
                        union_box(&mut dev_l_bounds, di, l_tile);
                        union_box(&mut dev_p_bounds, di, p_bot);
                        union_box(&mut dev_p_bounds, di, p_top);
                        if matched_cap.is_some() {
                            passive_mask_shapes.push(MaskRawShape {
                                layer: top_layer_name.to_owned(),
                                rect: p_top,
                                net: None,
                                device: Some(di),
                            });
                            passive_mask_devices.insert(di);
                        }
                        if matched_bot.is_some() {
                            passive_mask_shapes.push(MaskRawShape {
                                layer: bot_layer_name.to_owned(),
                                rect: p_bot,
                                net: None,
                                device: Some(di),
                            });
                            passive_mask_devices.insert(di);
                        }
                    }
                    if !place.is_empty() {
                        labels.push(LabelItem {
                            text: place.to_owned(),
                            kind: "device".to_owned(),
                            l: [(l_tile[0] + l_tile[2]) * 0.5, (l_tile[1] + l_tile[3]) * 0.5],
                            p: [(p_top[0] + p_top[2]) * 0.5, (p_top[1] + p_top[3]) * 0.5],
                            color: "#f8fafc".to_owned(),
                            layer: Some(top_l),
                            net: None,
                            device: di,
                            entity: Some(ent_idx),
                            priority: 7,
                        });
                    }
                }
            }
            RowKind::Resistors => {
                let (res_name, res_l) = palette
                    .by_name
                    .get("resistor")
                    .map(|&i| ("resistor", i))
                    .or_else(|| palette.by_name.get("poly").map(|&i| ("poly", i)))
                    .unwrap_or_else(|| ("m1", layer_idx("m1")));
                let dev_term_p = passive_contact_rects(rname, p_row, &device_index);
                let row_dev_ids: Vec<usize> = rdevs
                    .iter()
                    .filter_map(|d| device_index.get(d).copied())
                    .collect();
                let g = next_group;
                next_group += 1;

                // Attribute each `poly` head to its owning resistor via the row's
                // device-tagged terminal contacts (`<row>.<dev>.a`, `<row>.<dev>.b`).
                let row_polys: Vec<([f64; 4], &str, Option<usize>)> = row_shapes
                    .iter()
                    .copied()
                    .filter(|s| s.layer == "poly")
                    .filter_map(|s| {
                        let r = s.rect.as_option()?;
                        let pr = [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64];
                        let owner = if row_dev_ids.len() == 1 {
                            Some(row_dev_ids[0])
                        } else {
                            let matched: Vec<usize> = dev_term_p
                                .iter()
                                .filter(|(_, pads)| {
                                    pads.iter().any(|pad| rects_overlap_f64(pr, *pad))
                                })
                                .map(|(&di, _)| di)
                                .collect();
                            if matched.len() == 1 {
                                Some(matched[0])
                            } else {
                                None
                            }
                        };
                        Some((pr, s.net.as_str(), owner))
                    })
                    .collect();

                let mut res_bodies: Vec<(&cell_rust_proto::ledare::Shape, [f64; 4])> = row_shapes
                    .iter()
                    .copied()
                    .filter(|s| s.layer == "resistor")
                    .filter_map(|s| {
                        s.rect
                            .as_option()
                            .map(|r| (s, [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64]))
                    })
                    .collect();
                res_bodies.sort_by(|(_, a), (_, b)| {
                    (a[0] + a[2])
                        .total_cmp(&(b[0] + b[2]))
                        .then_with(|| (a[1] + a[3]).total_cmp(&(b[1] + b[3])))
                });

                if !res_bodies.is_empty() {
                    let body_y0 = res_bodies
                        .iter()
                        .map(|(_, r)| r[1])
                        .fold(f64::INFINITY, f64::min);
                    let body_y1 = res_bodies
                        .iter()
                        .map(|(_, r)| r[3])
                        .fold(f64::NEG_INFINITY, f64::max);
                    let body_yspan = (body_y1 - body_y0).max(1.0);
                    let count = res_bodies.len();
                    let l_inner_x0 = l_env[0] + 6.0;
                    let l_inner_x1 = l_env[2] - 6.0;
                    let l_inner_y0 = l_env[1] + 8.0;
                    let l_inner_y1 = (l_env[3] - 8.0).max(l_inner_y0 + 4.0);
                    let l_step = (l_inner_x1 - l_inner_x0) / count as f64;
                    for (idx, &(s, pr)) in res_bodies.iter().enumerate() {
                        let owner = if row_dev_ids.len() == 1 {
                            Some(row_dev_ids[0])
                        } else {
                            let touching: BTreeSet<usize> = row_polys
                                .iter()
                                .filter(|(poly_r, _, _)| rects_touch_f64(*poly_r, pr))
                                .filter_map(|(_, _, po)| *po)
                                .collect();
                            if touching.len() == 1 {
                                touching.into_iter().next()
                            } else {
                                let by_box: Vec<usize> = dev_term_p
                                    .iter()
                                    .filter(|(_, pads)| {
                                        let b = union_rect_slice(pads);
                                        rects_overlap_f64(b, pr) || rects_touch_f64(b, pr)
                                    })
                                    .map(|(&di, _)| di)
                                    .collect();
                                if by_box.len() == 1 {
                                    Some(by_box[0])
                                } else if res_bodies.len() == row_dev_ids.len() {
                                    Some(row_dev_ids[idx])
                                } else {
                                    None
                                }
                            }
                        };
                        let mapped_x0 = lrow.map_x(pr[0]).clamp(l_inner_x0, l_inner_x1 - 3.0);
                        let mapped_x1 = lrow.map_x(pr[2]).clamp(mapped_x0 + 3.0, l_inner_x1);
                        let (lx0, lx1) = if mapped_x1 - mapped_x0 >= 3.0 {
                            (mapped_x0, mapped_x1)
                        } else {
                            let sx0 = l_inner_x0 + idx as f64 * l_step;
                            (sx0, (sx0 + l_step).max(sx0 + 3.0))
                        };
                        let ly0 = l_inner_y0
                            + ((pr[1] - body_y0) / body_yspan) * (l_inner_y1 - l_inner_y0);
                        let ly1 = (l_inner_y0
                            + ((pr[3] - body_y0) / body_yspan) * (l_inner_y1 - l_inner_y0))
                            .max(ly0 + 3.0);
                        let l_body = [lx0, ly0, lx1, ly1];
                        let dg = owner.map_or(g, |di| 40_000 + di);
                        morph_rects.push(MorphRect {
                            layer: layer_idx(&s.layer),
                            l: l_body,
                            p: pr,
                            net: net_index.get(&s.net).copied(),
                            device: owner,
                            entity: Some(ent_idx),
                            group: dg,
                            gds_key: gds_key(&s.layer),
                        });
                        if let Some(di) = owner {
                            union_box(&mut dev_l_bounds, di, l_body);
                            union_box(&mut dev_p_bounds, di, pr);
                            passive_mask_shapes.push(MaskRawShape {
                                layer: s.layer.clone(),
                                rect: pr,
                                net: None,
                                device: Some(di),
                            });
                            passive_mask_devices.insert(di);
                        }
                    }
                    for &(pr, pnet, poly_owner) in &row_polys {
                        let ni = net_index.get(pnet).copied();
                        prop_only_rects.push(MorphRect {
                            layer: layer_idx("poly"),
                            l: l_env,
                            p: pr,
                            net: ni,
                            device: poly_owner,
                            entity: Some(ent_idx),
                            group: ni.map_or_else(
                                || poly_owner.map_or(g, |di| 40_000 + di),
                                |n| 10_000 + n,
                            ),
                            gds_key: gds_key("poly"),
                        });
                        if let Some(di) = poly_owner {
                            union_box(&mut dev_p_bounds, di, pr);
                            passive_mask_shapes.push(MaskRawShape {
                                layer: "poly".to_owned(),
                                rect: pr,
                                net: None,
                                device: Some(di),
                            });
                            passive_mask_devices.insert(di);
                        }
                    }
                    for s in row_shapes {
                        if s.layer == "tap"
                            && let Some(r) = s.rect.as_option()
                        {
                            let pr = [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64];
                            let ni = net_index.get(&s.net).copied();
                            prop_only_rects.push(MorphRect {
                                layer: layer_idx("tap"),
                                l: l_env,
                                p: pr,
                                net: ni,
                                device: None,
                                entity: Some(ent_idx),
                                group: ni.map_or(g, |n| 10_000 + n),
                                gds_key: gds_key("tap"),
                            });
                        }
                    }
                } else {
                    let count = row_dev_ids.len().max(1);
                    let l_inner_x0 = l_env[0] + 6.0;
                    let l_inner_x1 = l_env[2] - 6.0;
                    let l_step = (l_inner_x1 - l_inner_x0) / count as f64;
                    let p_step = (p_env[2] - p_env[0]) / count as f64;
                    for idx in 0..count {
                        let owner = row_dev_ids.get(idx).copied();
                        let l_body = [
                            l_inner_x0 + idx as f64 * l_step,
                            l_env[1] + 10.0,
                            (l_inner_x0 + (idx + 1) as f64 * l_step)
                                .max(l_inner_x0 + idx as f64 * l_step + 3.0),
                            l_env[3] - 10.0,
                        ];
                        let p_body = [
                            p_env[0] + idx as f64 * p_step,
                            p_env[1],
                            p_env[0] + (idx + 1) as f64 * p_step,
                            p_env[3],
                        ];
                        let dg = owner.map_or(g, |di| 40_000 + di);
                        morph_rects.push(MorphRect {
                            layer: res_l,
                            l: l_body,
                            p: p_body,
                            net: None,
                            device: owner,
                            entity: Some(ent_idx),
                            group: dg,
                            gds_key: gds_key(res_name),
                        });
                        if let Some(di) = owner {
                            union_box(&mut dev_l_bounds, di, l_body);
                            union_box(&mut dev_p_bounds, di, p_body);
                        }
                    }
                }
                for &di in &row_dev_ids {
                    let lb = dev_l_bounds.get(&di).copied().unwrap_or(l_env);
                    let pb = dev_p_bounds.get(&di).copied().unwrap_or(p_env);
                    labels.push(LabelItem {
                        text: devices[di].name.clone(),
                        kind: "device".to_owned(),
                        l: [(lb[0] + lb[2]) * 0.5, (lb[1] + lb[3]) * 0.5],
                        p: [(pb[0] + pb[2]) * 0.5, (pb[1] + pb[3]) * 0.5],
                        color: "#f8fafc".to_owned(),
                        layer: Some(res_l),
                        net: None,
                        device: Some(di),
                        entity: Some(ent_idx),
                        priority: 8,
                    });
                }
            }
            RowKind::Diodes => {
                let diff_l = layer_idx("diff");
                let dev_term_p = passive_contact_rects(rname, p_row, &device_index);
                let row_dev_ids: Vec<usize> = rdevs
                    .iter()
                    .filter_map(|d| device_index.get(d).copied())
                    .collect();
                let g = next_group;
                next_group += 1;
                let diode_diffs: Vec<(&cell_rust_proto::ledare::Shape, [f64; 4])> = row_shapes
                    .iter()
                    .copied()
                    .filter(|s| s.layer == "diff")
                    .filter_map(|s| {
                        s.rect
                            .as_option()
                            .map(|r| (s, [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64]))
                    })
                    .collect();
                if !diode_diffs.is_empty() {
                    for (idx, &(s, pr)) in diode_diffs.iter().enumerate() {
                        let owner = if row_dev_ids.len() == 1 {
                            Some(row_dev_ids[0])
                        } else {
                            let matched: Vec<usize> = dev_term_p
                                .iter()
                                .filter(|(_, pads)| {
                                    pads.iter().any(|pad| rects_overlap_f64(pr, *pad))
                                })
                                .map(|(&di, _)| di)
                                .collect();
                            if matched.len() == 1 {
                                Some(matched[0])
                            } else if diode_diffs.len() == row_dev_ids.len() {
                                Some(row_dev_ids[idx])
                            } else {
                                None
                            }
                        };
                        let lx0 = lrow.map_x(pr[0]).clamp(l_env[0], l_env[2] - 4.0);
                        let lx1 = lrow.map_x(pr[2]).clamp(lx0 + 4.0, l_env[2]);
                        let lr = [lx0, l_env[1], lx1, l_env[3]];
                        let ni = net_index.get(&s.net).copied();
                        morph_rects.push(MorphRect {
                            layer: diff_l,
                            l: lr,
                            p: pr,
                            net: ni,
                            device: owner,
                            entity: Some(ent_idx),
                            group: owner.map_or(g, |di| 40_000 + di),
                            gds_key: gds_key("diff"),
                        });
                        if let Some(di) = owner {
                            union_box(&mut dev_l_bounds, di, lr);
                            union_box(&mut dev_p_bounds, di, pr);
                            passive_mask_shapes.push(MaskRawShape {
                                layer: "diff".to_owned(),
                                rect: pr,
                                net: None,
                                device: Some(di),
                            });
                            passive_mask_devices.insert(di);
                        }
                    }
                } else {
                    let count = row_dev_ids.len().max(1);
                    let l_step = (l_env[2] - l_env[0]) / count as f64;
                    let p_step = (p_env[2] - p_env[0]) / count as f64;
                    for idx in 0..count {
                        let owner = row_dev_ids.get(idx).copied();
                        let lr = [
                            l_env[0] + idx as f64 * l_step,
                            l_env[1],
                            l_env[0] + (idx + 1) as f64 * l_step,
                            l_env[3],
                        ];
                        let pr = [
                            p_env[0] + idx as f64 * p_step,
                            p_env[1],
                            p_env[0] + (idx + 1) as f64 * p_step,
                            p_env[3],
                        ];
                        morph_rects.push(MorphRect {
                            layer: diff_l,
                            l: lr,
                            p: pr,
                            net: None,
                            device: owner,
                            entity: Some(ent_idx),
                            group: owner.map_or(g, |di| 40_000 + di),
                            gds_key: gds_key("diff"),
                        });
                        if let Some(di) = owner {
                            union_box(&mut dev_l_bounds, di, lr);
                            union_box(&mut dev_p_bounds, di, pr);
                        }
                    }
                }
                for &di in &row_dev_ids {
                    let lb = dev_l_bounds.get(&di).copied().unwrap_or(l_env);
                    let pb = dev_p_bounds.get(&di).copied().unwrap_or(p_env);
                    labels.push(LabelItem {
                        text: devices[di].name.clone(),
                        kind: "device".to_owned(),
                        l: [(lb[0] + lb[2]) * 0.5, (lb[1] + lb[3]) * 0.5],
                        p: [(pb[0] + pb[2]) * 0.5, (pb[1] + pb[3]) * 0.5],
                        color: "#f8fafc".to_owned(),
                        layer: Some(diff_l),
                        net: None,
                        device: Some(di),
                        entity: Some(ent_idx),
                        priority: 8,
                    });
                }
            }
            RowKind::Instances => {
                let row_cells: Vec<&placed_rust_proto::ledare::rows::RowCell> = rows_prop
                    .objects
                    .iter()
                    .filter(|o| o.row == *rname && !o.cells.is_empty())
                    .flat_map(|o| o.cells.iter())
                    .collect();
                let cell_l_layer = layer_idx("cell");
                let count = row_cells.len().max(rdevs.len()).max(1);
                let step = (l_env[2] - l_env[0]) / count as f64;
                for idx in 0..count {
                    let (inst_name, p_cbox) = if let Some(rc) = row_cells.get(idx) {
                        let pb = rc
                            .rect
                            .as_option()
                            .map(|r| [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64])
                            .unwrap_or(p_env);
                        (rc.instance.clone(), pb)
                    } else {
                        let name = rdevs.get(idx).cloned().unwrap_or_else(|| rname.clone());
                        (name, p_env)
                    };
                    let l_cbox = if row_cells.get(idx).is_some() {
                        let lx0 = lrow.map_x(p_cbox[0]);
                        let lx1 = lrow.map_x(p_cbox[2]);
                        if lx1 - lx0 >= 12.0 {
                            [lx0 + 2.0, l_env[1] + 4.0, lx1 - 2.0, l_env[3] - 4.0]
                        } else {
                            [
                                l_env[0] + idx as f64 * step + 4.0,
                                l_env[1] + 4.0,
                                l_env[0] + (idx + 1) as f64 * step - 4.0,
                                l_env[3] - 4.0,
                            ]
                        }
                    } else {
                        [
                            l_env[0] + idx as f64 * step + 4.0,
                            l_env[1] + 4.0,
                            l_env[0] + (idx + 1) as f64 * step - 4.0,
                            l_env[3] - 4.0,
                        ]
                    };
                    let di = device_index.get(&inst_name).copied();
                    let g = next_group;
                    next_group += 1;
                    morph_rects.push(MorphRect {
                        layer: cell_l_layer,
                        l: l_cbox,
                        p: p_cbox,
                        net: None,
                        device: di,
                        entity: Some(ent_idx),
                        group: g,
                        gds_key: None,
                    });
                    if let Some(di) = di {
                        union_box(&mut dev_l_bounds, di, l_cbox);
                        union_box(&mut dev_p_bounds, di, p_cbox);
                    }
                    labels.push(LabelItem {
                        text: inst_name,
                        kind: "device".to_owned(),
                        l: [(l_cbox[0] + l_cbox[2]) * 0.5, (l_cbox[1] + l_cbox[3]) * 0.5],
                        p: [(p_cbox[0] + p_cbox[2]) * 0.5, (p_cbox[1] + p_cbox[3]) * 0.5],
                        color: "#e0e7ff".to_owned(),
                        layer: Some(cell_l_layer),
                        net: None,
                        device: di,
                        entity: Some(ent_idx),
                        priority: 9,
                    });
                }
            }
            RowKind::Unknown => {
                let m1_l = layer_idx("m1");
                let g = next_group;
                next_group += 1;
                morph_rects.push(MorphRect {
                    layer: m1_l,
                    l: l_env,
                    p: p_env,
                    net: row_net,
                    device: None,
                    entity: Some(ent_idx),
                    group: g,
                    gds_key: gds_key("m1"),
                });
            }
        }

        // Emit contacts on this row as metal pads + crisp contact net labels.
        // Where `rows_prop.shapes` supplies the row's real drawn `m1` shapes
        // (wider than the routing landing window `c.shape`), morph each contact
        // to its enclosing real `m1` bar and emit any remaining row `m1` straps
        // (e.g. horizontal gate jumpers) into `prop_only_rects`.
        let is_passive_row = matches!(
            lrow.kind,
            RowKind::Resistors | RowKind::Capacitors | RowKind::CapacitorUnits | RowKind::Diodes
        );
        let row_prefix = format!("{rname}.");
        let row_m1: Vec<([f64; 4], &str)> = row_shapes
            .iter()
            .filter(|s| s.layer == "m1")
            .filter_map(|s| {
                s.rect.as_option().map(|r| {
                    (
                        [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64],
                        s.net.as_str(),
                    )
                })
            })
            .collect();
        let mut used_row_m1 = vec![false; row_m1.len()];
        for (mi, (mr, _)) in row_m1.iter().enumerate() {
            if emitted_row_metal.iter().any(|er| {
                (er[0] - mr[0]).abs() <= 1.0
                    && (er[1] - mr[1]).abs() <= 1.0
                    && (er[2] - mr[2]).abs() <= 1.0
                    && (er[3] - mr[3]).abs() <= 1.0
            }) {
                used_row_m1[mi] = true;
            }
        }
        if let Some(pr) = p_row {
            let mut labeled_net_xs: Vec<(String, f64, f64)> = Vec::new();
            for c in &pr.contacts {
                let Some(l_rect) = logical.contacts.get(&c.name).copied() else {
                    continue;
                };
                let Some(shape) = c.shape.as_option() else {
                    continue;
                };
                let Some(prect) = shape.rect.as_option() else {
                    continue;
                };
                let c_rect = [
                    prect.x0 as f64,
                    prect.y0 as f64,
                    prect.x1 as f64,
                    prect.y1 as f64,
                ];
                let p_rect = if shape.layer == "m1" {
                    if let Some((mi, (mr, _))) =
                        row_m1.iter().enumerate().find(|(_, (mr, mnet))| {
                            *mnet == shape.net.as_str()
                                && mr[0] <= c_rect[0] + 1.0
                                && mr[1] <= c_rect[1] + 1.0
                                && mr[2] >= c_rect[2] - 1.0
                                && mr[3] >= c_rect[3] - 1.0
                        })
                    {
                        used_row_m1[mi] = true;
                        *mr
                    } else {
                        c_rect
                    }
                } else {
                    c_rect
                };
                let contact_dev = if is_passive_row {
                    c.name
                        .strip_prefix(&row_prefix)
                        .and_then(|rest| rest.split_once('.'))
                        .and_then(|(dname, _)| device_index.get(dname).copied())
                } else {
                    None
                };
                let li = layer_idx(&shape.layer);
                let ni = net_index.get(&shape.net).copied();
                morph_rects.push(MorphRect {
                    layer: li,
                    l: l_rect,
                    p: p_rect,
                    net: ni,
                    device: contact_dev,
                    entity: Some(ent_idx),
                    group: ni.map_or(0, |n| 10_000 + n),
                    gds_key: gds_key(&shape.layer),
                });
                if let Some(di) = contact_dev {
                    union_box(&mut dev_l_bounds, di, l_rect);
                    union_box(&mut dev_p_bounds, di, p_rect);
                }

                // Emit crisp net label on row contacts (S/D, gate strap,
                // passive terminal, child cell pin) avoiding tight duplicates.
                let is_tap_rail =
                    lrow.kind == RowKind::Taps && c.kind.as_known() == Some(contact::Kind::RAIL);
                if !is_tap_rail && !shape.net.is_empty() {
                    let lcx = (l_rect[0] + l_rect[2]) * 0.5;
                    let lcy = (l_rect[1] + l_rect[3]) * 0.5;
                    let pcx = (p_rect[0] + p_rect[2]) * 0.5;
                    let pcy = (p_rect[1] + p_rect[3]) * 0.5;
                    let dup = labeled_net_xs.iter().any(|(n, x, y)| {
                        *n == shape.net && (x - lcx).abs() < 14.0 && (y - lcy).abs() < 12.0
                    });
                    if !dup {
                        labeled_net_xs.push((shape.net.clone(), lcx, lcy));
                        labels.push(LabelItem {
                            text: shape.net.clone(),
                            kind: "contact".to_owned(),
                            l: [lcx, lcy],
                            p: [pcx, pcy],
                            color: "#e5e7eb".to_owned(),
                            layer: Some(li),
                            net: ni,
                            device: contact_dev,
                            entity: Some(ent_idx),
                            priority: 4,
                        });
                    }
                }
            }
        }
        let m1_l = layer_idx("m1");
        for (mi, (mr, mnet)) in row_m1.iter().enumerate() {
            if used_row_m1[mi] {
                continue;
            }
            let ni = net_index.get(*mnet).copied();
            prop_only_rects.push(MorphRect {
                layer: m1_l,
                l: l_env,
                p: *mr,
                net: ni,
                device: None,
                entity: Some(ent_idx),
                group: ni.map_or(0, |n| 10_000 + n),
                gds_key: gds_key("m1"),
            });
        }
    }

    // Add background nwell shapes mapped proportionally into their enclosing
    // logical rows.
    if let Some(&nwell_l) = palette.by_name.get("nwell") {
        for s in &rows_prop.shapes {
            if s.layer != "nwell" {
                continue;
            }
            let Some(r) = s.rect.as_option() else {
                continue;
            };
            let pr = [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64];
            let lr = map_prop_rect_to_logical(pr, &logical, rows_prop);
            morph_rects.push(MorphRect {
                layer: nwell_l,
                l: lr,
                p: pr,
                net: net_index.get(&s.net).copied(),
                device: None,
                entity: None,
                group: 20_000,
                gds_key: gds_key("nwell"),
            });
        }
    }

    // Populate computed device boxes.
    for (di, dev) in devices.iter_mut().enumerate() {
        if let Some(&lb) = dev_l_bounds.get(&di) {
            dev.l_box = lb;
        }
        if let Some(&pb) = dev_p_bounds.get(&di) {
            dev.p_box = pb;
        }
    }

    // -------------------------------------------------------------------------
    // 4. Routing Graph: Tracks, Columns, Segments, Vias, Free Ends, Edge Pins
    // -------------------------------------------------------------------------
    let node_nets = infer_node_nets(inputs.expanded, &graph, rows_prop);

    let mut drawn_by_owner: BTreeMap<&str, Vec<&cell_rust_proto::ledare::Shape>> = BTreeMap::new();
    let mut seg_to_run: BTreeMap<&str, (&str, usize)> = BTreeMap::new();
    if let Some(drawn) = inputs.drawn {
        for owned in &drawn.shapes {
            if let Some(shape) = owned.shape.as_option() {
                drawn_by_owner
                    .entry(owned.owner.as_str())
                    .or_default()
                    .push(shape);
            }
        }
        for run in &drawn.runs {
            let n = run.segments.len();
            for seg in &run.segments {
                seg_to_run.insert(seg.as_str(), (run.name.as_str(), n));
            }
        }
    }
    let mut emitted_drawn_owners: BTreeSet<&str> = BTreeSet::new();

    // Via cut info & `no_end_pads` statement rules (respecting `nets`, `at`,
    // and `layers` restrictions; kept `Drawn.end_rooms` are reserved rooms for
    // finish-stage end pads, never `no_end_pads` waivers).
    let mut via_cuts_info: BTreeMap<String, String> = BTreeMap::new();
    let mut via_way: BTreeMap<String, &'static str> = BTreeMap::new();
    let no_end_pad_rules: Vec<&RelaxationStatement> = inputs
        .rows_statements
        .into_iter()
        .flat_map(|s| s.statements.iter())
        .chain(inputs.expanded.statements.iter())
        .filter_map(|st| match &st.kind {
            Some(statement::Kind::NoEndPads(r)) => Some(r.as_ref()),
            _ => None,
        })
        .collect();
    if let Some(drawn) = inputs.drawn {
        if let Some(ch) = drawn.choices.as_option() {
            for room in &ch.rooms {
                let way = match room.way.as_known() {
                    Some(cut_choice::Way::X) => "x",
                    Some(cut_choice::Way::Y) => "y",
                    _ => "1",
                };
                let way_label = match way {
                    "x" => "2×X",
                    "y" => "2×Y",
                    _ => "1×",
                };
                for v in &room.vias {
                    via_way.insert(v.via.clone(), way);
                    let cuts = v
                        .cuts
                        .iter()
                        .map(std::string::ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(",");
                    via_cuts_info.insert(v.via.clone(), format!("{way_label} ({cuts})"));
                }
            }
        }
        for ck in &drawn.cuts_kept {
            via_way.entry(ck.choice.clone()).or_insert("1");
            via_cuts_info.insert(ck.choice.clone(), format!("1-cut ({})", ck.why));
        }
    }

    let mut seg_to_entity: BTreeMap<String, usize> = BTreeMap::new();
    let mut track_prop_y: BTreeMap<String, f64> = BTreeMap::new();
    let mut track_prop_box: BTreeMap<String, [f64; 4]> = BTreeMap::new();

    // Track entities from `logical.track_order` (covers BOTH `.stk` and `.stk.star`!).
    for tname in &logical.track_order {
        let Some(lt) = logical.tracks.get(tname) else {
            continue;
        };
        let mut px0 = f64::INFINITY;
        let mut px1 = f64::NEG_INFINITY;
        let mut py0 = f64::INFINITY;
        let mut py1 = f64::NEG_INFINITY;
        for n in &lt.nodes {
            if let Some(&(x, y)) = prop_points.get(n) {
                px0 = px0.min(x);
                px1 = px1.max(x);
                py0 = py0.min(y);
                py1 = py1.max(y);
            }
        }
        if !px0.is_finite() {
            px0 = lt.x0;
            px1 = lt.x1;
            py0 = lt.y - 4.0;
            py1 = lt.y + 4.0;
        } else {
            py0 -= 130.0;
            py1 += 130.0;
        }
        let py_mid = (py0 + py1) * 0.5;
        track_prop_y.insert(tname.clone(), py_mid);
        track_prop_box.insert(tname.clone(), [px0, py0, px1, py1]);

        let src = track_wire_start
            .get(tname.as_str())
            .map(|&s| format_loc(s))
            .or_else(|| {
                lt.segments
                    .iter()
                    .find_map(|sn| origin_by_name.get(sn.as_str()))
                    .map(|o| format_origin(o))
            })
            .unwrap_or_default();

        let ent_idx = entities.len();
        entity_by_name.insert(tname.clone(), ent_idx);
        let first_net = lt.nets.first().and_then(|n| net_index.get(n).copied());
        let first_layer = lt.layers.first().map(|l| layer_idx(l));
        let prop_note = format!("Lowered Y = {:.3} µm.", py_mid * 1e-3);

        entities.push(EntityItem {
            name: tname.clone(),
            kind: "track".to_owned(),
            title: format!("Track `{}` ({})", lt.display, lt.nets.join(", ")),
            source: src,
            net: if lt.nets.len() == 1 { first_net } else { None },
            device: None,
            layer: first_layer,
            anchored: Some(lt.pin_anchored),
            freedom: if lt.pin_anchored {
                "anchored".to_owned()
            } else {
                "free".to_owned()
            },
            l_box: [lt.x0 - 6.0, lt.y - 6.0, lt.x1 + 6.0, lt.y + 6.0],
            p_box: [px0, py0, px1, py1],
            detail: format!(
                "Horizontal lane `{}` carrying {} on {} ({} wire(s)). {prop_note}",
                lt.display,
                lt.nets.join(", "),
                lt.layers.join(", "),
                lt.wire_count
            ),
            held_by: lt.held_by.clone(),
            left_open: lt.left_open.clone(),
            prop_note,
            mates: Vec::new(),
            nbrs: Vec::new(),
            unord: Vec::new(),
            statements: Vec::new(),
            overlays: Vec::new(),
        });

        let on_left_margin = !multi_frame || lt.frame == first_frame_key;
        let frame_l_box = frame_l_by_key.get(&lt.frame).copied().unwrap_or(cell_l);
        let frame_p_box = frame_p_by_key.get(&lt.frame).copied().unwrap_or(cell_p);
        track_headers.push(TrackHeaderItem {
            entity: ent_idx,
            name: lt.display.clone(),
            pin: lt.exported,
            margin: on_left_margin,
            lx: lt.x0,
            ly: lt.y,
            px: px0,
            py: py_mid,
            frame_lx: frame_l_box[0],
            frame_px: frame_p_box[0],
            net: if lt.nets.len() == 1 { first_net } else { None },
        });

        for seg_name in &lt.segments {
            seg_to_entity.insert(seg_name.clone(), ent_idx);
        }
    }

    // Row-owned track territory boxes (`{row} + own tracks`).
    let mut row_groups: Vec<RowGroupItem> = Vec::new();
    for rg in &logical.row_groups {
        let mut pb = prop_row_by_name
            .get(rg.row.as_str())
            .and_then(|r| r.envelope.as_option())
            .map(|e| [e.x0 as f64, e.y0 as f64, e.x1 as f64, e.y1 as f64])
            .unwrap_or(rg.l);
        if let Some(lrow) = logical.rows.get(&rg.row) {
            for tname in &lrow.owned_tracks {
                if let Some(&tb) = track_prop_box.get(tname) {
                    pb[0] = pb[0].min(tb[0]);
                    pb[1] = pb[1].min(tb[1]);
                    pb[2] = pb[2].max(tb[2]);
                    pb[3] = pb[3].max(tb[3]);
                }
            }
        }
        row_groups.push(RowGroupItem {
            label: format!("{} + own tracks", rg.row),
            l: rg.l,
            p: [pb[0] - 140.0, pb[1] - 120.0, pb[2] + 140.0, pb[3] + 120.0],
        });
    }

    // Column entities from `logical.column_order` (covers BOTH `.stk` and `.stk.star`!).
    let mut col_prop_x: BTreeMap<String, f64> = BTreeMap::new();
    for cname in &logical.column_order {
        let Some(lcol) = logical.columns.get(cname) else {
            continue;
        };
        let mut px0 = f64::INFINITY;
        let mut px1 = f64::NEG_INFINITY;
        let mut py0 = f64::INFINITY;
        let mut py1 = f64::NEG_INFINITY;
        for n in &lcol.nodes {
            if let Some(&(x, y)) = prop_points.get(n) {
                px0 = px0.min(x);
                px1 = px1.max(x);
                py0 = py0.min(y);
                py1 = py1.max(y);
            }
        }
        if !px0.is_finite() {
            px0 = lcol.x - 4.0;
            px1 = lcol.x + 4.0;
            py0 = lcol.y0;
            py1 = lcol.y1;
        } else {
            px0 -= 150.0;
            px1 += 150.0;
        }
        let px_mid = (px0 + px1) * 0.5;
        col_prop_x.insert(cname.clone(), px_mid);

        let src = lcol
            .nodes
            .iter()
            .chain(lcol.segments.iter())
            .find_map(|n| origin_by_name.get(n.as_str()))
            .map(|o| format_origin(o))
            .unwrap_or_default();
        let ni = net_index.get(&lcol.net).copied();
        let li = Some(layer_idx(&lcol.layer));
        let prop_note = format!("Lowered X = {:.3} µm.", px_mid * 1e-3);

        let ent_idx = entities.len();
        entity_by_name.insert(cname.clone(), ent_idx);
        if lcol.ir_name != *cname {
            entity_by_name
                .entry(lcol.ir_name.clone())
                .or_insert(ent_idx);
        }
        entities.push(EntityItem {
            name: cname.clone(),
            kind: "column".to_owned(),
            title: format!("Column `{}` ({} on {})", cname, lcol.net, lcol.layer),
            source: src,
            net: ni,
            device: None,
            layer: li,
            anchored: Some(lcol.anchored),
            freedom: lcol.freedom.as_str().to_owned(),
            l_box: [lcol.x - 6.0, lcol.y0, lcol.x + 6.0, lcol.y1],
            p_box: [px0, py0, px1, py1],
            detail: format!(
                "Column `{}` carrying net `{}` on {} ({}; {prop_note})",
                cname, lcol.net, lcol.layer, lcol.anchor_note
            ),
            held_by: lcol.held_by.clone(),
            left_open: lcol.left_open.clone(),
            prop_note,
            mates: Vec::new(),
            nbrs: Vec::new(),
            unord: Vec::new(),
            statements: Vec::new(),
            overlays: Vec::new(),
        });

        col_headers.push(ColHeaderItem {
            entity: ent_idx,
            name: cname.clone(),
            pin: lcol.exported,
            freedom: lcol.freedom.as_str().to_owned(),
            lx: lcol.x,
            px: px_mid,
            l_y0: lcol.y0,
            l_y1: lcol.y1,
            p_y0: py0,
            p_y1: py1,
            net: ni,
            layer: li,
        });

        for seg_name in &lcol.segments {
            seg_to_entity.insert(seg_name.clone(), ent_idx);
        }
    }

    // Emit every Graph Segment as a MorphRect.
    let wide_nets: BTreeMap<String, i64> = graph
        .widths
        .iter()
        .flat_map(|w| w.nets.iter().map(move |n| (n.clone(), w.nm)))
        .collect();

    for seg in &graph.segments {
        let (Some(&(lx0, ly0)), Some(&(lx1, ly1))) =
            (logical.nodes.get(&seg.start), logical.nodes.get(&seg.end))
        else {
            continue;
        };
        let net_name = node_nets
            .get(&seg.start)
            .or_else(|| node_nets.get(&seg.end))
            .cloned()
            .unwrap_or_default();
        let ni = net_index.get(&net_name).copied();
        let li = layer_idx(&seg.layer);
        let ent = seg_to_entity.get(&seg.name).copied();

        let is_wide = seg.width > 0 || wide_nets.contains_key(&net_name);
        let half_lw = if is_wide { 4.0 } else { 2.6 };
        let l_legs: Vec<[f64; 4]> = if (lx1 - lx0).abs() > 0.5 && (ly1 - ly0).abs() > 0.5 {
            let horiz_first = matches!(
                seg.direction.as_known(),
                Some(segment::Direction::LEFT | segment::Direction::RIGHT)
            );
            if horiz_first {
                vec![
                    [
                        lx0.min(lx1) - half_lw,
                        ly0 - half_lw,
                        lx0.max(lx1) + half_lw,
                        ly0 + half_lw,
                    ],
                    [
                        lx1 - half_lw,
                        ly0.min(ly1) - half_lw,
                        lx1 + half_lw,
                        ly0.max(ly1) + half_lw,
                    ],
                ]
            } else {
                vec![
                    [
                        lx0 - half_lw,
                        ly0.min(ly1) - half_lw,
                        lx0 + half_lw,
                        ly0.max(ly1) + half_lw,
                    ],
                    [
                        lx0.min(lx1) - half_lw,
                        ly1 - half_lw,
                        lx0.max(lx1) + half_lw,
                        ly1 + half_lw,
                    ],
                ]
            }
        } else {
            vec![[
                lx0.min(lx1) - half_lw,
                ly0.min(ly1) - half_lw,
                lx0.max(lx1) + half_lw,
                ly0.max(ly1) + half_lw,
            ]]
        };

        let (owner_key, run_len) = seg_to_run
            .get(seg.name.as_str())
            .copied()
            .unwrap_or((seg.name.as_str(), 1));
        let drawn_seg_rects: Vec<[f64; 4]> = drawn_by_owner
            .get(owner_key)
            .map(|shapes| {
                shapes
                    .iter()
                    .filter(|s| s.layer == seg.layer)
                    .filter_map(|s| s.rect.as_option())
                    .map(|r| [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64])
                    .collect()
            })
            .unwrap_or_default();

        let p_rect = if !drawn_seg_rects.is_empty() {
            let first_emit = emitted_drawn_owners.insert(owner_key);
            if run_len > 1 {
                let run_box = union_rect_slice(&drawn_seg_rects);
                // Preserve the run's exact outer endpoints in Proportional mode
                // while slicing each segment smoothly along the run axis for the
                // Logical <-> Proportional morph.
                if first_emit {
                    for &dr in &drawn_seg_rects {
                        prop_only_rects.push(MorphRect {
                            layer: li,
                            l: l_legs[0],
                            p: dr,
                            net: ni,
                            device: None,
                            entity: ent,
                            group: ni.map_or(0, |n| 10_000 + n),
                            gds_key: gds_key(&seg.layer),
                        });
                    }
                }
                slice_run_box(&prop_points, &seg.start, &seg.end, run_box)
            } else {
                if first_emit && drawn_seg_rects.len() > 1 {
                    for &dr in &drawn_seg_rects {
                        prop_only_rects.push(MorphRect {
                            layer: li,
                            l: l_legs[0],
                            p: dr,
                            net: ni,
                            device: None,
                            entity: ent,
                            group: ni.map_or(0, |n| 10_000 + n),
                            gds_key: gds_key(&seg.layer),
                        });
                    }
                }
                drawn_seg_rects[0]
            }
        } else {
            fallback_prop_seg(&prop_points, &seg.start, &seg.end, seg.width, l_legs[0])
        };

        for l_rect in l_legs {
            morph_rects.push(MorphRect {
                layer: li,
                l: l_rect,
                p: p_rect,
                net: ni,
                device: None,
                entity: ent,
                group: ni.map_or(0, |n| 10_000 + n),
                gds_key: gds_key(&seg.layer),
            });
        }
    }

    // Emit Vias, Free Ends (`Junction.reaching`), and TOP/BOTTOM Boundaries.
    for n in &graph.nodes {
        match &n.kind {
            Some(node::Kind::Via(v)) => {
                let Some(&(lx, ly)) = logical.nodes.get(&v.name) else {
                    continue;
                };
                let (px, py) = prop_points.get(&v.name).copied().unwrap_or((lx, ly));
                let net_name = node_nets.get(&v.name).cloned().unwrap_or_default();
                let ni = net_index.get(&net_name).copied();
                let bot_l = layer_idx(&v.bottom);
                let top_l = layer_idx(&v.top);
                let cut_name = cut_layer_between(&v.bottom, &v.top);
                let cut_l = cut_name.map(&layer_idx);
                let na = logical.node_analysis.get(&v.name);

                let src = origin_by_name
                    .get(v.name.as_str())
                    .map(|o| format_origin(o))
                    .unwrap_or_default();
                let what = origin_by_name
                    .get(v.name.as_str())
                    .map(|o| o.what.as_str())
                    .unwrap_or("");
                let cut_note = via_cuts_info
                    .get(&v.name)
                    .cloned()
                    .unwrap_or_else(|| "1×".to_owned());
                let free_x = na.map_or(v.at.is_none(), |a| a.free_x);
                let col_via = na.is_some_and(|a| a.col_via);
                let way = via_way.get(&v.name).copied().unwrap_or("1");
                let drawn_via_shapes = drawn_by_owner
                    .get(v.name.as_str())
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                let mut via_metals: Vec<&str> = vec![v.bottom.as_str(), v.top.as_str()];
                for s in drawn_via_shapes {
                    if !is_cut_layer(&s.layer) && !via_metals.contains(&s.layer.as_str()) {
                        via_metals.push(s.layer.as_str());
                    }
                }
                let no_end_pad = no_end_pad_rules.iter().any(|r| {
                    let net_ok = r.nets.is_empty() || r.nets.iter().any(|n| n == &net_name);
                    let at_ok = r.at.is_empty() || r.at.iter().any(|a| a == &v.name);
                    let layer_ok = r.layers.is_empty()
                        || via_metals.iter().any(|m| r.layers.iter().any(|l| l == m));
                    net_ok && at_ok && layer_ok
                });

                let mut held_by = na.map(|a| a.held_by.clone()).unwrap_or_default();
                held_by.insert(
                    0,
                    format!("Joins `{}` ↔ `{}` on `{net_name}`.", v.bottom, v.top),
                );
                let mut left_open = na.map(|a| a.left_open.clone()).unwrap_or_default();
                if left_open.is_empty() {
                    left_open.push("Both axes fixed by row/contact anchors.".to_owned());
                }
                let prop_note = format!(
                    "Lowered at ({:.3}, {:.3}) µm; cuts: {cut_note}.",
                    px * 1e-3,
                    py * 1e-3
                );

                let ent_idx = entities.len();
                entity_by_name.insert(v.name.clone(), ent_idx);
                entities.push(EntityItem {
                    name: v.name.clone(),
                    kind: "via".to_owned(),
                    title: format!("Via `{}` ({} ↔ {}, {})", v.name, v.bottom, v.top, net_name),
                    source: src,
                    net: ni,
                    device: None,
                    layer: cut_l.or(Some(top_l)),
                    anchored: Some(!free_x),
                    freedom: if free_x {
                        "free".to_owned()
                    } else {
                        "anchored".to_owned()
                    },
                    l_box: [lx - 5.0, ly - 5.0, lx + 5.0, ly + 5.0],
                    p_box: [px - 150.0, py - 150.0, px + 150.0, py + 150.0],
                    detail: format!(
                        "Via `{}` joining {} to {} on `{}` [{}]{}. {prop_note}",
                        v.name,
                        v.bottom,
                        v.top,
                        net_name,
                        cut_note,
                        if what.is_empty() {
                            String::new()
                        } else {
                            format!(" — {what}")
                        },
                    ),
                    held_by,
                    left_open,
                    prop_note,
                    mates: Vec::new(),
                    nbrs: Vec::new(),
                    unord: Vec::new(),
                    statements: Vec::new(),
                    overlays: Vec::new(),
                });

                vias.push(ViaGlyphItem {
                    entity: ent_idx,
                    kind: "via".to_owned(),
                    free_x,
                    col_via,
                    way: way.to_owned(),
                    no_end_pad,
                    lx,
                    ly,
                    px,
                    py,
                    net: ni,
                });

                emitted_drawn_owners.insert(v.name.as_str());
                let l_pad = [lx - 4.0, ly - 4.0, lx + 4.0, ly + 4.0];
                let l_cut = [lx - 2.2, ly - 2.2, lx + 2.2, ly + 2.2];
                if !drawn_via_shapes.is_empty() {
                    // Emit every actual lowered shape of this via (including
                    // multi-cut arrays and intermediate pads/cuts of stacked
                    // vias such as `m1` <-> `m3`!).
                    for s in drawn_via_shapes {
                        let Some(r) = s.rect.as_option() else {
                            continue;
                        };
                        let pr = [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64];
                        let is_cut = is_cut_layer(&s.layer);
                        let grp = if is_cut {
                            let cg = next_group;
                            next_group += 1;
                            cg
                        } else {
                            ni.map_or(0, |n| 10_000 + n)
                        };
                        morph_rects.push(MorphRect {
                            layer: layer_idx(&s.layer),
                            l: if is_cut { l_cut } else { l_pad },
                            p: pr,
                            net: ni,
                            device: None,
                            entity: Some(ent_idx),
                            group: grp,
                            gds_key: gds_key(&s.layer),
                        });
                    }
                } else {
                    morph_rects.push(MorphRect {
                        layer: bot_l,
                        l: l_pad,
                        p: [px - 150.0, py - 150.0, px + 150.0, py + 150.0],
                        net: ni,
                        device: None,
                        entity: Some(ent_idx),
                        group: ni.map_or(0, |n| 10_000 + n),
                        gds_key: gds_key(&v.bottom),
                    });
                    morph_rects.push(MorphRect {
                        layer: top_l,
                        l: l_pad,
                        p: [px - 150.0, py - 150.0, px + 150.0, py + 150.0],
                        net: ni,
                        device: None,
                        entity: Some(ent_idx),
                        group: ni.map_or(0, |n| 10_000 + n),
                        gds_key: gds_key(&v.top),
                    });
                    if let (Some(cl), Some(cname)) = (cut_l, cut_name) {
                        morph_rects.push(MorphRect {
                            layer: cl,
                            l: l_cut,
                            p: [px - 85.0, py - 85.0, px + 85.0, py + 85.0],
                            net: ni,
                            device: None,
                            entity: Some(ent_idx),
                            group: 30_000 + ent_idx,
                            gds_key: gds_key(cname),
                        });
                    }
                }
            }
            Some(node::Kind::Junction(j)) if j.reaching => {
                let Some(&(lx, ly)) = logical.nodes.get(&j.name) else {
                    continue;
                };
                let (px, py) = prop_points.get(&j.name).copied().unwrap_or((lx, ly));
                let net_name = node_nets.get(&j.name).cloned().unwrap_or_default();
                let ni = net_index.get(&net_name).copied();
                let na = logical.node_analysis.get(&j.name);
                let free_x = na.is_none_or(|a| a.free_x);
                let prop_note = format!("Lowered end at ({:.3}, {:.3}) µm.", px * 1e-3, py * 1e-3);
                let ent_idx = entities.len();
                entity_by_name.insert(j.name.clone(), ent_idx);
                entities.push(EntityItem {
                    name: j.name.clone(),
                    kind: "end".to_owned(),
                    title: format!("Free end `{}` ({net_name})", j.name),
                    source: origin_by_name
                        .get(j.name.as_str())
                        .map(|o| format_origin(o))
                        .unwrap_or_default(),
                    net: ni,
                    device: None,
                    layer: Some(layer_idx(&j.layer)),
                    anchored: Some(!free_x),
                    freedom: if free_x {
                        "free".to_owned()
                    } else {
                        "anchored".to_owned()
                    },
                    l_box: [lx - 4.0, ly - 4.0, lx + 4.0, ly + 4.0],
                    p_box: [px - 120.0, py - 120.0, px + 120.0, py + 120.0],
                    detail: format!(
                        "Reaching junction `{}` on {} (net `{net_name}`). {prop_note}",
                        j.name, j.layer
                    ),
                    held_by: na.map(|a| a.held_by.clone()).unwrap_or_default(),
                    left_open: na.map(|a| a.left_open.clone()).unwrap_or_default(),
                    prop_note,
                    mates: Vec::new(),
                    nbrs: Vec::new(),
                    unord: Vec::new(),
                    statements: Vec::new(),
                    overlays: Vec::new(),
                });
                vias.push(ViaGlyphItem {
                    entity: ent_idx,
                    kind: "end".to_owned(),
                    free_x,
                    col_via: false,
                    way: "1".to_owned(),
                    no_end_pad: false,
                    lx,
                    ly,
                    px,
                    py,
                    net: ni,
                });
            }
            Some(node::Kind::Boundary(b))
                if matches!(
                    b.side.as_known(),
                    Some(boundary::Side::TOP | boundary::Side::BOTTOM)
                ) =>
            {
                let Some(&(lx, ly)) = logical.nodes.get(&b.name) else {
                    continue;
                };
                let (px, py) = prop_points.get(&b.name).copied().unwrap_or((lx, ly));
                let net_name = node_nets.get(&b.name).cloned().unwrap_or_default();
                let ni = net_index.get(&net_name).copied();
                let na = logical.node_analysis.get(&b.name);
                let free_x = na.is_some_and(|a| a.free_x);
                let is_top = b.side.as_known() == Some(boundary::Side::TOP);
                let prop_note = format!(
                    "Lowered edge pin at ({:.3}, {:.3}) µm.",
                    px * 1e-3,
                    py * 1e-3
                );
                let ent_idx = entities.len();
                entity_by_name.insert(b.name.clone(), ent_idx);
                entities.push(EntityItem {
                    name: b.name.clone(),
                    kind: "edge".to_owned(),
                    title: format!(
                        "{} edge pin `{}` ({net_name})",
                        if is_top { "Top" } else { "Bottom" },
                        b.name
                    ),
                    source: origin_by_name
                        .get(b.name.as_str())
                        .map(|o| format_origin(o))
                        .unwrap_or_default(),
                    net: ni,
                    device: None,
                    layer: Some(layer_idx(&b.layer)),
                    anchored: Some(!free_x),
                    freedom: if free_x {
                        "free".to_owned()
                    } else {
                        "anchored".to_owned()
                    },
                    l_box: [lx - 4.0, ly - 4.0, lx + 4.0, ly + 4.0],
                    p_box: [px - 120.0, py - 120.0, px + 120.0, py + 120.0],
                    detail: format!(
                        "Boundary pin `{}` at {} edge on {} (net `{net_name}`). {prop_note}",
                        b.name,
                        if is_top { "top" } else { "bottom" },
                        b.layer
                    ),
                    held_by: na.map(|a| a.held_by.clone()).unwrap_or_default(),
                    left_open: na.map(|a| a.left_open.clone()).unwrap_or_default(),
                    prop_note,
                    mates: Vec::new(),
                    nbrs: Vec::new(),
                    unord: Vec::new(),
                    statements: Vec::new(),
                    overlays: Vec::new(),
                });
                vias.push(ViaGlyphItem {
                    entity: ent_idx,
                    kind: if is_top { "top" } else { "bot" }.to_owned(),
                    free_x,
                    col_via: false,
                    way: "1".to_owned(),
                    no_end_pad: false,
                    lx,
                    ly,
                    px,
                    py,
                    net: ni,
                });
            }
            _ => {}
        }
    }

    // Emit any remaining lowered routing shapes whose synthetic owners
    // (`$native_join:...`, `$pad_join:...`, etc.) do not correspond to a single
    // graph segment or via so Proportional mode and Mask highlights match the
    // lowered metal geometry completely.
    for (owner, shapes) in &drawn_by_owner {
        if emitted_drawn_owners.contains(owner) {
            continue;
        }
        for s in shapes {
            let Some(r) = s.rect.as_option() else {
                continue;
            };
            let ni = net_index.get(&s.net).copied();
            prop_only_rects.push(MorphRect {
                layer: layer_idx(&s.layer),
                l: cell_l,
                p: [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64],
                net: ni,
                device: None,
                entity: None,
                group: ni.map_or(0, |n| 10_000 + n),
                gds_key: gds_key(&s.layer),
            });
        }
    }

    // -------------------------------------------------------------------------
    // 4b. Row Gap & Inter-Frame Gap Annotations (`gap_labels`)
    // -------------------------------------------------------------------------
    let drawn_row_gaps: BTreeMap<
        (String, String),
        &lowering_rust_proto::ledare::lowering::GapTaken,
    > = inputs
        .drawn
        .and_then(|d| d.choices.as_option())
        .map(|ch| {
            ch.gaps
                .iter()
                .map(|g| ((g.upper.clone(), g.lower.clone()), g))
                .collect()
        })
        .unwrap_or_default();

    if let Some(last_lf) = logical.frames.last() {
        let frame_l_box = frame_l_by_key.get(&last_lf.name).copied().unwrap_or(cell_l);
        let frame_p_box = frame_p_by_key.get(&last_lf.name).copied().unwrap_or(cell_p);
        for pair in last_lf.rows_top_down.windows(2) {
            let (ru, rl) = (&pair[0], &pair[1]);
            let (Some(lru), Some(lrl)) = (logical.rows.get(ru), logical.rows.get(rl)) else {
                continue;
            };
            let g_taken = drawn_row_gaps
                .get(&(ru.clone(), rl.clone()))
                .or_else(|| drawn_row_gaps.get(&(rl.clone(), ru.clone())))
                .copied();
            let (l_text, exact) = match g_taken
                .and_then(|g| g.stated.as_option())
                .and_then(|s| s.gap.as_ref())
            {
                Some(gap::Gap::Nm(0)) => ("gap=0 (exact)".to_owned(), true),
                Some(gap::Gap::Nm(nm)) => (format!("gap={:.2} µm", *nm as f64 * 1e-3), true),
                Some(gap::Gap::AtLeast(nm)) if *nm > 0 => {
                    (format!("↕ ≥{:.2} µm", *nm as f64 * 1e-3), false)
                }
                _ => ("↕ auto".to_owned(), false),
            };
            let p_text = if let Some(gt) = g_taken {
                if exact {
                    format!("{:.2} µm (exact)", gt.nm as f64 * 1e-3)
                } else {
                    format!("↕ {:.2} µm", gt.nm as f64 * 1e-3)
                }
            } else {
                l_text.clone()
            };
            let ly = (lru.y0 + lrl.y1) * 0.5;
            let py = match (
                prop_row_by_name
                    .get(ru.as_str())
                    .and_then(|r| r.envelope.as_option()),
                prop_row_by_name
                    .get(rl.as_str())
                    .and_then(|r| r.envelope.as_option()),
            ) {
                (Some(eu), Some(el)) => (eu.y0 as f64 + el.y1 as f64) * 0.5,
                _ => ly,
            };
            gap_labels.push(GapLabelItem {
                l_text,
                p_text,
                exact,
                vertical: true,
                lx: frame_l_box[2],
                ly,
                px: frame_p_box[2],
                py,
            });
        }
    }

    if multi_frame {
        let fg_map: BTreeMap<(&str, &str), &lowering_rust_proto::ledare::lowering::FrameGapTaken> =
            inputs
                .drawn
                .and_then(|d| d.choices.as_option())
                .map(|ch| {
                    ch.frame_gaps
                        .iter()
                        .map(|fg| ((fg.left.as_str(), fg.right.as_str()), fg))
                        .collect()
                })
                .unwrap_or_default();
        for pair in frames.windows(2) {
            let (fl, fr) = (&pair[0], &pair[1]);
            let fg = fg_map.get(&(fl.name.as_str(), fr.name.as_str())).copied();
            let (l_text, exact) = match fg
                .and_then(|g| g.stated.as_option())
                .and_then(|s| s.gap.as_ref())
            {
                Some(gap::Gap::Nm(nm)) => (format!("↔ {:.2} µm (exact)", *nm as f64 * 1e-3), true),
                Some(gap::Gap::AtLeast(nm)) if *nm > 0 => {
                    (format!("↔ ≥{:.2} µm", *nm as f64 * 1e-3), false)
                }
                _ => ("↔ auto".to_owned(), false),
            };
            let p_text = if let Some(g) = fg {
                format!("↔ {:.2} µm", g.nm as f64 * 1e-3)
            } else {
                format!("↔ {:.2} µm", (fr.p[0] - fl.p[2]).max(0.0) * 1e-3)
            };
            gap_labels.push(GapLabelItem {
                l_text,
                p_text,
                exact,
                vertical: false,
                lx: (fl.l[2] + fr.l[0]) * 0.5,
                ly: fl.l[3].min(fr.l[3]) + 10.0,
                px: (fl.p[2] + fr.p[0]) * 0.5,
                py: fl.p[3].min(fr.p[3]) + 320.0,
            });
        }
    }

    // -------------------------------------------------------------------------
    // 5. Attach Pre-Lowering Constraint Overlays (`RangeBand`, `HardWall`,
    //    `FreeArrow`, `Mate`) and `mates`/`nbrs`/`unord` to All Entities
    // -------------------------------------------------------------------------
    attach_constraint_overlays(
        &logical,
        &prop_points,
        &prop_row_by_name,
        &prop_obj_rect,
        &track_prop_y,
        &col_prop_x,
        cell_l,
        cell_p,
        &entity_by_name,
        &mut entities,
    );

    // -------------------------------------------------------------------------
    // 6. Statements, Constraints, & Solver Choices
    // -------------------------------------------------------------------------
    let mut statements: Vec<StatementItem> = Vec::new();

    // 6a. Symmetry correspondences (`mirror_x`, `half_turn`, `mirror_y`).
    for (idx, corr) in graph.correspondences.iter().enumerate() {
        let kind_name = match corr.transform.as_known() {
            Some(correspondence::Transform::MIRROR_X) => "mirror_x",
            Some(correspondence::Transform::MIRROR_Y) => "mirror_y",
            Some(correspondence::Transform::HALF_TURN) => "half_turn",
            _ => "symmetry",
        };
        let src = origin_by_name
            .get(corr.name.as_str())
            .map(|o| format_origin(o))
            .unwrap_or_default();

        let mut overlays = Vec::new();
        let mut stmt_nets: BTreeSet<usize> = BTreeSet::new();
        let mut stmt_ents: BTreeSet<usize> = BTreeSet::new();

        if let Some(f0) = frames.first() {
            if kind_name == "mirror_x" {
                overlays.push(OverlayKind::Axis {
                    l: [f0.l_axis_x, cell_l[1] - 10.0, f0.l_axis_x, cell_l[3] + 10.0],
                    p: [
                        f0.p_axis_x,
                        cell_p[1] - 300.0,
                        f0.p_axis_x,
                        cell_p[3] + 300.0,
                    ],
                    label: "mirror_x axis".to_owned(),
                });
            } else if kind_name == "mirror_y" {
                let lmy = (f0.l[1] + f0.l[3]) * 0.5;
                let pmy = (f0.p[1] + f0.p[3]) * 0.5;
                overlays.push(OverlayKind::Axis {
                    l: [cell_l[0] - 10.0, lmy, cell_l[2] + 10.0, lmy],
                    p: [cell_p[0] - 300.0, pmy, cell_p[2] + 300.0, pmy],
                    label: "mirror_y axis".to_owned(),
                });
            }
        }
        for pair in &corr.pairs {
            if pair.first != pair.second
                && let (Some(&(lx1, ly1)), Some(&(lx2, ly2))) = (
                    logical.nodes.get(&pair.first),
                    logical.nodes.get(&pair.second),
                )
            {
                let (px1, py1) = prop_points.get(&pair.first).copied().unwrap_or((lx1, ly1));
                let (px2, py2) = prop_points.get(&pair.second).copied().unwrap_or((lx2, ly2));
                overlays.push(OverlayKind::Mate {
                    l: [lx1, ly1, lx2, ly2],
                    p: [px1, py1, px2, py2],
                    label: String::new(),
                });
            }
            for node_name in [&pair.first, &pair.second] {
                if let Some(net) = node_nets.get(node_name)
                    && let Some(&ni) = net_index.get(net)
                {
                    stmt_nets.insert(ni);
                }
                if let Some(&ei) = entity_by_name.get(node_name) {
                    stmt_ents.insert(ei);
                }
            }
            if let (Some(n1), Some(n2)) = (node_nets.get(&pair.first), node_nets.get(&pair.second))
                && n1 != n2
            {
                if let Some(&i1) = net_index.get(n1) {
                    nets[i1].mate = n2.clone();
                }
                if let Some(&i2) = net_index.get(n2) {
                    nets[i2].mate = n1.clone();
                }
            }
        }

        let si = statements.len();
        for &ei in &stmt_ents {
            entities[ei].statements.push(si);
        }
        statements.push(StatementItem {
            id: format!("sym-{idx}"),
            kind: "symmetry".to_owned(),
            badge: "SYM".to_owned(),
            title: corr.name.clone(),
            source: src,
            why: String::new(),
            detail: format!(
                "{kind_name} correspondence pairing {} node pair(s).",
                corr.pairs.len()
            ),
            nets: stmt_nets.into_iter().collect(),
            devices: Vec::new(),
            entities: stmt_ents.into_iter().collect(),
            overlays,
        });
    }

    // 6b. Graph Width, Spacing, SameMetal, Distance statements.
    for (idx, w) in graph.widths.iter().enumerate() {
        let ni_list: Vec<usize> = w
            .nets
            .iter()
            .filter_map(|n| net_index.get(n).copied())
            .collect();
        let rule_txt = format!("width {:.3} µm", w.nm as f64 * 1e-3);
        for &ni in &ni_list {
            nets[ni].rules.push(rule_txt.clone());
        }
        let src = origin_by_name
            .get(w.name.as_str())
            .map(|o| format_origin(o))
            .unwrap_or_default();
        statements.push(StatementItem {
            id: format!("width-{idx}"),
            kind: "width".to_owned(),
            badge: "WID".to_owned(),
            title: format!(
                "width({}) = {:.3} µm",
                w.nets.join(", "),
                w.nm as f64 * 1e-3
            ),
            source: src,
            why: String::new(),
            detail: format!(
                "Draws segments of {} at {:.3} µm{}.",
                w.nets.join(", "),
                w.nm as f64 * 1e-3,
                if w.layers.is_empty() {
                    String::new()
                } else {
                    format!(" on {}", w.layers.join(", "))
                }
            ),
            nets: ni_list,
            devices: Vec::new(),
            entities: Vec::new(),
            overlays: Vec::new(),
        });
    }
    for (idx, sp) in graph.spacings.iter().enumerate() {
        let mut ni_list: Vec<usize> = Vec::new();
        for n in sp.a.iter().chain(&sp.b) {
            if let Some(&ni) = net_index.get(n) {
                if !ni_list.contains(&ni) {
                    ni_list.push(ni);
                }
                nets[ni].rules.push(format!("spacing {}×", sp.times));
            }
        }
        let src = origin_by_name
            .get(sp.name.as_str())
            .map(|o| format_origin(o))
            .unwrap_or_default();
        statements.push(StatementItem {
            id: format!("space-{idx}"),
            kind: "spacing".to_owned(),
            badge: "SPC".to_owned(),
            title: format!(
                "spacing({}, {}) = {}×",
                sp.a.join(", "),
                sp.b.join(", "),
                sp.times
            ),
            source: src,
            why: String::new(),
            detail: format!(
                "Keeps metal of [{}] at least {}× minimum space from [{}].",
                sp.a.join(", "),
                sp.times,
                sp.b.join(", ")
            ),
            nets: ni_list,
            devices: Vec::new(),
            entities: Vec::new(),
            overlays: Vec::new(),
        });
    }
    for (idx, sm) in graph.same_metals.iter().enumerate() {
        let cov = match sm.coverage.as_known() {
            Some(same_metal::Coverage::NONE) => "none",
            Some(same_metal::Coverage::EQUAL) => "equal",
            _ => "unspecified",
        };
        let dev_ids: Vec<usize> = sm
            .members
            .iter()
            .filter_map(|m| device_index.get(m).copied())
            .collect();
        let overlays: Vec<OverlayKind> = dev_ids
            .iter()
            .map(|&di| OverlayKind::Band {
                l: devices[di].l_box,
                p: devices[di].p_box,
                label: format!("same_metal({cov})"),
                tone: "warn".to_owned(),
            })
            .collect();
        let src = origin_by_name
            .get(sm.name.as_str())
            .copied()
            .map(&format_origin)
            .unwrap_or_default();
        statements.push(StatementItem {
            id: format!("samemetal-{idx}"),
            kind: "same_metal".to_owned(),
            badge: "MET".to_owned(),
            title: format!("same_metal([{}], {cov})", sm.members.join(", ")),
            source: src,
            why: String::new(),
            detail: format!(
                "Requires `{cov}` metal coverage over the gates of matched group [{}].",
                sm.members.join(", ")
            ),
            nets: Vec::new(),
            devices: dev_ids,
            entities: Vec::new(),
            overlays,
        });
    }
    for (idx, dist) in graph.distances.iter().enumerate() {
        let mut overlays = Vec::new();
        let mut ent_ids = Vec::new();
        let pt_of = |name: &str| -> Option<([f64; 2], [f64; 2])> {
            if let Some(&(lx, ly)) = logical.nodes.get(name) {
                let (px, py) = prop_points.get(name).copied().unwrap_or((lx, ly));
                return Some(([lx, ly], [px, py]));
            }
            if let Some(&ei) = entity_by_name.get(name) {
                let lb = entities[ei].l_box;
                let pb = entities[ei].p_box;
                return Some((
                    [(lb[0] + lb[2]) * 0.5, (lb[1] + lb[3]) * 0.5],
                    [(pb[0] + pb[2]) * 0.5, (pb[1] + pb[3]) * 0.5],
                ));
            }
            None
        };
        if let Some(&ei) = entity_by_name.get(&dist.first) {
            ent_ids.push(ei);
        }
        if let Some(&ei) = entity_by_name.get(&dist.second)
            && !ent_ids.contains(&ei)
        {
            ent_ids.push(ei);
        }
        if let (Some((l1, p1)), Some((l2, p2))) = (pt_of(&dist.first), pt_of(&dist.second)) {
            overlays.push(OverlayKind::Mate {
                l: [l1[0], l1[1], l2[0], l2[1]],
                p: [p1[0], p1[1], p2[0], p2[1]],
                label: format!("≤ {:.2} µm", dist.most as f64 * 1e-3),
            });
        }
        let src = origin_by_name
            .get(dist.name.as_str())
            .copied()
            .map(&format_origin)
            .unwrap_or_default();
        let label = if dist.label.is_empty() {
            format!(
                "distance({}, {}) ≤ {:.3} µm",
                dist.first,
                dist.second,
                dist.most as f64 * 1e-3
            )
        } else {
            dist.label.clone()
        };
        statements.push(StatementItem {
            id: format!("dist-{idx}"),
            kind: "distance".to_owned(),
            badge: "DST".to_owned(),
            title: label,
            source: src,
            why: String::new(),
            detail: format!(
                "Holds `{}` and `{}` within {:.3} µm across x.",
                dist.first,
                dist.second,
                dist.most as f64 * 1e-3
            ),
            nets: Vec::new(),
            devices: Vec::new(),
            entities: ent_ids,
            overlays,
        });
    }

    // 6c. Statements (`rows_statements` + `expanded.statements`).
    let all_stmts = inputs
        .rows_statements
        .into_iter()
        .flat_map(|s| s.statements.iter())
        .chain(inputs.expanded.statements.iter());
    for (idx, st) in all_stmts.enumerate() {
        if let Some(item) = statement_from_proto(
            idx,
            st,
            &net_index,
            &device_index,
            &entity_by_name,
            &entities,
            &devices,
            &mut nets,
        ) {
            statements.push(item);
        }
    }

    // 6d. Meets, PassThrough, FillExclusions, OpenLayers, Abut, PinsAt,
    //     TopToBottom, Unpaired, Tap Reaches, Guard Rings, Child MatchedGroups.
    for (idx, m) in inputs.expanded.meets.iter().enumerate() {
        let ni = net_index.get(&m.net).copied().into_iter().collect();
        let mut overlays = Vec::new();
        for cname in m.a.iter().chain(&m.b) {
            if let Some(&lr) = logical.contacts.get(cname) {
                let pr = prop_pins
                    .get(cname.as_str())
                    .and_then(|s| s.rect.as_option())
                    .map(|r| [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64])
                    .unwrap_or(lr);
                overlays.push(OverlayKind::Band {
                    l: lr,
                    p: pr,
                    label: String::new(),
                    tone: "clear".to_owned(),
                });
            }
        }
        statements.push(StatementItem {
            id: format!("meet-{idx}"),
            kind: "meet".to_owned(),
            badge: "MEET".to_owned(),
            title: m.name.clone(),
            source: format_loc(m.start),
            why: String::new(),
            detail: format!(
                "Abutting seam pins on net `{}` ({} upper ↔ {} lower contacts).",
                m.net,
                m.a.len(),
                m.b.len()
            ),
            nets: ni,
            devices: Vec::new(),
            entities: Vec::new(),
            overlays,
        });
    }
    if !inputs.expanded.passed.is_empty() {
        let ports: Vec<&str> = inputs
            .expanded
            .passed
            .iter()
            .map(|p| p.port.as_str())
            .collect();
        let ni: Vec<usize> = ports
            .iter()
            .filter_map(|p| net_index.get(*p).copied())
            .collect();
        statements.push(StatementItem {
            id: "pass-through".to_owned(),
            kind: "pass_through".to_owned(),
            badge: "PASS".to_owned(),
            title: format!("pass_through({})", ports.join(", ")),
            source: String::new(),
            why: String::new(),
            detail: format!(
                "Re-exports {} child cell port(s) directly as parent pins.",
                ports.len()
            ),
            nets: ni,
            devices: Vec::new(),
            entities: Vec::new(),
            overlays: Vec::new(),
        });
    }
    for (idx, fe) in inputs.expanded.fill_exclusions.iter().enumerate() {
        let dev_ids: Vec<usize> = fe
            .members
            .iter()
            .filter_map(|m| device_index.get(m).copied())
            .collect();
        let overlays: Vec<OverlayKind> = dev_ids
            .iter()
            .map(|&di| OverlayKind::Band {
                l: devices[di].l_box,
                p: devices[di].p_box,
                label: "exclude_fill".to_owned(),
                tone: "warn".to_owned(),
            })
            .collect();
        statements.push(StatementItem {
            id: format!("fill-excl-{idx}"),
            kind: "exclude_fill".to_owned(),
            badge: "FILL".to_owned(),
            title: format!("exclude_fill({})", fe.members.join(", ")),
            source: String::new(),
            why: fe.why.trim().to_owned(),
            detail: format!(
                "Keeps foundry dummy fill off {} and merges their exclusions across gaps.",
                fe.members.join(", ")
            ),
            nets: Vec::new(),
            devices: dev_ids,
            entities: Vec::new(),
            overlays,
        });
    }
    for (idx, ol) in inputs.expanded.open_layers.iter().enumerate() {
        statements.push(StatementItem {
            id: format!("open-layers-{idx}"),
            kind: "leave_open".to_owned(),
            badge: "OPEN".to_owned(),
            title: format!("leave_open([{}])", ol.layers.join(", ")),
            source: String::new(),
            why: ol.why.trim().to_owned(),
            detail: format!(
                "Leaves {} open without fill marks so parent cells may route over this block.",
                ol.layers.join(", ")
            ),
            nets: Vec::new(),
            devices: Vec::new(),
            entities: Vec::new(),
            overlays: Vec::new(),
        });
    }
    if !inputs.expanded.abut.is_empty() {
        let mut abut_overlays = Vec::new();
        for side in &inputs.expanded.abut {
            match side.as_str() {
                "top" => abut_overlays.push(OverlayKind::HardWall {
                    l: [cell_l[0], cell_l[3], cell_l[2], cell_l[3]],
                    p: [cell_p[0], cell_p[3], cell_p[2], cell_p[3]],
                    label: "abut top".to_owned(),
                    horizontal: true,
                    side: -1,
                }),
                "bottom" => abut_overlays.push(OverlayKind::HardWall {
                    l: [cell_l[0], cell_l[1], cell_l[2], cell_l[1]],
                    p: [cell_p[0], cell_p[1], cell_p[2], cell_p[1]],
                    label: "abut bottom".to_owned(),
                    horizontal: true,
                    side: 1,
                }),
                "left" => abut_overlays.push(OverlayKind::HardWall {
                    l: [cell_l[0], cell_l[1], cell_l[0], cell_l[3]],
                    p: [cell_p[0], cell_p[1], cell_p[0], cell_p[3]],
                    label: "abut left".to_owned(),
                    horizontal: false,
                    side: -1,
                }),
                "right" => abut_overlays.push(OverlayKind::HardWall {
                    l: [cell_l[2], cell_l[1], cell_l[2], cell_l[3]],
                    p: [cell_p[2], cell_p[1], cell_p[2], cell_p[3]],
                    label: "abut right".to_owned(),
                    horizontal: false,
                    side: 1,
                }),
                _ => {}
            }
        }
        statements.push(StatementItem {
            id: "abut".to_owned(),
            kind: "abut".to_owned(),
            badge: "ABUT".to_owned(),
            title: format!("abut({})", inputs.expanded.abut.join(", ")),
            source: String::new(),
            why: String::new(),
            detail: format!(
                "Cell abuts neighbours on edge(s): {}.",
                inputs.expanded.abut.join(", ")
            ),
            nets: Vec::new(),
            devices: Vec::new(),
            entities: Vec::new(),
            overlays: abut_overlays,
        });
    }
    if !inputs.expanded.pins_at.is_empty() {
        let mut desc = Vec::new();
        let mut ni = Vec::new();
        let mut pin_overlays = Vec::new();
        for p in &inputs.expanded.pins_at {
            let pos = match p.at.as_option().and_then(|l| l.value.as_ref()) {
                Some(units_rust_proto::ledare::length::Value::Nm(nm)) => {
                    format!("{:.2} µm", *nm as f64 * 1e-3)
                }
                Some(units_rust_proto::ledare::length::Value::Um(um)) => {
                    format!("{um:.2} µm")
                }
                None => "?".to_owned(),
            };
            let tag = format!("{}={pos}", p.port);
            desc.push(tag.clone());
            if let Some(&idx) = net_index.get(&p.port) {
                ni.push(idx);
                for v in &vias {
                    if v.net == Some(idx)
                        && matches!(v.kind.as_str(), "top" | "bot" | "left" | "right")
                    {
                        pin_overlays.push(OverlayKind::Badge {
                            l: [v.lx, v.ly],
                            p: [v.px, v.py],
                            label: tag.clone(),
                            tone: "info".to_owned(),
                        });
                    }
                }
            }
        }
        statements.push(StatementItem {
            id: "pins-at".to_owned(),
            kind: "pins_at".to_owned(),
            badge: "PIN".to_owned(),
            title: format!("pins_at({})", desc.join(", ")),
            source: String::new(),
            why: String::new(),
            detail: format!(
                "Fixes boundary port pin coordinate(s): {}.",
                desc.join(", ")
            ),
            nets: ni,
            devices: Vec::new(),
            entities: Vec::new(),
            overlays: pin_overlays,
        });
    }
    if inputs.expanded.top_to_bottom {
        statements.push(StatementItem {
            id: "top-to-bottom".to_owned(),
            kind: "top_to_bottom".to_owned(),
            badge: "SYM".to_owned(),
            title: "top_to_bottom symmetry".to_owned(),
            source: String::new(),
            why: String::new(),
            detail: "Whole-cell mirror_y symmetry; dummy fill is mirrored across the middle row."
                .to_owned(),
            nets: Vec::new(),
            devices: Vec::new(),
            entities: Vec::new(),
            overlays: Vec::new(),
        });
    }
    for (idx, up) in inputs.expanded.unpaired.iter().enumerate() {
        let mut overlays = Vec::new();
        if let Some(&lr) = logical.contacts.get(&up.contact) {
            let pr = prop_pins
                .get(up.contact.as_str())
                .and_then(|s| s.rect.as_option())
                .map(|r| [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64])
                .unwrap_or(lr);
            overlays.push(OverlayKind::Badge {
                l: [(lr[0] + lr[2]) * 0.5, (lr[1] + lr[3]) * 0.5],
                p: [(pr[0] + pr[2]) * 0.5, (pr[1] + pr[3]) * 0.5],
                label: "unpaired".to_owned(),
                tone: "warn".to_owned(),
            });
        }
        statements.push(StatementItem {
            id: format!("unpaired-{idx}"),
            kind: "unpaired".to_owned(),
            badge: "WARN".to_owned(),
            title: format!("Unpaired pin: {}", up.pin),
            source: format_loc(up.start),
            why: String::new(),
            detail: format!(
                "{} has no mirror image under `{}` as placed.",
                up.pin, up.statement
            ),
            nets: Vec::new(),
            devices: Vec::new(),
            entities: Vec::new(),
            overlays,
        });
    }

    // Tap-distance latch-up reaches (`Rows.reaches` & `Rows.stepped`).
    for (idx, reach) in rows_prop.reaches.iter().enumerate() {
        let mut ent_ids = Vec::new();
        let mut overlays = Vec::new();
        if let (Some(&e_lo), Some(&e_hi)) = (
            entity_by_name.get(&reach.lower),
            entity_by_name.get(&reach.upper),
        ) {
            ent_ids.push(e_lo);
            if e_hi != e_lo {
                ent_ids.push(e_hi);
            }
            let lb_lo = entities[e_lo].l_box;
            let lb_hi = entities[e_hi].l_box;
            let pb_lo = entities[e_lo].p_box;
            let pb_hi = entities[e_hi].p_box;
            overlays.push(OverlayKind::Band {
                l: [
                    lb_lo[0].min(lb_hi[0]),
                    lb_lo[1].min(lb_hi[1]),
                    lb_lo[2].max(lb_hi[2]),
                    lb_lo[3].max(lb_hi[3]),
                ],
                p: [
                    pb_lo[0].min(pb_hi[0]),
                    pb_lo[1].min(pb_hi[1]),
                    pb_lo[2].max(pb_hi[2]),
                    pb_lo[3].max(pb_hi[3]),
                ],
                label: format!("tap ≤ {:.1} µm", reach.most as f64 * 1e-3),
                tone: "info".to_owned(),
            });
        }
        statements.push(StatementItem {
            id: format!("reach-{idx}"),
            kind: "tap_reach".to_owned(),
            badge: "TAP".to_owned(),
            title: format!(
                "Tap reach {} ↔ {} ≤ {:.2} µm",
                reach.lower,
                reach.upper,
                reach.most as f64 * 1e-3
            ),
            source: String::new(),
            why: reach.reason.trim().to_owned(),
            detail: format!(
                "Latch-up reach keeps row `{}` within {:.2} µm of `{}`.",
                reach.upper,
                reach.most as f64 * 1e-3,
                reach.lower
            ),
            nets: Vec::new(),
            devices: Vec::new(),
            entities: ent_ids,
            overlays,
        });
    }
    for (idx, stepped) in rows_prop.stepped.iter().enumerate() {
        let ent_ids = entity_by_name
            .get(&stepped.row)
            .copied()
            .into_iter()
            .collect();
        let limits: Vec<String> = stepped
            .steps
            .iter()
            .map(|s| format!("{:.1} µm", s.limit as f64 * 1e-3))
            .collect();
        statements.push(StatementItem {
            id: format!("stepped-reach-{idx}"),
            kind: "tap_reach".to_owned(),
            badge: "TAP".to_owned(),
            title: format!("Stepped tap reach on {}", stepped.row),
            source: String::new(),
            why: String::new(),
            detail: format!(
                "Row `{}` uses {} stepped latch-up limit(s): {}.",
                stepped.row,
                stepped.steps.len(),
                limits.join(", ")
            ),
            nets: Vec::new(),
            devices: Vec::new(),
            entities: ent_ids,
            overlays: Vec::new(),
        });
    }

    // Guard rings declared on tap rows (`Declarations` `Taps.ring`).
    if let Some(decl) = inputs.declarations {
        let mut rings: BTreeMap<String, (String, Vec<String>, String, String)> = BTreeMap::new();
        for frame in &decl.frames {
            for row in &frame.rows {
                if let Some(declared_row::Row::Taps(t)) = &row.row
                    && !t.ring.is_empty()
                {
                    let entry = rings.entry(t.ring.clone()).or_insert_with(|| {
                        (
                            t.net.clone(),
                            Vec::new(),
                            t.around.clone(),
                            t.source.clone().unwrap_or_default(),
                        )
                    });
                    entry.1.push(t.name.clone());
                }
            }
        }
        for (idx, (rname, (rnet, rrows, around, src))) in rings.into_iter().enumerate() {
            let ent_ids: Vec<usize> = rrows
                .iter()
                .filter_map(|r| entity_by_name.get(r).copied())
                .collect();
            let mut overlays = Vec::new();
            if !ent_ids.is_empty() {
                let mut lb = [
                    f64::INFINITY,
                    f64::INFINITY,
                    f64::NEG_INFINITY,
                    f64::NEG_INFINITY,
                ];
                let mut pb = lb;
                for &ei in &ent_ids {
                    let e = &entities[ei];
                    lb[0] = lb[0].min(e.l_box[0] - 8.0);
                    lb[1] = lb[1].min(e.l_box[1] - 4.0);
                    lb[2] = lb[2].max(e.l_box[2] + 8.0);
                    lb[3] = lb[3].max(e.l_box[3] + 4.0);
                    pb[0] = pb[0].min(e.p_box[0] - 300.0);
                    pb[1] = pb[1].min(e.p_box[1] - 200.0);
                    pb[2] = pb[2].max(e.p_box[2] + 300.0);
                    pb[3] = pb[3].max(e.p_box[3] + 200.0);
                }
                overlays.push(OverlayKind::Band {
                    l: lb,
                    p: pb,
                    label: format!("guard ring {rname} ({rnet})"),
                    tone: "clear".to_owned(),
                });
            }
            let ni = net_index.get(&rnet).copied().into_iter().collect();
            statements.push(StatementItem {
                id: format!("ring-{idx}"),
                kind: "guard_ring".to_owned(),
                badge: "RING".to_owned(),
                title: format!("Guard ring {rname} ({rnet})"),
                source: src,
                why: String::new(),
                detail: format!(
                    "Guard ring `{rname}` tied to `{rnet}` via tap row(s) [{}]{}.",
                    rrows.join(", "),
                    if around.is_empty() {
                        String::new()
                    } else {
                        format!(" around `{around}`")
                    }
                ),
                nets: ni,
                devices: Vec::new(),
                entities: ent_ids,
                overlays,
            });
        }
    }

    // Placed child blocks' matched groups (`Rows.matched_groups`).
    for (idx, mg) in rows_prop.matched_groups.iter().enumerate() {
        let mut flags = Vec::new();
        if mg.no_unrelated_conductors {
            flags.push("no unrelated conductors");
        }
        if mg.equal_metal_coverage {
            flags.push("equal metal coverage");
        }
        let mut overlays = Vec::new();
        for member in &mg.held {
            for ch in &member.channels {
                let pr = [ch.x0 as f64, ch.y0 as f64, ch.x1 as f64, ch.y1 as f64];
                let lr = map_prop_rect_to_logical(pr, &logical, rows_prop);
                overlays.push(OverlayKind::Band {
                    l: lr,
                    p: pr,
                    label: String::new(),
                    tone: "warn".to_owned(),
                });
            }
        }
        statements.push(StatementItem {
            id: format!("child-matched-{idx}"),
            kind: "matched_group".to_owned(),
            badge: "MCH".to_owned(),
            title: format!("Child matched group {}", mg.group),
            source: String::new(),
            why: String::new(),
            detail: format!(
                "Placed block matched group [{}]{}.",
                mg.members.join(", "),
                if flags.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", flags.join(", "))
                }
            ),
            nets: Vec::new(),
            devices: Vec::new(),
            entities: Vec::new(),
            overlays,
        });
    }

    // Collect `Contact.no_cuts` restrictions for static summary.
    let mut no_cut_notes: Vec<String> = Vec::new();
    for row in &rows_prop.rows {
        for c in &row.contacts {
            for nc in &c.no_cuts {
                no_cut_notes.push(format!("{}: no {} ({})", c.name, nc.cut, nc.why.trim()));
            }
        }
    }

    // 6e. Lowering choices (`Drawn.choices` & `Drawn.cuts_kept` & `Drawn.end_rooms`).
    let mut rooms_decided = 0usize;
    let mut cuts_kept_count = 0usize;
    let mut open_orders_taken = 0usize;
    let mut sides_taken_count = 0usize;
    let mut end_rooms_count = 0usize;

    if let Some(drawn) = inputs.drawn {
        for (idx, ck) in drawn.cuts_kept.iter().enumerate() {
            cuts_kept_count += 1;
            statements.push(StatementItem {
                id: format!("cut-kept-{idx}"),
                kind: "cut_kept".to_owned(),
                badge: "1×".to_owned(),
                title: format!("Kept 1-cut: {}", ck.choice),
                source: String::new(),
                why: ck.why.trim().to_owned(),
                detail: format!("Lowering kept `{}` at a single cut.", ck.choice),
                nets: Vec::new(),
                devices: Vec::new(),
                entities: Vec::new(),
                overlays: Vec::new(),
            });
        }

        if !drawn.end_rooms.is_empty() {
            end_rooms_count = drawn.end_rooms.len();
            let mut end_overlays = Vec::new();
            let mut end_ents = Vec::new();
            for owned in &drawn.end_rooms {
                if let Some(s) = owned.shape.as_option()
                    && let Some(r) = s.rect.as_option()
                {
                    let pr = [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64];
                    let lr = if let Some(&ei) = entity_by_name.get(&owned.owner) {
                        if !end_ents.contains(&ei) {
                            end_ents.push(ei);
                        }
                        let lb = entities[ei].l_box;
                        entities[ei].overlays.push(OverlayKind::Band {
                            l: [lb[0] - 2.0, lb[1] - 2.0, lb[2] + 2.0, lb[3] + 2.0],
                            p: pr,
                            label: format!("end_room({})", s.layer),
                            tone: "warn".to_owned(),
                        });
                        [lb[0] - 2.0, lb[1] - 2.0, lb[2] + 2.0, lb[3] + 2.0]
                    } else {
                        map_prop_rect_to_logical(pr, &logical, rows_prop)
                    };
                    end_overlays.push(OverlayKind::Band {
                        l: lr,
                        p: pr,
                        label: String::new(),
                        tone: "warn".to_owned(),
                    });
                }
            }
            statements.push(StatementItem {
                id: "end-rooms".to_owned(),
                kind: "end_rooms".to_owned(),
                badge: "PAD".to_owned(),
                title: format!("Kept end-pad rooms ({end_rooms_count})"),
                source: String::new(),
                why: String::new(),
                detail: format!(
                    "Lowering reserved {end_rooms_count} end-pad keepout room(s) for finish-stage pad drawing."
                ),
                nets: Vec::new(),
                devices: Vec::new(),
                entities: end_ents,
                overlays: end_overlays,
            });
        }

        if let Some(ch) = drawn.choices.as_option() {
            let mut solver_room_ents = Vec::new();
            let mut solver_room_overlays = Vec::new();
            let mut solver_room_notes = Vec::new();
            for room in &ch.rooms {
                let way_txt = match room.way.as_known() {
                    Some(cut_choice::Way::X) => "2×X",
                    Some(cut_choice::Way::Y) => "2×Y",
                    Some(cut_choice::Way::ONE_CUT) => "1×",
                    _ => "?",
                };
                let mode_txt = match room.mode.as_known() {
                    Some(room_taken::Mode::AUTO) => "auto",
                    Some(room_taken::Mode::HEURISTIC) => "heuristic",
                    Some(room_taken::Mode::STATED) => "stated",
                    _ => "auto",
                };
                for rv in &room.vias {
                    if let Some(&ei) = entity_by_name.get(&rv.via) {
                        entities[ei].prop_note.push_str(&format!(
                            " Cut choice: {way_txt} ({mode_txt}, `{}`).",
                            room.choice
                        ));
                        if !room.stated {
                            if !solver_room_ents.contains(&ei) {
                                solver_room_ents.push(ei);
                            }
                            let lb = entities[ei].l_box;
                            let pb = entities[ei].p_box;
                            solver_room_overlays.push(OverlayKind::Badge {
                                l: [(lb[0] + lb[2]) * 0.5, (lb[1] + lb[3]) * 0.5],
                                p: [(pb[0] + pb[2]) * 0.5, (pb[1] + pb[3]) * 0.5],
                                label: way_txt.to_owned(),
                                tone: "info".to_owned(),
                            });
                        }
                    }
                }
                if !room.stated {
                    rooms_decided += 1;
                    if solver_room_notes.len() < 8 {
                        solver_room_notes.push(format!("{}: {way_txt} ({mode_txt})", room.choice));
                    }
                }
            }
            if rooms_decided > 0 {
                statements.push(StatementItem {
                    id: "solver-rooms".to_owned(),
                    kind: "cut_rooms".to_owned(),
                    badge: "CUT".to_owned(),
                    title: format!("Solver via-cut choices ({rooms_decided})"),
                    source: String::new(),
                    why: String::new(),
                    detail: format!(
                        "Lowering decided {} via cut room(s): {}{}.",
                        rooms_decided,
                        solver_room_notes.join("; "),
                        if rooms_decided > solver_room_notes.len() {
                            "; …"
                        } else {
                            ""
                        }
                    ),
                    nets: Vec::new(),
                    devices: Vec::new(),
                    entities: solver_room_ents,
                    overlays: solver_room_overlays,
                });
            }

            let open_orders: Vec<_> = ch.orders.iter().filter(|o| o.open && !o.stated).collect();
            open_orders_taken = open_orders.len();
            if !open_orders.is_empty() {
                let mut ord_notes = Vec::new();
                let mut ord_overlays = Vec::new();
                let mut ord_ents = Vec::new();
                for ot in &open_orders {
                    let Some(ord) = ot.order.as_option() else {
                        continue;
                    };
                    let rel = format_ordered_relation(ord.relation.as_known());
                    if ord_notes.len() < 6 {
                        ord_notes.push(format!("{} {rel} {}", ord.first, ord.second));
                    }
                    if let (Some(&e1), Some(&e2)) = (
                        entity_by_name.get(&ord.first),
                        entity_by_name.get(&ord.second),
                    ) {
                        if !ord_ents.contains(&e1) {
                            ord_ents.push(e1);
                        }
                        if !ord_ents.contains(&e2) {
                            ord_ents.push(e2);
                        }
                        let b1l = entities[e1].l_box;
                        let b2l = entities[e2].l_box;
                        let b1p = entities[e1].p_box;
                        let b2p = entities[e2].p_box;
                        ord_overlays.push(OverlayKind::FreeArrow {
                            l: [
                                (b1l[0] + b1l[2]) * 0.5,
                                (b1l[1] + b1l[3]) * 0.5,
                                (b2l[0] + b2l[2]) * 0.5,
                                (b2l[1] + b2l[3]) * 0.5,
                            ],
                            p: [
                                (b1p[0] + b1p[2]) * 0.5,
                                (b1p[1] + b1p[3]) * 0.5,
                                (b2p[0] + b2p[2]) * 0.5,
                                (b2p[1] + b2p[3]) * 0.5,
                            ],
                            label: rel.to_owned(),
                        });
                    }
                }
                statements.push(StatementItem {
                    id: "solver-orders".to_owned(),
                    kind: "order_taken".to_owned(),
                    badge: "ORD".to_owned(),
                    title: format!("Solver-chosen open orders ({open_orders_taken})"),
                    source: String::new(),
                    why: String::new(),
                    detail: format!(
                        "Lowering completed {} open spatial order(s): {}{}.",
                        open_orders_taken,
                        ord_notes.join("; "),
                        if open_orders_taken > ord_notes.len() {
                            "; …"
                        } else {
                            ""
                        }
                    ),
                    nets: Vec::new(),
                    devices: Vec::new(),
                    entities: ord_ents,
                    overlays: ord_overlays,
                });
            }

            if !ch.sides.is_empty() {
                sides_taken_count = ch.sides.len();
                let mut side_notes = Vec::new();
                let mut side_ents = Vec::new();
                let mut side_overlays = Vec::new();
                for sd in &ch.sides {
                    let rel = format_ordered_relation(sd.relation.as_known());
                    if side_notes.len() < 6 {
                        side_notes.push(format!("{}({}) {rel} {}", sd.via, sd.layer, sd.other));
                    }
                    if let Some(&ei) = entity_by_name.get(&sd.via) {
                        entities[ei]
                            .prop_note
                            .push_str(&format!(" Pad side ({}): {rel} `{}`.", sd.layer, sd.other));
                        if !side_ents.contains(&ei) {
                            side_ents.push(ei);
                        }
                        let lb = entities[ei].l_box;
                        let pb = entities[ei].p_box;
                        side_overlays.push(OverlayKind::Badge {
                            l: [(lb[0] + lb[2]) * 0.5, (lb[1] + lb[3]) * 0.5],
                            p: [(pb[0] + pb[2]) * 0.5, (pb[1] + pb[3]) * 0.5],
                            label: rel.to_owned(),
                            tone: "info".to_owned(),
                        });
                    }
                }
                statements.push(StatementItem {
                    id: "solver-sides".to_owned(),
                    kind: "side_taken".to_owned(),
                    badge: "SIDE".to_owned(),
                    title: format!("Solver via-pad sides ({sides_taken_count})"),
                    source: String::new(),
                    why: String::new(),
                    detail: format!(
                        "Lowering chose {} via pad side(s): {}{}.",
                        sides_taken_count,
                        side_notes.join("; "),
                        if sides_taken_count > side_notes.len() {
                            "; …"
                        } else {
                            ""
                        }
                    ),
                    nets: Vec::new(),
                    devices: Vec::new(),
                    entities: side_ents,
                    overlays: side_overlays,
                });
            }

            for (idx, fg) in ch.frame_gaps.iter().enumerate() {
                let stated = format_gap(fg.stated.as_option());
                let mut fg_overlays = Vec::new();
                if let (Some(fl), Some(fr)) = (
                    frames.iter().find(|f| f.name == fg.left),
                    frames.iter().find(|f| f.name == fg.right),
                ) {
                    let ly0 = fl.l[1].min(fr.l[1]);
                    let ly1 = fl.l[3].max(fr.l[3]);
                    let py0 = fl.p[1].min(fr.p[1]);
                    let py1 = fl.p[3].max(fr.p[3]);
                    fg_overlays.push(OverlayKind::Band {
                        l: [fl.l[2].min(fr.l[0]), ly0, fl.l[2].max(fr.l[0]), ly1],
                        p: [fl.p[2].min(fr.p[0]), py0, fl.p[2].max(fr.p[0]), py1],
                        label: format!("↔ {:.2} µm", fg.nm as f64 * 1e-3),
                        tone: "clear".to_owned(),
                    });
                }
                statements.push(StatementItem {
                    id: format!("frame-gap-{idx}"),
                    kind: "gap".to_owned(),
                    badge: "GAP".to_owned(),
                    title: format!(
                        "Frame gap {} ↔ {}: {:.3} µm",
                        fg.left,
                        fg.right,
                        fg.nm as f64 * 1e-3
                    ),
                    source: String::new(),
                    why: String::new(),
                    detail: format!(
                        "Lowered gap between frames `{}` and `{}` is {:.3} µm (stated: {stated}).",
                        fg.left,
                        fg.right,
                        fg.nm as f64 * 1e-3
                    ),
                    nets: Vec::new(),
                    devices: Vec::new(),
                    entities: Vec::new(),
                    overlays: fg_overlays,
                });
            }
            let non_trivial_gaps: Vec<_> = ch.gaps.iter().filter(|g| g.nm > 0).collect();
            if !non_trivial_gaps.is_empty() {
                let summary: Vec<String> = non_trivial_gaps
                    .iter()
                    .take(6)
                    .map(|g| format!("{}–{}: {:.2} µm", g.upper, g.lower, g.nm as f64 * 1e-3))
                    .collect();
                let mut gap_ents = Vec::new();
                let mut gap_overlays = Vec::new();
                for g in &non_trivial_gaps {
                    let upper_ei = entity_by_name.get(g.upper.as_str()).copied();
                    let lower_ei = entity_by_name.get(g.lower.as_str()).copied();
                    for ei in [upper_ei, lower_ei].into_iter().flatten() {
                        if !gap_ents.contains(&ei) {
                            gap_ents.push(ei);
                        }
                    }
                    if let (Some(u), Some(l)) = (upper_ei, lower_ei) {
                        let ub_l = entities[u].l_box;
                        let lb_l = entities[l].l_box;
                        let ub_p = entities[u].p_box;
                        let lb_p = entities[l].p_box;
                        let lx0 = ub_l[0].min(lb_l[0]);
                        let lx1 = ub_l[2].max(lb_l[2]);
                        let ly0 = lb_l[3].min(ub_l[1]);
                        let ly1 = lb_l[3].max(ub_l[1]);
                        let px0 = ub_p[0].min(lb_p[0]);
                        let px1 = ub_p[2].max(lb_p[2]);
                        let py0 = lb_p[3].min(ub_p[1]);
                        let py1 = lb_p[3].max(ub_p[1]);
                        gap_overlays.push(OverlayKind::Band {
                            l: [lx0, ly0, lx1, ly1],
                            p: [px0, py0, px1, py1],
                            label: format!("↕ {:.2} µm", g.nm as f64 * 1e-3),
                            tone: "clear".to_owned(),
                        });
                    }
                }
                statements.push(StatementItem {
                    id: "row-gaps".to_owned(),
                    kind: "gap".to_owned(),
                    badge: "GAP".to_owned(),
                    title: format!("Decided row gaps ({})", non_trivial_gaps.len()),
                    source: String::new(),
                    why: String::new(),
                    detail: format!(
                        "Lowering decided {} row gaps: {}{}.",
                        non_trivial_gaps.len(),
                        summary.join("; "),
                        if non_trivial_gaps.len() > 6 {
                            "; …"
                        } else {
                            ""
                        }
                    ),
                    nets: Vec::new(),
                    devices: Vec::new(),
                    entities: gap_ents,
                    overlays: gap_overlays,
                });
            }
        }
    }

    let anchored_columns = logical
        .columns
        .values()
        .filter(|c| c.freedom == Freedom::Anchored)
        .count();
    let slot_columns = logical
        .columns
        .values()
        .filter(|c| c.freedom == Freedom::Slot)
        .count();
    let free_columns = logical
        .columns
        .values()
        .filter(|c| c.freedom == Freedom::Free)
        .count();
    let via_count = graph
        .nodes
        .iter()
        .filter(|n| matches!(n.kind, Some(node::Kind::Via(_))))
        .count();
    let stats = SummaryStats {
        row_count: logical.rows.len(),
        track_count: logical.tracks.len(),
        anchored_columns,
        slot_columns,
        free_columns,
        via_count,
        segment_count: graph.segments.len(),
        unordered_pairs: logical.unordered_column_pairs,
        unpaired_pins: inputs.expanded.unpaired.len(),
        rooms_decided,
        cuts_kept: cuts_kept_count,
        open_orders_taken,
        sides_taken: sides_taken_count,
        end_rooms_count,
        no_cut_notes,
    };

    // -------------------------------------------------------------------------
    // 7. Orthogonal Rectangle Unions & Clean Tight Extents
    // -------------------------------------------------------------------------
    let l_polys = union_morph_rects(&morph_rects, false, 10.0, true);
    let p_polys = union_morph_rects(morph_rects.iter().chain(&prop_only_rects), true, 1.0, true);
    let l_merged = union_morph_rects(&morph_rects, false, 10.0, false);
    let p_merged = union_morph_rects(morph_rects.iter().chain(&prop_only_rects), true, 1.0, false);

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
        let (raw_mask_shapes, _) = collect_mask_highlights(
            geom,
            top_module,
            &cell_by_name,
            &module_by_name,
            &net_index,
            &device_index,
            inputs.pdk_layers,
            extra_passive_shapes,
            &extra_passive_devices,
        );
        union_mask_raw_shapes(&raw_mask_shapes, &palette, inputs.pdk_layers)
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

    Ok(Scene {
        title: inputs.title.to_owned(),
        pdk: inputs.pdk_name.to_owned(),
        has_logical: true,
        has_proportional,
        has_finished_mask: top_geom.is_some(),
        unit_um_per_nm: 1e-3,
        l_extent,
        p_extent,
        cell_l,
        cell_p,
        palette,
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
        statements,
        entities,
        labels,
        stats,
    })
}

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
#[derive(Debug, Clone, Copy)]
struct CellTransform {
    x: i64,
    y: i64,
    rotation: i32,
    mirror: bool,
}

impl CellTransform {
    const IDENTITY: Self = Self {
        x: 0,
        y: 0,
        rotation: 0,
        mirror: false,
    };

    fn linear(self, x: i64, y: i64) -> (i64, i64) {
        let y = if self.mirror { -y } else { y };
        match self.rotation.rem_euclid(360) {
            90 => (-y, x),
            180 => (-x, -y),
            270 => (y, -x),
            _ => (x, y),
        }
    }

    fn point(self, x: i64, y: i64) -> (i64, i64) {
        let (rx, ry) = self.linear(x, y);
        (rx + self.x, ry + self.y)
    }

    fn rect(self, r: &cell_rust_proto::ledare::Rect) -> [f64; 4] {
        let (ax, ay) = self.point(r.x0, r.y0);
        let (bx, by) = self.point(r.x1, r.y1);
        [
            ax.min(bx) as f64,
            ay.min(by) as f64,
            ax.max(bx) as f64,
            ay.max(by) as f64,
        ]
    }

    fn then(self, outer: Self) -> Self {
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

fn is_well_layer(layer: &str) -> bool {
    matches!(layer, "nwell" | "pwell" | "dnwell")
}

fn rects_overlap_f64(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1]
}

fn rects_touch_f64(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] <= b[2] + 1.0 && a[2] >= b[0] - 1.0 && a[1] <= b[3] + 1.0 && a[3] >= b[1] - 1.0
}

fn expand_box(target: &mut Option<[f64; 4]>, r: [f64; 4]) {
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

fn cell_transformed_bbox(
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

struct MaskRawShape {
    layer: String,
    rect: [f64; 4],
    net: Option<usize>,
    device: Option<usize>,
}

#[allow(clippy::too_many_arguments)]
fn collect_child_net_shapes(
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

    Ok(Scene {
        title: inputs.title.to_owned(),
        pdk: inputs.pdk_name.to_owned(),
        has_logical: false,
        has_proportional: false,
        has_finished_mask: top_geom.is_some(),
        unit_um_per_nm: 1e-3,
        l_extent: inputs.gds_extent_nm,
        p_extent: inputs.gds_extent_nm,
        cell_l: inputs.gds_extent_nm,
        cell_p: inputs.gds_extent_nm,
        palette,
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
        statements: Vec::new(),
        entities: Vec::new(),
        labels: Vec::new(),
        stats: SummaryStats::default(),
    })
}

fn is_cut_layer(layer: &str) -> bool {
    layer.starts_with("via") || matches!(layer, "contact" | "licon" | "mcon" | "capm_via")
}

fn rects_enclose_f64(outer: [f64; 4], inner: [f64; 4]) -> bool {
    outer[0] <= inner[0] + 1.0
        && outer[1] <= inner[1] + 1.0
        && outer[2] >= inner[2] - 1.0
        && outer[3] >= inner[3] - 1.0
}

fn passive_contact_rects(
    rname: &str,
    p_row: Option<&placed_rust_proto::ledare::rows::Row>,
    device_index: &BTreeMap<String, usize>,
) -> BTreeMap<usize, Vec<[f64; 4]>> {
    let prefix = format!("{rname}.");
    let mut by_dev: BTreeMap<usize, Vec<[f64; 4]>> = BTreeMap::new();
    if let Some(pr) = p_row {
        for c in &pr.contacts {
            if let Some(rest) = c.name.strip_prefix(&prefix)
                && let Some((dname, _term)) = rest.split_once('.')
                && let Some(&di) = device_index.get(dname)
                && let Some(r) = c.shape.as_option().and_then(|s| s.rect.as_option())
            {
                by_dev.entry(di).or_default().push([
                    r.x0 as f64,
                    r.y0 as f64,
                    r.x1 as f64,
                    r.y1 as f64,
                ]);
            }
        }
    }
    by_dev
}

fn rect_approx_eq(a: [f64; 4], b: [f64; 4]) -> bool {
    (a[0] - b[0]).abs() <= 1.0
        && (a[1] - b[1]).abs() <= 1.0
        && (a[2] - b[2]).abs() <= 1.0
        && (a[3] - b[3]).abs() <= 1.0
}

/// Parses a Ledare routing metal name (`"m1"`, `"m2"`, ...) to its level.
fn metal_level(layer: &str) -> Option<u32> {
    let rest = layer.strip_prefix('m')?;
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    rest.parse().ok()
}

enum BottomMetals<'a> {
    /// Enclosing bottom-plate shapes on a uniquely identified bottom-plate
    /// layer (empty when no enclosing metal exists on that layer).
    Resolved(Vec<([f64; 4], &'a str, &'a str)>),
    /// Multiple routing metal layers enclose the top plate without a PDK
    /// descriptor and `capm_via` cuts do not uniquely prove one layer.
    Ambiguous,
}

/// Finds enclosing candidate bottom-plate metal shapes for MIM capacitor top
/// plate `cr` (`clayer`, `top_net`), filtered strictly to the capacitor's real
/// bottom-plate layer so unrelated routing conductors on other layers never
/// collide with device matching.
fn candidate_cap_bottom_metals<'a>(
    cr: [f64; 4],
    clayer: &str,
    top_net: &str,
    dev_cell: Option<&str>,
    all_metals: &[([f64; 4], &'a str, &'a str)],
    all_cap_vias: &[([f64; 4], &'a str)],
    pdk_layers: Option<&PdkLayers>,
) -> BottomMetals<'a> {
    // Tier 1a: exact cell-specific bottom-plate layer from the PDK descriptor.
    if let Some(pdk) = pdk_layers
        && let Some(cell) = dev_cell
        && let Some(bottom) = pdk.cap_bottom_by_cell.get(cell)
    {
        return BottomMetals::Resolved(
            all_metals
                .iter()
                .copied()
                .filter(|&(mr, mlayer, _)| mlayer == bottom.as_str() && rects_enclose_f64(mr, cr))
                .collect(),
        );
    }
    // Tier 1b: plate-layer bottom-plate set from the PDK descriptor.
    if let Some(pdk) = pdk_layers
        && let Some(bottoms) = pdk.cap_bottom_by_plate.get(clayer)
        && !bottoms.is_empty()
    {
        return BottomMetals::Resolved(
            all_metals
                .iter()
                .copied()
                .filter(|&(mr, mlayer, _)| bottoms.contains(mlayer) && rects_enclose_f64(mr, cr))
                .collect(),
        );
    }

    // Keep same-net (`top_net`) enclosing metals in the candidate set while
    // resolving the bottom-plate layer so a shorted capacitor (e.g. `m4` on
    // `top` over unrelated `m2` on `b1`) is never misattributed to another
    // device on `m2`.
    let enclosing: Vec<([f64; 4], &'a str, &'a str)> = all_metals
        .iter()
        .copied()
        .filter(|&(mr, _, _)| rects_enclose_f64(mr, cr))
        .collect();
    if enclosing.is_empty() {
        return BottomMetals::Resolved(enclosing);
    }

    let enclosing_layers: BTreeSet<&str> = enclosing.iter().map(|(_, ml, _)| *ml).collect();

    // Tier 2a (no PDK descriptor): when `capm_via`/`cap2m_via` cuts sit inside
    // `cr`, resolve the bottom-plate level `m{k-1}` when the cuts uniquely
    // prove a single top-plate landing metal `m{k}` (`net == top_net` enclosing
    // every cut inside `cr`, with `m{k-1}` present in `enclosing_layers`).
    if !top_net.is_empty() {
        let cap_vias: Vec<[f64; 4]> = all_cap_vias
            .iter()
            .filter_map(|&(vr, vnet)| {
                if rects_enclose_f64(cr, vr) && (vnet.is_empty() || vnet == top_net) {
                    Some(vr)
                } else {
                    None
                }
            })
            .collect();
        if !cap_vias.is_empty() {
            let mut candidate_bottom_levels: BTreeSet<u32> = BTreeSet::new();
            for &blayer in &enclosing_layers {
                let Some(bot_lvl) = metal_level(blayer) else {
                    continue;
                };
                let top_lvl = bot_lvl + 1;
                let all_vias_covered = cap_vias.iter().all(|&vr| {
                    all_metals.iter().any(|&(mr, mlayer, mnet)| {
                        mnet == top_net
                            && metal_level(mlayer) == Some(top_lvl)
                            && rects_enclose_f64(mr, vr)
                    })
                });
                if all_vias_covered {
                    candidate_bottom_levels.insert(bot_lvl);
                }
            }
            if candidate_bottom_levels.len() == 1
                && let Some(&lvl) = candidate_bottom_levels.iter().next()
            {
                return BottomMetals::Resolved(
                    enclosing
                        .into_iter()
                        .filter(|(_, mlayer, _)| metal_level(mlayer) == Some(lvl))
                        .collect(),
                );
            }
            if candidate_bottom_levels.len() > 1 {
                return BottomMetals::Ambiguous;
            }
        }
    }

    // Tier 2b (no PDK descriptor, no unique cut proof): only accept when a
    // single routing metal layer encloses `cr`; otherwise mark Ambiguous so
    // callers leave the plate unassigned rather than guessing.
    if enclosing_layers.len() == 1 {
        return BottomMetals::Resolved(enclosing);
    }

    BottomMetals::Ambiguous
}

/// Collects exact physical Mask highlight shapes for nets and devices from the
/// finished cell hierarchy (`top_geom` + recursively placed child cells), used
/// identically by both the full viewer's Mask mode and Mask-only `gds_view`.
///
/// For passive devices (capacitors, resistors, diodes):
/// - Uses device-attributed shapes from `extra_passive_shapes` when supplied
///   (e.g. from lowered row placement in the full viewer) and `Geometry.turned`
///   plates.
/// - Otherwise attributes a passive shape only when its unordered terminal-net
///   pair (capacitor `(top_net, enclosing_bottom_net)`, resistor touching `poly`
///   head pair, or non-MOSFET diode `diff` net) uniquely identifies one device;
///   ambiguous shared-net passives are omitted rather than misattributed.
#[allow(clippy::too_many_arguments)]
fn collect_mask_highlights(
    geom: &Geometry,
    top_module: Option<&Module>,
    cell_by_name: &BTreeMap<&str, &Geometry>,
    module_by_name: &BTreeMap<&str, &Module>,
    net_index: &BTreeMap<String, usize>,
    device_index: &BTreeMap<String, usize>,
    pdk_layers: Option<&PdkLayers>,
    extra_passive_shapes: &[MaskRawShape],
    extra_passive_devices: &BTreeSet<usize>,
) -> (Vec<MaskRawShape>, BTreeMap<usize, [f64; 4]>) {
    let mut raw_shapes: Vec<MaskRawShape> = Vec::new();
    let mut dev_p_bounds: BTreeMap<usize, [f64; 4]> = BTreeMap::new();

    // 1. Top-cell net-carrying conductor/cut shapes.
    for s in &geom.shapes {
        if s.net.is_empty() || is_well_layer(&s.layer) {
            continue;
        }
        if let Some(&ni) = net_index.get(&s.net)
            && let Some(r) = s.rect.as_option()
        {
            raw_shapes.push(MaskRawShape {
                layer: s.layer.clone(),
                rect: [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64],
                net: Some(ni),
                device: None,
            });
        }
    }

    // 2. Child cell placements: footprints for CELL devices + recursively
    //    transformed net shapes mapped via `Instance.connections`.
    let top_inst_by_name: BTreeMap<&str, &circuit_rust_proto::ledare::Instance> = top_module
        .and_then(|m| match &m.body {
            Some(module::Body::Netlist(nl)) => {
                Some(nl.instances.iter().map(|i| (i.name.as_str(), i)).collect())
            }
            _ => None,
        })
        .unwrap_or_default();
    for pl in &geom.placements {
        let pl_xf = CellTransform {
            x: pl.x,
            y: pl.y,
            rotation: pl.rotation,
            mirror: pl.mirror,
        };
        if let Some(child_geom) = cell_by_name.get(pl.cell.as_str()) {
            if let Some(&di) = device_index.get(&pl.name)
                && let Some(bbox) = cell_transformed_bbox(child_geom, pl_xf, cell_by_name, 0)
            {
                union_box(&mut dev_p_bounds, di, bbox);
                raw_shapes.push(MaskRawShape {
                    layer: "cell".to_owned(),
                    rect: bbox,
                    net: None,
                    device: Some(di),
                });
            }
            if let Some(inst) = top_inst_by_name.get(pl.name.as_str()) {
                let mut child_net_map = BTreeMap::new();
                for conn in &inst.connections {
                    if let Some(&ni) = net_index.get(&conn.net) {
                        child_net_map.insert(conn.port.clone(), ni);
                    }
                }
                let child_mod = module_by_name.get(inst.module.as_str()).copied();
                collect_child_net_shapes(
                    child_geom,
                    child_mod,
                    pl_xf,
                    &child_net_map,
                    cell_by_name,
                    module_by_name,
                    &mut raw_shapes,
                    0,
                );
            }
        }
    }

    // 3. MOSFETs from `transistor_rows` (including flattened `subcells`).
    let mut all_channels: Vec<[f64; 4]> = Vec::new();
    let mut all_sd_diffs: Vec<[f64; 4]> = Vec::new();
    let mut all_polys: Vec<([f64; 4], &str)> = Vec::new();
    let mut all_caps: Vec<([f64; 4], &str, &str)> = Vec::new();
    let mut all_cap_vias: Vec<([f64; 4], &str)> = Vec::new();
    let mut all_resistors: Vec<[f64; 4]> = Vec::new();
    let mut all_metals: Vec<([f64; 4], &str, &str)> = Vec::new();
    for s in &geom.shapes {
        let Some(r) = s.rect.as_option() else {
            continue;
        };
        let rect = [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64];
        match s.layer.as_str() {
            "diff" => {
                if s.net.is_empty() {
                    all_channels.push(rect);
                } else {
                    all_sd_diffs.push(rect);
                }
            }
            "poly" => all_polys.push((rect, s.net.as_str())),
            "capm" | "cap2m" => all_caps.push((rect, s.layer.as_str(), s.net.as_str())),
            "capm_via" | "cap2m_via" => all_cap_vias.push((rect, s.net.as_str())),
            "resistor" => all_resistors.push(rect),
            other
                if !s.net.is_empty()
                    && (metal_level(other).is_some()
                        || pdk_layers.is_some_and(|pdk| {
                            pdk.cap_bottom_by_plate
                                .values()
                                .any(|set| set.contains(other))
                        })) =>
            {
                all_metals.push((rect, other, s.net.as_str()));
            }
            _ => {}
        }
    }

    let mut row_entries: Vec<(&cell_rust_proto::ledare::TransistorRow, CellTransform)> = geom
        .transistor_rows
        .iter()
        .map(|tr| (tr, CellTransform::IDENTITY))
        .collect();
    for sub in &geom.subcells {
        let sub_xf = CellTransform {
            x: sub.x,
            y: sub.y,
            rotation: sub.rotation,
            mirror: sub.mirror,
        };
        for tr in &sub.transistor_rows {
            row_entries.push((tr, sub_xf));
        }
    }

    let mut row_actives: Vec<[f64; 4]> = Vec::new();
    for (tr, xf) in row_entries {
        let Some(active_raw) = tr.active.as_option() else {
            continue;
        };
        let active = xf.rect(active_raw);
        row_actives.push(active);
        let mut fingers: Vec<Option<usize>> = Vec::new();
        for _ in 0..tr.dummies.max(0) {
            fingers.push(None);
        }
        for grp in &tr.groups {
            let di = device_index.get(&grp.device).copied();
            for _ in 0..grp.fingers.max(1) {
                fingers.push(di);
            }
        }
        if tr.symmetric {
            for grp in tr.images.iter().rev() {
                let di = device_index.get(&grp.device).copied();
                for _ in 0..grp.fingers.max(1) {
                    fingers.push(di);
                }
            }
        }
        for _ in 0..tr.dummies.max(0) {
            fingers.push(None);
        }
        if fingers.is_empty() {
            continue;
        }

        // Order channels along the row's transformed x-axis direction.
        let (ax_dx, ax_dy) = xf.linear(1, 0);
        let mut row_channels: Vec<[f64; 4]> = all_channels
            .iter()
            .copied()
            .filter(|&ch| rects_overlap_f64(ch, active))
            .collect();
        row_channels.sort_by(|a, b| {
            let pa = ((a[0] + a[2]) * 0.5) * ax_dx as f64 + ((a[1] + a[3]) * 0.5) * ax_dy as f64;
            let pb = ((b[0] + b[2]) * 0.5) * ax_dx as f64 + ((b[1] + b[3]) * 0.5) * ax_dy as f64;
            pa.total_cmp(&pb)
        });

        if row_channels.len() == fingers.len() {
            let horiz_row = ax_dx != 0;
            for (idx, &di_opt) in fingers.iter().enumerate() {
                let Some(di) = di_opt else {
                    continue;
                };
                let ch = row_channels[idx];
                let mut diff_box = ch;
                if horiz_row {
                    if let Some(sd) = all_sd_diffs
                        .iter()
                        .find(|sd| (sd[2] - ch[0]).abs() <= 1.0 && rects_overlap_f64(**sd, active))
                    {
                        let shared = idx > 0
                            && ((row_channels[idx - 1][2] - sd[0]).abs() <= 1.0
                                || (row_channels[idx - 1][0] - sd[2]).abs() <= 1.0);
                        diff_box[0] = if shared { (sd[0] + sd[2]) * 0.5 } else { sd[0] };
                    }
                    if let Some(sd) = all_sd_diffs
                        .iter()
                        .find(|sd| (sd[0] - ch[2]).abs() <= 1.0 && rects_overlap_f64(**sd, active))
                    {
                        let shared = idx + 1 < row_channels.len()
                            && ((row_channels[idx + 1][0] - sd[2]).abs() <= 1.0
                                || (row_channels[idx + 1][2] - sd[0]).abs() <= 1.0);
                        diff_box[2] = if shared { (sd[0] + sd[2]) * 0.5 } else { sd[2] };
                    }
                }
                raw_shapes.push(MaskRawShape {
                    layer: "diff".to_owned(),
                    rect: diff_box,
                    net: None,
                    device: Some(di),
                });
                union_box(&mut dev_p_bounds, di, diff_box);

                if let Some((pr, _)) = all_polys.iter().find(|(pr, _)| {
                    rects_overlap_f64(*pr, ch) && pr[0] <= ch[0] + 1.0 && pr[2] >= ch[2] - 1.0
                }) {
                    raw_shapes.push(MaskRawShape {
                        layer: "poly".to_owned(),
                        rect: *pr,
                        net: None,
                        device: Some(di),
                    });
                    union_box(&mut dev_p_bounds, di, *pr);
                }
            }
        } else {
            let n = fingers.len() as f64;
            let step_x = (active[2] - active[0]) / n;
            for (idx, &di_opt) in fingers.iter().enumerate() {
                let Some(di) = di_opt else {
                    continue;
                };
                let slice = [
                    active[0] + idx as f64 * step_x,
                    active[1],
                    active[0] + (idx + 1) as f64 * step_x,
                    active[3],
                ];
                raw_shapes.push(MaskRawShape {
                    layer: "diff".to_owned(),
                    rect: slice,
                    net: None,
                    device: Some(di),
                });
                union_box(&mut dev_p_bounds, di, slice);
            }
        }
    }

    // 4. Passives: first take device-attributed shapes from row placement when
    //    available (`extra_passive_shapes`), then `Geometry.turned` plates
    //    (along with their enclosing bottom plates), then uniquely
    //    disambiguated unclaimed shapes from `Geometry`.
    let passive_matched: BTreeSet<usize> = extra_passive_devices.clone();
    let mut claimed_resistors: Vec<[f64; 4]> = Vec::new();
    let mut claimed_polys: Vec<[f64; 4]> = Vec::new();
    let mut claimed_cap_plates: Vec<[f64; 4]> = Vec::new();
    let mut claimed_diode_diffs: Vec<[f64; 4]> = Vec::new();
    for s in extra_passive_shapes {
        raw_shapes.push(MaskRawShape {
            layer: s.layer.clone(),
            rect: s.rect,
            net: s.net,
            device: s.device,
        });
        if let Some(di) = s.device {
            union_box(&mut dev_p_bounds, di, s.rect);
        }
        match s.layer.as_str() {
            "resistor" => claimed_resistors.push(s.rect),
            "poly" => claimed_polys.push(s.rect),
            "capm" | "cap2m" => claimed_cap_plates.push(s.rect),
            "diff" => claimed_diode_diffs.push(s.rect),
            _ => {}
        }
    }

    let cap_devices_by_idx: BTreeMap<usize, &circuit_rust_proto::ledare::PdkCapacitor> = top_module
        .and_then(|mod_| match &mod_.body {
            Some(module::Body::Netlist(nl)) => Some(
                nl.devices
                    .iter()
                    .filter_map(|d| match &d.kind {
                        Some(device::Kind::PdkCapacitor(c)) => {
                            device_index.get(&d.name).map(|&di| (di, c.as_ref()))
                        }
                        _ => None,
                    })
                    .collect(),
            ),
            _ => None,
        })
        .unwrap_or_default();

    for td in &geom.turned {
        if let Some(&di) = device_index.get(&td.device) {
            if passive_matched.contains(&di) {
                continue;
            }
            let cap_dev = cap_devices_by_idx.get(&di).copied();
            for pl in &td.plates {
                let rect = [pl.x0 as f64, pl.y0 as f64, pl.x1 as f64, pl.y1 as f64];
                if claimed_cap_plates.iter().any(|&p| rect_approx_eq(p, rect)) {
                    continue;
                }
                let matched_cap = all_caps.iter().find(|(cr, _, _)| rect_approx_eq(*cr, rect));
                let clayer = matched_cap.map_or("capm", |(_, cl, _)| *cl);
                let top_net = matched_cap.map_or("", |(_, _, n)| *n);
                raw_shapes.push(MaskRawShape {
                    layer: clayer.to_owned(),
                    rect,
                    net: None,
                    device: Some(di),
                });
                union_box(&mut dev_p_bounds, di, rect);
                claimed_cap_plates.push(rect);

                // Also attach the enclosing bottom-plate metal for this turned
                // unit so turned and unturned plates highlight symmetrically.
                let dev_cell = cap_dev.map(|c| c.cell.as_str());
                let enclosing_metals = match candidate_cap_bottom_metals(
                    rect,
                    clayer,
                    top_net,
                    dev_cell,
                    &all_metals,
                    &all_cap_vias,
                    pdk_layers,
                ) {
                    BottomMetals::Resolved(v) => v,
                    BottomMetals::Ambiguous => Vec::new(),
                };
                let bottom_shape = enclosing_metals
                    .iter()
                    .filter(|(_, _, bn)| {
                        if let Some(c) = cap_dev {
                            if !top_net.is_empty() {
                                (c.a == top_net && *bn == c.b) || (c.b == top_net && *bn == c.a)
                            } else {
                                *bn == c.a || *bn == c.b
                            }
                        } else {
                            true
                        }
                    })
                    .min_by(|(a, _, _), (b, _, _)| {
                        ((a[2] - a[0]) * (a[3] - a[1])).total_cmp(&((b[2] - b[0]) * (b[3] - b[1])))
                    });
                if let Some(&(mr, mlayer, _)) = bottom_shape {
                    raw_shapes.push(MaskRawShape {
                        layer: mlayer.to_owned(),
                        rect: mr,
                        net: None,
                        device: Some(di),
                    });
                    union_box(&mut dev_p_bounds, di, mr);
                }
            }
        }
    }

    if let Some(mod_) = top_module
        && let Some(module::Body::Netlist(nl)) = &mod_.body
    {
        // 4a. Resistors: skip bodies already owned by row placement, then
        //     require BOTH touching poly head nets to uniquely identify a
        //     single unmatched schematic `PdkResistor` (unless there is only
        //     one resistor in the module). Ambiguous parallel resistors with
        //     identical terminal nets are omitted.
        let res_devices: Vec<(usize, &circuit_rust_proto::ledare::PdkResistor)> = nl
            .devices
            .iter()
            .filter_map(|d| match &d.kind {
                Some(device::Kind::PdkResistor(r)) => {
                    device_index.get(&d.name).map(|&di| (di, r.as_ref()))
                }
                _ => None,
            })
            .collect();
        for &rr in &all_resistors {
            if claimed_resistors.iter().any(|&c| rect_approx_eq(c, rr)) {
                continue;
            }
            let touching_polys: Vec<([f64; 4], &str)> = all_polys
                .iter()
                .copied()
                .filter(|(pr, pnet)| !pnet.is_empty() && rects_touch_f64(*pr, rr))
                .collect();
            let end_nets: BTreeSet<&str> = touching_polys.iter().map(|(_, n)| *n).collect();
            let matches: Vec<usize> = res_devices
                .iter()
                .filter(|(di, res)| {
                    if passive_matched.contains(di) {
                        return false;
                    }
                    if res_devices.len() == 1 {
                        end_nets.is_empty()
                            || end_nets
                                .iter()
                                .all(|&n| n == res.a.as_str() || n == res.b.as_str())
                    } else if end_nets.len() == 2 {
                        end_nets.contains(res.a.as_str()) && end_nets.contains(res.b.as_str())
                    } else if end_nets.len() == 1 {
                        let sole = *end_nets.iter().next().unwrap_or(&"");
                        res.a == sole && res.b == sole
                    } else {
                        false
                    }
                })
                .map(|(di, _)| *di)
                .collect();
            if matches.len() == 1 {
                let di = matches[0];
                raw_shapes.push(MaskRawShape {
                    layer: "resistor".to_owned(),
                    rect: rr,
                    net: None,
                    device: Some(di),
                });
                union_box(&mut dev_p_bounds, di, rr);
                for &(pr, _) in &touching_polys {
                    if claimed_polys.iter().any(|&c| rect_approx_eq(c, pr)) {
                        continue;
                    }
                    let unique_to_body = all_resistors
                        .iter()
                        .filter(|&&other| rects_touch_f64(pr, other))
                        .count()
                        == 1;
                    if unique_to_body {
                        raw_shapes.push(MaskRawShape {
                            layer: "poly".to_owned(),
                            rect: pr,
                            net: None,
                            device: Some(di),
                        });
                        union_box(&mut dev_p_bounds, di, pr);
                    }
                }
            }
        }

        // 4b. Capacitors: match each unclaimed `capm`/`cap2m` top plate by its
        //     unordered `(top_net, enclosing_bottom_net)` pair on the valid
        //     bottom-plate layer and attribute only when exactly one unmatched
        //     schematic `PdkCapacitor` matches.
        let cap_devices: Vec<(usize, &circuit_rust_proto::ledare::PdkCapacitor)> =
            cap_devices_by_idx.iter().map(|(&di, &c)| (di, c)).collect();
        for &(cr, clayer, top_net) in &all_caps {
            if claimed_cap_plates.iter().any(|&p| rect_approx_eq(p, cr)) {
                continue;
            }
            let enclosing_metals = match candidate_cap_bottom_metals(
                cr,
                clayer,
                top_net,
                None,
                &all_metals,
                &all_cap_vias,
                pdk_layers,
            ) {
                BottomMetals::Resolved(v) => v,
                BottomMetals::Ambiguous => continue,
            };
            let matches: Vec<(usize, Option<(&str, &str)>)> = cap_devices
                .iter()
                .filter_map(|&(di, c)| {
                    if passive_matched.contains(&di) {
                        return None;
                    }
                    let cell_bottom = pdk_layers
                        .and_then(|pdk| pdk.cap_bottom_by_cell.get(&c.cell))
                        .map(String::as_str);
                    let dev_enclosing: Vec<([f64; 4], &str, &str)> = enclosing_metals
                        .iter()
                        .copied()
                        .filter(|(_, mlayer, _)| cell_bottom.is_none_or(|b| *mlayer == b))
                        .collect();
                    if !dev_enclosing.is_empty() {
                        let matched = dev_enclosing.iter().find(|(_, _, bn)| {
                            (c.a == top_net && *bn == c.b) || (c.b == top_net && *bn == c.a)
                        });
                        matched.map(|(_, ml, bn)| (di, Some((*ml, *bn))))
                    } else if (cap_devices.len() == 1 && (c.a == top_net || c.b == top_net))
                        || (c.a == top_net && c.b == top_net)
                    {
                        Some((di, None))
                    } else {
                        None
                    }
                })
                .collect();
            if matches.len() == 1 {
                let (di, matched_bot) = matches[0];
                raw_shapes.push(MaskRawShape {
                    layer: clayer.to_owned(),
                    rect: cr,
                    net: None,
                    device: Some(di),
                });
                union_box(&mut dev_p_bounds, di, cr);
                if let Some((ml, bn)) = matched_bot
                    && let Some(&(mr, mlayer, _)) = enclosing_metals
                        .iter()
                        .filter(|(_, mlayer, n)| *mlayer == ml && *n == bn)
                        .min_by(|(a, _, _), (b, _, _)| {
                            ((a[2] - a[0]) * (a[3] - a[1]))
                                .total_cmp(&((b[2] - b[0]) * (b[3] - b[1])))
                        })
                {
                    raw_shapes.push(MaskRawShape {
                        layer: mlayer.to_owned(),
                        rect: mr,
                        net: None,
                        device: Some(di),
                    });
                    union_box(&mut dev_p_bounds, di, mr);
                }
            }
        }

        // 4c. Diodes: only attribute unclaimed non-MOSFET `diff` shapes whose
        //     net uniquely identifies a single unmatched schematic `PdkDiode`.
        let diode_devices: Vec<(usize, &circuit_rust_proto::ledare::PdkDiode)> = nl
            .devices
            .iter()
            .filter_map(|d| match &d.kind {
                Some(device::Kind::PdkDiode(dd)) => {
                    device_index.get(&d.name).map(|&di| (di, dd.as_ref()))
                }
                _ => None,
            })
            .collect();
        if !diode_devices.is_empty() {
            for s in &geom.shapes {
                if s.layer != "diff" || s.net.is_empty() {
                    continue;
                }
                let Some(r) = s.rect.as_option() else {
                    continue;
                };
                let rect = [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64];
                if claimed_diode_diffs.iter().any(|&c| rect_approx_eq(c, rect)) {
                    continue;
                }
                if row_actives.iter().any(|&a| rects_overlap_f64(rect, a)) {
                    continue;
                }
                let matches: Vec<usize> = diode_devices
                    .iter()
                    .filter(|(di, dd)| {
                        !passive_matched.contains(di) && (s.net == dd.a || s.net == dd.c)
                    })
                    .map(|(di, _)| *di)
                    .collect();
                if matches.len() == 1 {
                    let di = matches[0];
                    raw_shapes.push(MaskRawShape {
                        layer: "diff".to_owned(),
                        rect,
                        net: None,
                        device: Some(di),
                    });
                    union_box(&mut dev_p_bounds, di, rect);
                }
            }
        }
    }

    (raw_shapes, dev_p_bounds)
}

fn union_mask_raw_shapes(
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

#[allow(clippy::too_many_arguments)]
fn attach_constraint_overlays(
    logical: &LogicalLayout,
    prop_points: &BTreeMap<String, (f64, f64)>,
    prop_row_by_name: &BTreeMap<&str, &placed_rust_proto::ledare::rows::Row>,
    prop_obj_rect: &BTreeMap<String, [f64; 4]>,
    track_prop_y: &BTreeMap<String, f64>,
    col_prop_x: &BTreeMap<String, f64>,
    cell_l: [f64; 4],
    cell_p: [f64; 4],
    entity_by_name: &BTreeMap<String, usize>,
    entities: &mut [EntityItem],
) {
    let resolve_prop_x = |pref: &str, fallback: f64| -> f64 {
        if pref == "cell:x0" {
            return cell_p[0];
        }
        if pref == "cell:x1" {
            return cell_p[2];
        }
        if let Some(rest) = pref.strip_prefix("obj:") {
            if let Some(stem) = rest.strip_suffix(":L")
                && let Some(r) = prop_obj_rect.get(stem)
            {
                return r[0];
            }
            if let Some(stem) = rest.strip_suffix(":R")
                && let Some(r) = prop_obj_rect.get(stem)
            {
                return r[2];
            }
        }
        if let Some(node) = pref.strip_prefix("node:")
            && let Some(&(px, _)) = prop_points.get(node)
        {
            return px;
        }
        fallback
    };

    let resolve_prop_y = |pref: &str, fallback: f64| -> f64 {
        if pref == "cell:y0" {
            return cell_p[1];
        }
        if pref == "cell:y1" {
            return cell_p[3];
        }
        if let Some(rest) = pref.strip_prefix("row:") {
            if let Some(rname) = rest.strip_suffix(":y0")
                && let Some(r) = prop_row_by_name.get(rname)
                && let Some(e) = r.envelope.as_option()
            {
                return e.y0 as f64;
            }
            if let Some(rname) = rest.strip_suffix(":y1")
                && let Some(r) = prop_row_by_name.get(rname)
                && let Some(e) = r.envelope.as_option()
            {
                return e.y1 as f64;
            }
        }
        if let Some(tname) = pref.strip_prefix("track:")
            && let Some(&py) = track_prop_y.get(tname)
        {
            return py;
        }
        if let Some(node) = pref.strip_prefix("node:")
            && let Some(&(_, py)) = prop_points.get(node)
        {
            return py;
        }
        fallback
    };

    let push_x_bounds = |ei: usize,
                         self_lx: f64,
                         self_px: f64,
                         l_y0: f64,
                         l_y1: f64,
                         p_y0: f64,
                         p_y1: f64,
                         xb: &AxisBounds,
                         entities: &mut [EntityItem]| {
        let p_lo = resolve_prop_x(&xb.lo.prop_ref, self_px - 600.0);
        let p_hi = resolve_prop_x(&xb.hi.prop_ref, self_px + 600.0);
        let hard_l = match (&xb.hard_lo, &xb.hard_hi) {
            (Some(hlo), Some(hhi))
                if xb.lo.kind == BoundKind::Free || xb.hi.kind == BoundKind::Free =>
            {
                Some([
                    hlo.l_coord.min(hhi.l_coord),
                    l_y0,
                    hlo.l_coord.max(hhi.l_coord),
                    l_y1,
                ])
            }
            _ => None,
        };
        let hard_p = match (&xb.hard_lo, &xb.hard_hi) {
            (Some(hlo), Some(hhi))
                if xb.lo.kind == BoundKind::Free || xb.hi.kind == BoundKind::Free =>
            {
                let ph0 = resolve_prop_x(&hlo.prop_ref, p_lo);
                let ph1 = resolve_prop_x(&hhi.prop_ref, p_hi);
                Some([ph0.min(ph1), p_y0, ph0.max(ph1), p_y1])
            }
            _ => None,
        };

        entities[ei].overlays.push(OverlayKind::RangeBand {
            l: [
                xb.lo.l_coord.min(xb.hi.l_coord),
                l_y0,
                xb.lo.l_coord.max(xb.hi.l_coord),
                l_y1,
            ],
            p: [p_lo.min(p_hi), p_y0, p_lo.max(p_hi), p_y1],
            hard_l,
            hard_p,
        });

        let l_ymid = (l_y0 + l_y1) * 0.5;
        let p_ymid = (p_y0 + p_y1) * 0.5;
        let arrow_sep_l = ((l_y1 - l_y0) * 0.14).clamp(4.0, 10.0);
        let arrow_sep_p = ((p_y1 - p_y0) * 0.14).clamp(120.0, 320.0);

        add_x_bound_side(
            ei,
            &xb.lo,
            self_lx,
            self_px,
            p_lo,
            l_y0,
            l_y1,
            p_y0,
            p_y1,
            l_ymid + arrow_sep_l,
            p_ymid + arrow_sep_p,
            -1,
            entity_by_name,
            entities,
        );
        add_x_bound_side(
            ei,
            &xb.hi,
            self_lx,
            self_px,
            p_hi,
            l_y0,
            l_y1,
            p_y0,
            p_y1,
            l_ymid - arrow_sep_l,
            p_ymid - arrow_sep_p,
            1,
            entity_by_name,
            entities,
        );
    };

    let push_y_bounds = |ei: usize,
                         self_ly: f64,
                         self_py: f64,
                         l_x0: f64,
                         l_x1: f64,
                         p_x0: f64,
                         p_x1: f64,
                         yb: &AxisBounds,
                         entities: &mut [EntityItem]| {
        let p_lo = resolve_prop_y(&yb.lo.prop_ref, self_py - 500.0);
        let p_hi = resolve_prop_y(&yb.hi.prop_ref, self_py + 500.0);
        entities[ei].overlays.push(OverlayKind::RangeBand {
            l: [
                l_x0,
                yb.lo.l_coord.min(yb.hi.l_coord),
                l_x1,
                yb.lo.l_coord.max(yb.hi.l_coord),
            ],
            p: [p_x0, p_lo.min(p_hi), p_x1, p_lo.max(p_hi)],
            hard_l: None,
            hard_p: None,
        });

        let l_xmid = (l_x0 + l_x1) * 0.5;
        let p_xmid = (p_x0 + p_x1) * 0.5;
        let sep_l = ((l_x1 - l_x0) * 0.14).clamp(6.0, 20.0);
        let sep_p = ((p_x1 - p_x0) * 0.14).clamp(180.0, 600.0);

        // In Y-up world coordinates: `hi` is ABOVE (screen top -> `side = -1`),
        // `lo` is BELOW (screen bottom -> `side = 1`).
        add_y_bound_side(
            ei,
            &yb.hi,
            self_ly,
            self_py,
            p_hi,
            l_x0,
            l_x1,
            p_x0,
            p_x1,
            l_xmid - sep_l,
            p_xmid - sep_p,
            -1,
            entity_by_name,
            entities,
        );
        add_y_bound_side(
            ei,
            &yb.lo,
            self_ly,
            self_py,
            p_lo,
            l_x0,
            l_x1,
            p_x0,
            p_x1,
            l_xmid + sep_l,
            p_xmid + sep_p,
            1,
            entity_by_name,
            entities,
        );
    };

    // 1. Columns.
    for (cname, lcol) in &logical.columns {
        let Some(&ei) = entity_by_name.get(cname) else {
            continue;
        };
        let p_cx = col_prop_x
            .get(cname)
            .copied()
            .unwrap_or((entities[ei].p_box[0] + entities[ei].p_box[2]) * 0.5);
        let p_y0 = (entities[ei].p_box[1] - 180.0).max(cell_p[1]);
        let p_y1 = (entities[ei].p_box[3] + 180.0).min(cell_p[3]);
        let l_y0 = (lcol.y0 - 4.0).max(cell_l[1]);
        let l_y1 = (lcol.y1 + 4.0).min(cell_l[3]);

        if let Some(xb) = &lcol.x_bounds {
            push_x_bounds(ei, lcol.x, p_cx, l_y0, l_y1, p_y0, p_y1, xb, entities);
        }
        if let Some((mname, tr)) = &lcol.sym_mate
            && let Some(&mei) = entity_by_name.get(mname)
            && let Some(mcol) = logical.columns.get(mname)
        {
            if !entities[ei].mates.contains(&mei) {
                entities[ei].mates.push(mei);
            }
            let mp_cx = col_prop_x
                .get(mname)
                .copied()
                .unwrap_or((entities[mei].p_box[0] + entities[mei].p_box[2]) * 0.5);
            let l_my = lcol.y1.min(mcol.y1);
            let p_my = entities[ei].p_box[3].min(entities[mei].p_box[3]);
            entities[ei].overlays.push(OverlayKind::Mate {
                l: [lcol.x, l_my, mcol.x, l_my],
                p: [p_cx, p_my, mp_cx, p_my],
                label: if tr == "half_turn" {
                    "↻ half_turn".to_owned()
                } else {
                    "⇄ mirror_x".to_owned()
                },
            });
        }
        for u in &lcol.unordered_cols {
            if let Some(&uei) = entity_by_name.get(u)
                && !entities[ei].unord.contains(&uei)
            {
                entities[ei].unord.push(uei);
            }
        }
    }

    // 2. Tracks.
    for (tname, lt) in &logical.tracks {
        let Some(&ei) = entity_by_name.get(tname) else {
            continue;
        };
        let p_cy = track_prop_y
            .get(tname)
            .copied()
            .unwrap_or((entities[ei].p_box[1] + entities[ei].p_box[3]) * 0.5);
        let l_x0 = (lt.x0 - 8.0).max(cell_l[0]);
        let l_x1 = (lt.x1 + 8.0).min(cell_l[2]);
        let p_x0 = (entities[ei].p_box[0] - 200.0).max(cell_p[0]);
        let p_x1 = (entities[ei].p_box[2] + 200.0).min(cell_p[2]);
        if let Some(yb) = &lt.y_bounds {
            push_y_bounds(ei, lt.y, p_cy, l_x0, l_x1, p_x0, p_x1, yb, entities);
        }
    }

    // 3. Rows (`unordered_cols`).
    for (rname, lrow) in &logical.rows {
        let Some(&ei) = entity_by_name.get(rname) else {
            continue;
        };
        for u in &lrow.unordered_cols {
            if let Some(&uei) = entity_by_name.get(u)
                && !entities[ei].unord.contains(&uei)
            {
                entities[ei].unord.push(uei);
            }
        }
    }

    // 4. Vias, Free Ends, and Edge Pins (`node_analysis`).
    for (nname, na) in &logical.node_analysis {
        let Some(&ei) = entity_by_name.get(nname) else {
            continue;
        };
        let Some(&(lx, ly)) = logical.nodes.get(nname) else {
            continue;
        };
        let (px, py) = prop_points.get(nname).copied().unwrap_or((lx, ly));
        if let Some(xb) = &na.x_bounds {
            push_x_bounds(
                ei,
                lx,
                px,
                (ly - 18.0).max(cell_l[1]),
                (ly + 18.0).min(cell_l[3]),
                (py - 480.0).max(cell_p[1]),
                (py + 480.0).min(cell_p[3]),
                xb,
                entities,
            );
        }
        if let Some(yb) = &na.y_bounds {
            push_y_bounds(
                ei,
                ly,
                py,
                (lx - 24.0).max(cell_l[0]),
                (lx + 24.0).min(cell_l[2]),
                (px - 650.0).max(cell_p[0]),
                (px + 650.0).min(cell_p[2]),
                yb,
                entities,
            );
        }
        if let Some((mname, tr)) = &na.sym_mate
            && let Some(&(mlx, mly)) = logical.nodes.get(mname)
        {
            let (mpx, mpy) = prop_points.get(mname).copied().unwrap_or((mlx, mly));
            if let Some(&mei) = entity_by_name.get(mname)
                && !entities[ei].mates.contains(&mei)
            {
                entities[ei].mates.push(mei);
            }
            entities[ei].overlays.push(OverlayKind::Mate {
                l: [lx, ly, mlx, mly],
                p: [px, py, mpx, mpy],
                label: if tr == "half_turn" {
                    "↻ half_turn".to_owned()
                } else {
                    "⇄ mirror_x".to_owned()
                },
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn add_x_bound_side(
    ei: usize,
    bs: &BoundSide,
    self_lx: f64,
    self_px: f64,
    p_coord: f64,
    l_y0: f64,
    l_y1: f64,
    p_y0: f64,
    p_y1: f64,
    arrow_ly: f64,
    arrow_py: f64,
    side: i8,
    entity_by_name: &BTreeMap<String, usize>,
    entities: &mut [EntityItem],
) {
    match bs.kind {
        BoundKind::Hard => {
            entities[ei].overlays.push(OverlayKind::HardWall {
                l: [bs.l_coord, l_y0, bs.l_coord, l_y1],
                p: [p_coord, p_y0, p_coord, p_y1],
                label: format!("anchor: {}", bs.label),
                horizontal: false,
                side,
            });
        }
        BoundKind::Free => {
            let dir = if side < 0 { "←" } else { "→" };
            entities[ei].overlays.push(OverlayKind::FreeArrow {
                l: [self_lx, arrow_ly, bs.l_coord, arrow_ly],
                p: [self_px, arrow_py, p_coord, arrow_py],
                label: format!("{dir} {} (free)", bs.label),
            });
            if let Some(peer) = &bs.peer_entity
                && let Some(&pei) = entity_by_name.get(peer)
                && !entities[ei].nbrs.contains(&pei)
            {
                entities[ei].nbrs.push(pei);
            }
        }
        BoundKind::None => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn add_y_bound_side(
    ei: usize,
    bs: &BoundSide,
    self_ly: f64,
    self_py: f64,
    p_coord: f64,
    l_x0: f64,
    l_x1: f64,
    p_x0: f64,
    p_x1: f64,
    arrow_lx: f64,
    arrow_px: f64,
    side: i8,
    entity_by_name: &BTreeMap<String, usize>,
    entities: &mut [EntityItem],
) {
    match bs.kind {
        BoundKind::Hard => {
            entities[ei].overlays.push(OverlayKind::HardWall {
                l: [l_x0, bs.l_coord, l_x1, bs.l_coord],
                p: [p_x0, p_coord, p_x1, p_coord],
                label: format!("anchor: {}", bs.label),
                horizontal: true,
                side,
            });
        }
        BoundKind::Free => {
            let dir = if side < 0 { "↑" } else { "↓" };
            entities[ei].overlays.push(OverlayKind::FreeArrow {
                l: [arrow_lx, self_ly, arrow_lx, bs.l_coord],
                p: [arrow_px, self_py, arrow_px, p_coord],
                label: format!("{dir} {} (free)", bs.label),
            });
            if let Some(peer) = &bs.peer_entity
                && let Some(&pei) = entity_by_name.get(peer)
                && !entities[ei].nbrs.contains(&pei)
            {
                entities[ei].nbrs.push(pei);
            }
        }
        BoundKind::None => {}
    }
}

fn row_badge(
    kind: RowKind,
    rdevs: &[String],
    device_index: &BTreeMap<String, usize>,
    devices: &[DeviceItem],
    p_env: [f64; 4],
    nwell_rects_p: &[[f64; 4]],
) -> (&'static str, &'static str) {
    match kind {
        RowKind::Transistors => {
            for d in rdevs {
                if let Some(&di) = device_index.get(d) {
                    if devices[di].kind == "PMOS" {
                        return ("P", "pmos");
                    }
                    if devices[di].kind == "NMOS" {
                        return ("N", "nmos");
                    }
                }
            }
            let in_nwell = nwell_rects_p.iter().any(|nw| {
                nw[0] < p_env[2] && nw[2] > p_env[0] && nw[1] < p_env[3] && nw[3] > p_env[1]
            });
            if in_nwell {
                ("P", "pmos")
            } else {
                ("N", "nmos")
            }
        }
        RowKind::Taps => ("T", "tap"),
        RowKind::Capacitors | RowKind::CapacitorUnits => ("C", "cap"),
        RowKind::Resistors => ("R", "res"),
        RowKind::Diodes => ("D", "diode"),
        RowKind::Instances => ("X", "cell"),
        RowKind::Unknown => ("·", "other"),
    }
}

/// Groups `morph_rects` by `(layer, group, net, device, entity)` when
/// `split_by_entity` is true (so hovering a column/track lifts that exact
/// entity), or by `(layer, group, net, device)` when false (so connected
/// same-net routing segments and via pads merge seamlessly with zero interior
/// seams at bends).
fn union_morph_rects<'a>(
    rects: impl IntoIterator<Item = &'a MorphRect>,
    proportional: bool,
    scale: f64,
    split_by_entity: bool,
) -> Vec<UnionPoly> {
    type Key = (
        usize,
        usize,
        Option<usize>,
        Option<usize>,
        Option<usize>,
        Option<(i32, i32)>,
    );
    let mut buckets: BTreeMap<Key, Vec<[f64; 4]>> = BTreeMap::new();
    for r in rects {
        let entity_key = if split_by_entity || r.device.is_some() {
            r.entity
        } else {
            None
        };
        let key = (r.layer, r.group, r.net, r.device, entity_key, r.gds_key);
        buckets
            .entry(key)
            .or_default()
            .push(if proportional { r.p } else { r.l });
    }
    let mut out = Vec::with_capacity(buckets.len());
    for ((layer, _group, net, device, entity, gds_key), list) in buckets {
        let loops = union::union_f64_rects(&list, scale);
        if !loops.is_empty() {
            out.push(UnionPoly {
                layer,
                loops,
                net,
                device,
                entity,
                gds_key,
            });
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn emit_transistor_row(
    rname: &str,
    lrow: &LogicalRow,
    l_env: [f64; 4],
    p_env: [f64; 4],
    ent_idx: usize,
    p_row: Option<&placed_rust_proto::ledare::rows::Row>,
    row_shapes: &[&cell_rust_proto::ledare::Shape],
    declarations: Option<&Declarations>,
    top_module: Option<&Module>,
    top_geom: Option<&Geometry>,
    device_index: &BTreeMap<String, usize>,
    net_index: &BTreeMap<String, usize>,
    layer_idx: &impl Fn(&str) -> usize,
    gds_key: &impl Fn(&str) -> Option<(i32, i32)>,
    next_group: &mut usize,
    morph_rects: &mut Vec<MorphRect>,
    prop_only_rects: &mut Vec<MorphRect>,
    labels: &mut Vec<LabelItem>,
    dev_l_bounds: &mut BTreeMap<usize, [f64; 4]>,
    dev_p_bounds: &mut BTreeMap<usize, [f64; 4]>,
) {
    let diff_l = layer_idx("diff");
    let poly_l = layer_idx("poly");

    let fingers: Vec<(Option<String>, bool)> =
        finger_plan_for_row(rname, p_env, declarations, top_module, top_geom);
    let nf = fingers.len().max(2);

    let p_active = top_geom
        .and_then(|g| {
            g.transistor_rows.iter().find(|tr| {
                tr.active.as_option().is_some_and(|a| {
                    (a.y0 as f64) >= p_env[1] - 500.0 && (a.y1 as f64) <= p_env[3] + 500.0
                })
            })
        })
        .and_then(|tr| tr.active.as_option())
        .map(|a| [a.x0 as f64, a.y0 as f64, a.x1 as f64, a.y1 as f64])
        .unwrap_or([
            p_env[0] + (p_env[2] - p_env[0]) * 0.04,
            p_env[1] + (p_env[3] - p_env[1]) * 0.22,
            p_env[2] - (p_env[2] - p_env[0]) * 0.04,
            p_env[3] - (p_env[3] - p_env[1]) * 0.22,
        ]);

    // Extract true channel/S-D `diff` shapes and `poly` fingers/gate straps
    // drawn by row placement (`rows_prop.shapes`). Channels are `diff` shapes
    // with empty net (`placed.proto`, `PlacedChannels`).
    let mut channels: Vec<[f64; 4]> = Vec::new();
    let mut sd_diffs: Vec<[f64; 4]> = Vec::new();
    let mut row_polys: Vec<([f64; 4], &str)> = Vec::new();
    for s in row_shapes {
        let Some(r) = s.rect.as_option() else {
            continue;
        };
        let rect = [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64];
        if s.layer == "diff" {
            if s.net.is_empty() {
                channels.push(rect);
            } else {
                sd_diffs.push(rect);
            }
        } else if s.layer == "poly" {
            row_polys.push((rect, s.net.as_str()));
        }
    }
    channels.sort_by(|a, b| a[0].total_cmp(&b[0]));
    sd_diffs.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let use_real_shapes = !fingers.is_empty() && channels.len() == fingers.len();
    let mut used_polys = vec![false; row_polys.len()];
    let mut finger_meta: Vec<(Option<usize>, Option<usize>, [f64; 4])> =
        Vec::with_capacity(fingers.len());

    let l_act_y0 = l_env[1] + (l_env[3] - l_env[1]) * 0.24;
    let l_act_y1 = l_env[3] - (l_env[3] - l_env[1]) * 0.24;
    let p_step = (p_active[2] - p_active[0]) / nf as f64;
    let p_gw = (p_step * 0.32).max(120.0);

    let mut run_start = 0usize;
    let mut run_px0: Option<f64> = None;
    let row_group = *next_group;
    *next_group += 1;

    for (idx, (dev_opt, is_dummy)) in fingers.iter().enumerate() {
        let di = dev_opt.as_ref().and_then(|d| device_index.get(d).copied());
        let g = di.map_or(row_group, |d| 40_000 + d);

        let synth_px0 = p_active[0] + idx as f64 * p_step;
        let synth_px1 = synth_px0 + p_step;

        let (p_diff, p_gate, poly_net_from_shape) = if use_real_shapes {
            let ch = channels[idx];
            let dx0 = sd_diffs
                .iter()
                .find(|sd| {
                    (sd[2] - ch[0]).abs() <= 1.0
                        && (sd[1] - ch[1]).abs() <= 1.0
                        && (sd[3] - ch[3]).abs() <= 1.0
                })
                .or_else(|| {
                    sd_diffs
                        .iter()
                        .find(|sd| (sd[2] - ch[0]).abs() <= 1.0 && sd[1] < ch[3] && sd[3] > ch[1])
                })
                .map_or(ch[0], |sd| {
                    let shared_left = idx > 0 && (channels[idx - 1][2] - sd[0]).abs() <= 1.0;
                    if shared_left {
                        (sd[0] + sd[2]) * 0.5
                    } else {
                        sd[0]
                    }
                });
            let dx1 = sd_diffs
                .iter()
                .find(|sd| {
                    (sd[0] - ch[2]).abs() <= 1.0
                        && (sd[1] - ch[1]).abs() <= 1.0
                        && (sd[3] - ch[3]).abs() <= 1.0
                })
                .or_else(|| {
                    sd_diffs
                        .iter()
                        .find(|sd| (sd[0] - ch[2]).abs() <= 1.0 && sd[1] < ch[3] && sd[3] > ch[1])
                })
                .map_or(ch[2], |sd| {
                    let shared_right =
                        idx + 1 < channels.len() && (channels[idx + 1][0] - sd[2]).abs() <= 1.0;
                    if shared_right {
                        (sd[0] + sd[2]) * 0.5
                    } else {
                        sd[2]
                    }
                });
            let real_diff = [dx0, ch[1], dx1, ch[3]];
            let matched_poly = row_polys.iter().enumerate().find(|(pi, (pr, _))| {
                !used_polys[*pi]
                    && (pr[0] - ch[0]).abs() <= 1.0
                    && (pr[2] - ch[2]).abs() <= 1.0
                    && pr[1] <= ch[1] + 1.0
                    && pr[3] >= ch[3] - 1.0
            });
            let (real_gate, pnet) = if let Some((pi, (pr, pnet_str))) = matched_poly {
                used_polys[pi] = true;
                (*pr, net_index.get(*pnet_str).copied())
            } else {
                (
                    [
                        ch[0],
                        ch[1] - (ch[3] - ch[1]) * 0.16,
                        ch[2],
                        ch[3] + (ch[3] - ch[1]) * 0.16,
                    ],
                    None,
                )
            };
            (real_diff, real_gate, pnet)
        } else {
            let pcx = (synth_px0 + synth_px1) * 0.5;
            (
                [synth_px0, p_active[1], synth_px1, p_active[3]],
                [
                    pcx - p_gw * 0.5,
                    p_active[1] - (p_active[3] - p_active[1]) * 0.16,
                    pcx + p_gw * 0.5,
                    p_active[3] + (p_active[3] - p_active[1]) * 0.16,
                ],
                None,
            )
        };

        let px0 = p_diff[0];
        let px1 = p_diff[2];
        let lx0 = lrow.map_x(px0);
        let lx1 = lrow.map_x(px1).max(lx0 + 3.0);
        if run_px0.is_none() {
            run_px0 = Some(px0);
        }

        let l_diff = [lx0, l_act_y0, lx1, l_act_y1];
        morph_rects.push(MorphRect {
            layer: diff_l,
            l: l_diff,
            p: p_diff,
            net: None,
            device: di,
            entity: Some(ent_idx),
            group: g,
            gds_key: gds_key("diff"),
        });

        let lcx = lrow.map_x((p_gate[0] + p_gate[2]) * 0.5);
        let l_gw = ((lx1 - lx0) * 0.32).clamp(2.8, 10.0);
        let l_gate = [
            lcx - l_gw * 0.5,
            l_env[1] + 4.0,
            lcx + l_gw * 0.5,
            l_env[3] - 4.0,
        ];
        let gate_net = poly_net_from_shape.or_else(|| {
            dev_opt
                .as_ref()
                .and_then(|dn| {
                    top_module.and_then(|m| match &m.body {
                        Some(module::Body::Netlist(nl)) => {
                            nl.devices.iter().find(|d| d.name == *dn)
                        }
                        _ => None,
                    })
                })
                .and_then(|d| match &d.kind {
                    Some(device::Kind::Mosfet(m)) => net_index.get(&m.g).copied(),
                    _ => None,
                })
        });
        let poly_group = if use_real_shapes {
            gate_net.map_or(row_group, |n| 10_000 + n)
        } else {
            let pg = *next_group;
            *next_group += 1;
            pg
        };
        morph_rects.push(MorphRect {
            layer: poly_l,
            l: l_gate,
            p: p_gate,
            net: gate_net,
            device: di,
            entity: Some(ent_idx),
            group: poly_group,
            gds_key: gds_key("poly"),
        });
        if use_real_shapes {
            finger_meta.push((di, gate_net, channels[idx]));
        }

        if let Some(di) = di {
            union_box(dev_l_bounds, di, [lx0, l_env[1], lx1, l_env[3]]);
            union_box(
                dev_p_bounds,
                di,
                [
                    p_diff[0].min(p_gate[0]),
                    p_diff[1].min(p_gate[1]),
                    p_diff[2].max(p_gate[2]),
                    p_diff[3].max(p_gate[3]),
                ],
            );
        }

        let next_same = fingers
            .get(idx + 1)
            .is_some_and(|(nd, ndum)| nd == dev_opt && ndum == is_dummy);
        if !next_same {
            let text = if *is_dummy {
                "dum".to_owned()
            } else {
                dev_opt.clone().unwrap_or_default()
            };
            if !text.is_empty() {
                let r_px0 = run_px0.unwrap_or(p_active[0] + run_start as f64 * p_step);
                let r_lx0 = lrow.map_x(r_px0);
                labels.push(LabelItem {
                    text,
                    kind: if *is_dummy { "dummy" } else { "device" }.to_owned(),
                    l: [(r_lx0 + lx1) * 0.5, (l_act_y0 + l_act_y1) * 0.5],
                    p: [(r_px0 + px1) * 0.5, (p_diff[1] + p_diff[3]) * 0.5],
                    color: if *is_dummy {
                        "#94a3b8".to_owned()
                    } else {
                        "#ffffff".to_owned()
                    },
                    layer: Some(diff_l),
                    net: None,
                    device: di,
                    entity: Some(ent_idx),
                    priority: if *is_dummy { 3 } else { 7 },
                });
            }
            run_start = idx + 1;
            run_px0 = None;
        }
    }

    // Emit horizontal poly gate straps / landing pads in Proportional mode (and
    // Mask highlights) so gate poly matches the mask layout identically.
    if use_real_shapes {
        for (pi, (pr, pnet_str)) in row_polys.iter().enumerate() {
            if used_polys[pi] {
                continue;
            }
            let net = net_index.get(*pnet_str).copied();
            let mut devs: BTreeSet<usize> = BTreeSet::new();
            for &(di_opt, fnet, ch) in &finger_meta {
                if ch[0] < pr[2] + 1.0
                    && ch[2] > pr[0] - 1.0
                    && (net.is_none() || fnet == net)
                    && let Some(di) = di_opt
                {
                    devs.insert(di);
                }
            }
            let device = if devs.len() == 1 {
                devs.into_iter().next()
            } else {
                None
            };
            prop_only_rects.push(MorphRect {
                layer: poly_l,
                l: l_env,
                p: *pr,
                net,
                device,
                entity: Some(ent_idx),
                group: net.map_or(row_group, |n| 10_000 + n),
                gds_key: gds_key("poly"),
            });
        }
    }
    let _ = p_row;
}

fn finger_plan_for_row(
    rname: &str,
    p_env: [f64; 4],
    declarations: Option<&Declarations>,
    top_module: Option<&Module>,
    top_geom: Option<&Geometry>,
) -> Vec<(Option<String>, bool)> {
    if let Some(g) = top_geom
        && let Some(tr) = g.transistor_rows.iter().find(|tr| {
            tr.active.as_option().is_some_and(|a| {
                (a.y0 as f64) >= p_env[1] - 500.0 && (a.y1 as f64) <= p_env[3] + 500.0
            })
        })
    {
        let mut seq = Vec::new();
        for _ in 0..tr.dummies.max(0) {
            seq.push((None, true));
        }
        for grp in &tr.groups {
            for _ in 0..grp.fingers.max(1) {
                seq.push((Some(grp.device.clone()), false));
            }
        }
        if tr.symmetric {
            for grp in tr.images.iter().rev() {
                for _ in 0..grp.fingers.max(1) {
                    seq.push((Some(grp.device.clone()), false));
                }
            }
        }
        for _ in 0..tr.dummies.max(0) {
            seq.push((None, true));
        }
        if !seq.is_empty() {
            return seq;
        }
    }

    let mut mos_fingers: BTreeMap<&str, usize> = BTreeMap::new();
    if let Some(m) = top_module
        && let Some(module::Body::Netlist(nl)) = &m.body
    {
        for d in &nl.devices {
            if let Some(device::Kind::Mosfet(mos)) = &d.kind {
                mos_fingers.insert(
                    d.name.as_str(),
                    (mos.fingers.max(1) * mos.multiplier.max(1)) as usize,
                );
            }
        }
    }
    if let Some(decl) = declarations {
        for frame in &decl.frames {
            for row in &frame.rows {
                if let Some(declared_row::Row::Transistors(t)) = &row.row
                    && t.name == rname
                {
                    let dummies = match t.dummies.as_option().and_then(|v| v.value.as_ref()) {
                        Some(placement_rust_proto::ledare::rows::value::Value::Int(n)) => {
                            (*n).max(0) as usize
                        }
                        _ => 0,
                    };
                    let mut names: Vec<String> = t.left.clone();
                    if let Some(right) = t.right.as_option() {
                        names.extend(right.names.iter().cloned());
                    }
                    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
                    for n in &names {
                        *counts.entry(n.as_str()).or_insert(0) += 1;
                    }
                    let mut seq = Vec::new();
                    for _ in 0..dummies {
                        seq.push((None, true));
                    }
                    for n in &names {
                        let total = mos_fingers.get(n.as_str()).copied().unwrap_or(2);
                        let occ = counts.get(n.as_str()).copied().unwrap_or(1).max(1);
                        let per = (total / occ).max(1);
                        for _ in 0..per {
                            seq.push((Some(n.clone()), false));
                        }
                    }
                    for _ in 0..dummies {
                        seq.push((None, true));
                    }
                    if !seq.is_empty() {
                        return seq;
                    }
                }
            }
        }
    }
    vec![(None, false); 4]
}

fn collect_row_devices(
    declarations: Option<&Declarations>,
    top_geom: Option<&Geometry>,
    rows_prop: &Rows,
) -> BTreeMap<String, Vec<String>> {
    let mut map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    if let Some(decl) = declarations {
        for frame in &decl.frames {
            for row in &frame.rows {
                match &row.row {
                    Some(declared_row::Row::Transistors(t)) => {
                        let mut devs: Vec<String> = t.left.clone();
                        if let Some(r) = t.right.as_option() {
                            devs.extend(r.names.iter().cloned());
                        }
                        dedup_preserve(&mut devs);
                        map.insert(t.name.clone(), devs);
                    }
                    Some(declared_row::Row::Resistors(r)) => {
                        if let Some(name) = decl_str(r.name.as_option()) {
                            let mut devs = r.left.clone();
                            if let Some(rt) = r.right.as_option() {
                                devs.extend(rt.names.iter().cloned());
                            }
                            dedup_preserve(&mut devs);
                            map.insert(name, devs);
                        }
                    }
                    Some(declared_row::Row::Capacitors(c)) => {
                        if let Some(name) = decl_str(c.name.as_option()) {
                            map.insert(name, c.names.clone());
                        }
                    }
                    Some(declared_row::Row::Diodes(d)) => {
                        if let Some(name) = decl_str(d.name.as_option()) {
                            map.insert(name, d.names.clone());
                        }
                    }
                    Some(declared_row::Row::CapacitorUnits(cu)) => {
                        if let Some(name) = decl_str(cu.name.as_option()) {
                            let mut devs: Vec<String> =
                                cu.places.iter().filter(|p| *p != "-").cloned().collect();
                            dedup_preserve(&mut devs);
                            map.insert(name, devs);
                        }
                    }
                    Some(declared_row::Row::Instances(inst)) => {
                        if let Some(name) = decl_str(inst.name.as_option()) {
                            let mut devs = inst.left.clone();
                            if let Some(rt) = inst.right.as_option() {
                                devs.extend(rt.names.iter().cloned());
                            }
                            dedup_preserve(&mut devs);
                            map.insert(name, devs);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    for obj in &rows_prop.objects {
        if !obj.row.is_empty() && !obj.cells.is_empty() {
            let entry = map.entry(obj.row.clone()).or_default();
            for rc in &obj.cells {
                if !entry.contains(&rc.instance) {
                    entry.push(rc.instance.clone());
                }
            }
        }
    }
    let _ = top_geom;
    map
}

fn decl_str(v: Option<&placement_rust_proto::ledare::rows::Value>) -> Option<String> {
    match v?.value.as_ref()? {
        placement_rust_proto::ledare::rows::value::Value::Str(s) => Some(s.clone()),
        _ => None,
    }
}

fn dedup_preserve(list: &mut Vec<String>) {
    let mut seen = BTreeSet::new();
    list.retain(|item| seen.insert(item.clone()));
}

#[allow(clippy::too_many_arguments)]
fn statement_from_proto(
    idx: usize,
    st: &statements_rust_proto::ledare::Statement,
    net_index: &BTreeMap<String, usize>,
    device_index: &BTreeMap<String, usize>,
    entity_by_name: &BTreeMap<String, usize>,
    entities: &[EntityItem],
    devices: &[DeviceItem],
    nets: &mut [NetItem],
) -> Option<StatementItem> {
    match st.kind.as_ref()? {
        statement::Kind::Cleared(c) => {
            let ent_ids: Vec<usize> = c
                .rows
                .iter()
                .filter_map(|r| entity_by_name.get(r).copied())
                .collect();
            let overlays: Vec<OverlayKind> = ent_ids
                .iter()
                .map(|&ei| OverlayKind::Band {
                    l: entities[ei].l_box,
                    p: entities[ei].p_box,
                    label: format!("clear({})", entities[ei].name),
                    tone: "clear".to_owned(),
                })
                .collect();
            Some(StatementItem {
                id: format!("stmt-{idx}"),
                kind: "cleared".to_owned(),
                badge: "CLR".to_owned(),
                title: format!("clear({})", c.rows.join(", ")),
                source: String::new(),
                why: String::new(),
                detail: format!(
                    "Keeps unrelated routing metal clear above transistor gates of {}.",
                    c.rows.join(", ")
                ),
                nets: Vec::new(),
                devices: Vec::new(),
                entities: ent_ids,
                overlays,
            })
        }
        statement::Kind::Shielded(sh) => {
            let mut ni: Vec<usize> = Vec::new();
            if let Some(&i) = net_index.get(&sh.net) {
                ni.push(i);
                nets[i].rules.push(format!("shielded by {}", sh.by));
            }
            if let Some(&i) = net_index.get(&sh.by)
                && !ni.contains(&i)
            {
                ni.push(i);
            }
            Some(StatementItem {
                id: format!("stmt-{idx}"),
                kind: "shielded".to_owned(),
                badge: "SHD".to_owned(),
                title: format!("shield({}, by = {})", sh.net, sh.by),
                source: String::new(),
                why: String::new(),
                detail: format!(
                    "Shields net `{}` with flanking `{}` conductors.",
                    sh.net, sh.by
                ),
                nets: ni,
                devices: Vec::new(),
                entities: Vec::new(),
                overlays: Vec::new(),
            })
        }
        statement::Kind::SingleCuts(sc) => {
            let ni: Vec<usize> = sc
                .nets
                .iter()
                .filter_map(|n| net_index.get(n).copied())
                .collect();
            for &i in &ni {
                nets[i].rules.push("single_cuts".to_owned());
            }
            Some(StatementItem {
                id: format!("stmt-{idx}"),
                kind: "single_cuts".to_owned(),
                badge: "1×".to_owned(),
                title: format!("single_cuts([{}])", sc.nets.join(", ")),
                source: String::new(),
                why: sc.why.as_deref().unwrap_or("").trim().to_owned(),
                detail: format!(
                    "Allows single-cut vias on [{}]{}.",
                    sc.nets.join(", "),
                    if sc.at.is_empty() {
                        String::new()
                    } else {
                        format!(" at {}", sc.at.join(", "))
                    }
                ),
                nets: ni,
                devices: Vec::new(),
                entities: Vec::new(),
                overlays: Vec::new(),
            })
        }
        statement::Kind::TwoCuts(tc) => {
            let axis = match tc.along.as_known() {
                Some(two_cuts::Axis::X) => " along x",
                Some(two_cuts::Axis::Y) => " along y",
                _ => "",
            };
            let ent_ids: Vec<usize> = tc
                .at
                .iter()
                .filter_map(|v| entity_by_name.get(v).copied())
                .collect();
            Some(StatementItem {
                id: format!("stmt-{idx}"),
                kind: "two_cuts".to_owned(),
                badge: "2×".to_owned(),
                title: format!("two_cuts({}){axis}", tc.at.join(", ")),
                source: String::new(),
                why: String::new(),
                detail: format!("Requires two-cut vias at {}{axis}.", tc.at.join(", ")),
                nets: Vec::new(),
                devices: Vec::new(),
                entities: ent_ids,
                overlays: Vec::new(),
            })
        }
        statement::Kind::Spaced(sp) => {
            let mut ni = Vec::new();
            for n in sp.a.iter().chain(&sp.b) {
                if let Some(&i) = net_index.get(n)
                    && !ni.contains(&i)
                {
                    ni.push(i);
                }
            }
            Some(StatementItem {
                id: format!("stmt-{idx}"),
                kind: "spaced".to_owned(),
                badge: "SPC".to_owned(),
                title: format!(
                    "spacing({}, {}) = {}×",
                    sp.a.join(", "),
                    sp.b.join(", "),
                    sp.times
                ),
                source: String::new(),
                why: String::new(),
                detail: format!(
                    "Keeps [{}] at least {}× minimum space from [{}].",
                    sp.a.join(", "),
                    sp.times,
                    sp.b.join(", ")
                ),
                nets: ni,
                devices: Vec::new(),
                entities: Vec::new(),
                overlays: Vec::new(),
            })
        }
        statement::Kind::Widened(w) => {
            let ni: Vec<usize> = w
                .nets
                .iter()
                .filter_map(|n| net_index.get(n).copied())
                .collect();
            Some(StatementItem {
                id: format!("stmt-{idx}"),
                kind: "widened".to_owned(),
                badge: "WID".to_owned(),
                title: format!(
                    "width({}) = {:.3} µm",
                    w.nets.join(", "),
                    w.nm as f64 * 1e-3
                ),
                source: String::new(),
                why: String::new(),
                detail: format!(
                    "Draws [{}] at {:.3} µm{}.",
                    w.nets.join(", "),
                    w.nm as f64 * 1e-3,
                    if w.layers.is_empty() {
                        String::new()
                    } else {
                        format!(" on {}", w.layers.join(", "))
                    }
                ),
                nets: ni,
                devices: Vec::new(),
                entities: Vec::new(),
                overlays: Vec::new(),
            })
        }
        statement::Kind::SameMetal(sm) => {
            let cov = match sm.coverage.as_known() {
                Some(statements_rust_proto::ledare::same_metal::Coverage::NONE) => "none",
                Some(statements_rust_proto::ledare::same_metal::Coverage::EQUAL) => "equal",
                _ => "unspecified",
            };
            let dev_ids: Vec<usize> = sm
                .members
                .iter()
                .filter_map(|m| device_index.get(m).copied())
                .collect();
            let overlays: Vec<OverlayKind> = dev_ids
                .iter()
                .map(|&di| OverlayKind::Band {
                    l: devices[di].l_box,
                    p: devices[di].p_box,
                    label: format!("same_metal({cov})"),
                    tone: "warn".to_owned(),
                })
                .collect();
            Some(StatementItem {
                id: format!("stmt-{idx}"),
                kind: "same_metal".to_owned(),
                badge: "MET".to_owned(),
                title: format!("same_metal([{}], {cov})", sm.members.join(", ")),
                source: String::new(),
                why: String::new(),
                detail: format!(
                    "Requires `{cov}` metal coverage over gates of [{}].",
                    sm.members.join(", ")
                ),
                nets: Vec::new(),
                devices: dev_ids,
                entities: Vec::new(),
                overlays,
            })
        }
        statement::Kind::Ordered(ord) => {
            let rel = format_ordered_relation(ord.relation.as_known());
            let mut ent_ids = Vec::new();
            let mut overlays = Vec::new();
            if let (Some(&e1), Some(&e2)) = (
                entity_by_name.get(&ord.first),
                entity_by_name.get(&ord.second),
            ) {
                ent_ids.push(e1);
                if e2 != e1 {
                    ent_ids.push(e2);
                }
                let b1l = entities[e1].l_box;
                let b2l = entities[e2].l_box;
                let b1p = entities[e1].p_box;
                let b2p = entities[e2].p_box;
                overlays.push(OverlayKind::FreeArrow {
                    l: [
                        (b1l[0] + b1l[2]) * 0.5,
                        (b1l[1] + b1l[3]) * 0.5,
                        (b2l[0] + b2l[2]) * 0.5,
                        (b2l[1] + b2l[3]) * 0.5,
                    ],
                    p: [
                        (b1p[0] + b1p[2]) * 0.5,
                        (b1p[1] + b1p[3]) * 0.5,
                        (b2p[0] + b2p[2]) * 0.5,
                        (b2p[1] + b2p[3]) * 0.5,
                    ],
                    label: rel.to_owned(),
                });
            }
            Some(StatementItem {
                id: format!("stmt-{idx}"),
                kind: "ordered".to_owned(),
                badge: "ORD".to_owned(),
                title: format!("order({} {rel} {})", ord.first, ord.second),
                source: String::new(),
                why: String::new(),
                detail: format!(
                    "Pinned spatial order: `{}` {rel} `{}`{}.",
                    ord.first,
                    ord.second,
                    if ord.layers.is_empty() {
                        String::new()
                    } else {
                        format!(" on {}", ord.layers.join(", "))
                    }
                ),
                nets: Vec::new(),
                devices: Vec::new(),
                entities: ent_ids,
                overlays,
            })
        }
        statement::Kind::Sided(sd) => {
            let rel = format_ordered_relation(sd.relation.as_known());
            let ent_ids = entity_by_name.get(&sd.via).copied().into_iter().collect();
            Some(StatementItem {
                id: format!("stmt-{idx}"),
                kind: "sided".to_owned(),
                badge: "SIDE".to_owned(),
                title: format!("side({}({}) {rel} {})", sd.via, sd.layer, sd.other),
                source: String::new(),
                why: String::new(),
                detail: format!(
                    "Pins via `{}` pads on {} {rel} `{}`.",
                    sd.via, sd.layer, sd.other
                ),
                nets: Vec::new(),
                devices: Vec::new(),
                entities: ent_ids,
                overlays: Vec::new(),
            })
        }
        statement::Kind::CutChoices(cc) => {
            let mode = match cc.mode.as_known() {
                Some(cut_choices::Mode::AUTO) => "auto",
                Some(cut_choices::Mode::HEURISTIC) => "heuristic",
                _ => "auto",
            };
            Some(StatementItem {
                id: format!("stmt-{idx}"),
                kind: "cut_choices".to_owned(),
                badge: "CUT".to_owned(),
                title: format!("cut_choices(\"{mode}\")"),
                source: String::new(),
                why: String::new(),
                detail: format!("Via-cut selection mode set to `{mode}`."),
                nets: Vec::new(),
                devices: Vec::new(),
                entities: Vec::new(),
                overlays: Vec::new(),
            })
        }
        statement::Kind::Alike(al) => {
            let pairs: Vec<String> = al
                .gaps
                .iter()
                .map(|g| format!("{}–{}", g.upper, g.lower))
                .collect();
            Some(StatementItem {
                id: format!("stmt-{idx}"),
                kind: "alike".to_owned(),
                badge: "EQ".to_owned(),
                title: format!("alike({})", pairs.join(", ")),
                source: String::new(),
                why: al.why.trim().to_owned(),
                detail: format!("Holds row gaps equal: {}.", pairs.join(", ")),
                nets: Vec::new(),
                devices: Vec::new(),
                entities: Vec::new(),
                overlays: Vec::new(),
            })
        }
        statement::Kind::LeastWidths(r) => {
            relaxation_stmt(idx, "least_widths", "RLX", r, net_index, entity_by_name)
        }
        statement::Kind::NoEndPads(r) => {
            relaxation_stmt(idx, "no_end_pads", "RLX", r, net_index, entity_by_name)
        }
        statement::Kind::LeastSpaces(r) => {
            relaxation_stmt(idx, "least_spaces", "RLX", r, net_index, entity_by_name)
        }
        statement::Kind::LeastEndCaps(r) => {
            relaxation_stmt(idx, "least_end_caps", "RLX", r, net_index, entity_by_name)
        }
        statement::Kind::LeastEnclosures(r) => {
            relaxation_stmt(idx, "least_enclosures", "RLX", r, net_index, entity_by_name)
        }
        statement::Kind::NoNotchFill(r) => {
            relaxation_stmt(idx, "no_notch_fill", "RLX", r, net_index, entity_by_name)
        }
        statement::Kind::NoMatchedEnclosures(nm) => {
            let dev_ids: Vec<usize> = nm
                .devices
                .iter()
                .filter_map(|d| device_index.get(d).copied())
                .collect();
            Some(StatementItem {
                id: format!("stmt-{idx}"),
                kind: "no_matched_enclosures".to_owned(),
                badge: "RLX".to_owned(),
                title: format!("no_matched_enclosures([{}])", nm.devices.join(", ")),
                source: String::new(),
                why: nm.why.as_deref().unwrap_or("").trim().to_owned(),
                detail: format!(
                    "Uses minimum via enclosures instead of matched-device enclosures on {}.",
                    nm.devices.join(", ")
                ),
                nets: Vec::new(),
                devices: dev_ids,
                entities: Vec::new(),
                overlays: Vec::new(),
            })
        }
        statement::Kind::AllowUnrelatedConductors(au) => {
            let dev_ids: Vec<usize> = au
                .members
                .iter()
                .filter_map(|d| device_index.get(d).copied())
                .collect();
            Some(StatementItem {
                id: format!("stmt-{idx}"),
                kind: "allow_unrelated_conductors".to_owned(),
                badge: "RLX".to_owned(),
                title: format!("allow_unrelated_conductors([{}])", au.members.join(", ")),
                source: String::new(),
                why: au.why.trim().to_owned(),
                detail: format!(
                    "Permits unrelated routing conductors over gates of [{}].",
                    au.members.join(", ")
                ),
                nets: Vec::new(),
                devices: dev_ids,
                entities: Vec::new(),
                overlays: Vec::new(),
            })
        }
    }
}

fn relaxation_stmt(
    idx: usize,
    kind: &str,
    badge: &str,
    r: &RelaxationStatement,
    net_index: &BTreeMap<String, usize>,
    entity_by_name: &BTreeMap<String, usize>,
) -> Option<StatementItem> {
    let at_entities: Vec<usize> =
        r.at.iter()
            .filter_map(|v| entity_by_name.get(v).copied())
            .collect();
    // When `at` restricts a `no_end_pads` statement to specific vias, highlight
    // those vias instead of illuminating the entire net.
    let ni: Vec<usize> = if at_entities.is_empty() {
        r.nets
            .iter()
            .filter_map(|n| net_index.get(n).copied())
            .collect()
    } else {
        Vec::new()
    };
    let mut parts: Vec<String> = Vec::new();
    if !r.nets.is_empty() {
        parts.push(r.nets.join(", "));
    }
    if !r.layers.is_empty() {
        parts.push(format!("layers=[{}]", r.layers.join(", ")));
    }
    if !r.at.is_empty() {
        parts.push(format!("at=[{}]", r.at.join(", ")));
    }
    let scope = if parts.is_empty() {
        "cell".to_owned()
    } else {
        parts.join(", ")
    };
    Some(StatementItem {
        id: format!("stmt-{idx}"),
        kind: kind.to_owned(),
        badge: badge.to_owned(),
        title: format!("{kind}({scope})"),
        source: String::new(),
        why: r.why.trim().to_owned(),
        detail: format!("Guideline relaxation `{kind}` scoped to {scope}."),
        nets: ni,
        devices: Vec::new(),
        entities: at_entities,
        overlays: Vec::new(),
    })
}

fn describe_device(dev: &Device) -> (String, String, Vec<String>, String) {
    match &dev.kind {
        Some(device::Kind::Mosfet(m)) => {
            let pol = match m.polarity.as_known() {
                Some(Polarity::NMOS) => "NMOS",
                Some(Polarity::PMOS) => "PMOS",
                _ => "MOS",
            };
            let w_um = m.finger_width_nm as f64 * 1e-3;
            let l_um = m.length_nm as f64 * 1e-3;
            let nf = m.fingers.max(1);
            let mult = m.multiplier.max(1);
            let summary = if mult > 1 {
                format!("W={w_um:.2} L={l_um:.2} nf={nf} m={mult}")
            } else {
                format!("W={w_um:.2} L={l_um:.2} nf={nf}")
            };
            let mut nets = vec![m.d.clone(), m.g.clone(), m.s.clone(), m.b.clone()];
            dedup_preserve(&mut nets);
            let detail = format!(
                "{pol} {} ({}, {summary}) — D={}, G={}, S={}, B={}.",
                dev.name, m.device_class, m.d, m.g, m.s, m.b
            );
            (pol.to_owned(), summary, nets, detail)
        }
        Some(device::Kind::PdkCapacitor(c)) => {
            let summary = format!(
                "{:.2}×{:.2} µm (m={})",
                c.width_nm as f64 * 1e-3,
                c.length_nm as f64 * 1e-3,
                c.multiplier.max(1)
            );
            let mut nets = vec![c.a.clone(), c.b.clone()];
            dedup_preserve(&mut nets);
            let detail = format!(
                "Capacitor {} ({}, {summary}) — a={}, b={}.",
                dev.name, c.device_class, c.a, c.b
            );
            ("CAP".to_owned(), summary, nets, detail)
        }
        Some(device::Kind::PdkResistor(r)) => {
            let summary = format!(
                "{:.2}×{:.2} µm (m={})",
                r.width_nm as f64 * 1e-3,
                r.length_nm as f64 * 1e-3,
                r.multiplier.max(1)
            );
            let mut nets = vec![r.a.clone(), r.b.clone(), r.body.clone()];
            dedup_preserve(&mut nets);
            let detail = format!(
                "Resistor {} ({}, {summary}) — a={}, b={}, body={}.",
                dev.name, r.device_class, r.a, r.b, r.body
            );
            ("RES".to_owned(), summary, nets, detail)
        }
        Some(device::Kind::PdkDiode(d)) => {
            let summary = format!(
                "{:.2}×{:.2} µm",
                d.width_nm as f64 * 1e-3,
                d.length_nm as f64 * 1e-3
            );
            let mut nets = vec![d.a.clone(), d.c.clone()];
            dedup_preserve(&mut nets);
            let detail = format!(
                "Diode {} ({}, {summary}) — anode={}, cathode={}.",
                dev.name, d.device_class, d.a, d.c
            );
            ("DIODE".to_owned(), summary, nets, detail)
        }
        _ => (
            "DEV".to_owned(),
            String::new(),
            Vec::new(),
            format!("Device {}.", dev.name),
        ),
    }
}

fn infer_node_nets(expanded: &Expanded, graph: &Graph, rows: &Rows) -> BTreeMap<String, String> {
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    let pin_net: BTreeMap<&str, &str> = rows
        .pins
        .iter()
        .filter_map(|p| Some((p.name.as_str(), p.shape.as_option()?.net.as_str())))
        .collect();
    for n in &graph.nodes {
        if let Some(node::Kind::Pin(p)) = &n.kind
            && let Some(&net) = pin_net.get(p.source.as_str())
        {
            map.insert(p.name.clone(), net.to_owned());
        }
    }
    for exp in &graph.exports {
        if let Some(seg) = graph.segments.iter().find(|s| s.name == exp.segment) {
            map.entry(seg.start.clone())
                .or_insert_with(|| exp.net.clone());
            map.entry(seg.end.clone())
                .or_insert_with(|| exp.net.clone());
        }
    }
    for frame in &expanded.frames {
        for tr in &frame.tracks {
            for wire in &tr.wires {
                for stop in &wire.stops {
                    if !wire.net.is_empty() {
                        map.entry(stop.clone()).or_insert_with(|| wire.net.clone());
                    }
                }
            }
        }
        for col in &frame.columns {
            for n in &col.nodes {
                if !col.net.is_empty() {
                    map.entry(n.clone()).or_insert_with(|| col.net.clone());
                }
            }
        }
    }
    for _ in 0..12 {
        let mut changed = false;
        for seg in &graph.segments {
            if let Some(net) = map.get(&seg.start).cloned() {
                if !map.contains_key(&seg.end) {
                    map.insert(seg.end.clone(), net);
                    changed = true;
                }
            } else if let Some(net) = map.get(&seg.end).cloned() {
                map.insert(seg.start.clone(), net);
                changed = true;
            }
        }
        for n in &graph.nodes {
            if let Some(node::Kind::Via(v)) = &n.kind {
                let target =
                    v.at.as_deref()
                        .or_else(|| v.on.as_option().map(|o| o.first.as_str()));
                if let Some(t) = target {
                    if let Some(net) = map.get(t).cloned()
                        && !map.contains_key(&v.name)
                    {
                        map.insert(v.name.clone(), net);
                        changed = true;
                    } else if let Some(net) = map.get(&v.name).cloned()
                        && !map.contains_key(t)
                    {
                        map.insert(t.to_owned(), net);
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    map
}

fn cut_layer_between(bottom: &str, top: &str) -> Option<&'static str> {
    match (bottom, top) {
        ("diff" | "poly" | "tap", "li" | "m1") => Some("contact"),
        ("li", "m1") => Some("mcon"),
        ("m1", "m2") => Some("via1"),
        ("m2", "m3") => Some("via2"),
        ("m3", "m4") => Some("via3"),
        ("m4", "m5") => Some("via4"),
        ("m5", "m6") => Some("via5"),
        ("capm" | "cap2m", _) => Some("capm_via"),
        _ => None,
    }
}

fn fallback_prop_seg(
    prop_points: &BTreeMap<String, (f64, f64)>,
    start: &str,
    end: &str,
    width: i64,
    fallback: [f64; 4],
) -> [f64; 4] {
    let (Some(&(x0, y0)), Some(&(x1, y1))) = (prop_points.get(start), prop_points.get(end)) else {
        return fallback;
    };
    let half = if width > 0 { width as f64 * 0.5 } else { 110.0 };
    [
        x0.min(x1) - half,
        y0.min(y1) - half,
        x0.max(x1) + half,
        y0.max(y1) + half,
    ]
}

fn union_rect_slice(rects: &[[f64; 4]]) -> [f64; 4] {
    let mut b = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for r in rects {
        b[0] = b[0].min(r[0]);
        b[1] = b[1].min(r[1]);
        b[2] = b[2].max(r[2]);
        b[3] = b[3].max(r[3]);
    }
    b
}

fn slice_run_box(
    prop_points: &BTreeMap<String, (f64, f64)>,
    start: &str,
    end: &str,
    run_box: [f64; 4],
) -> [f64; 4] {
    let (Some(&(x0, y0)), Some(&(x1, y1))) = (prop_points.get(start), prop_points.get(end)) else {
        return run_box;
    };
    let horiz = (run_box[2] - run_box[0]) >= (run_box[3] - run_box[1]);
    if horiz {
        let sx0 = x0.min(x1).clamp(run_box[0], run_box[2]);
        let sx1 = x0.max(x1).clamp(run_box[0], run_box[2]);
        if sx1 > sx0 + 1.0 {
            [sx0, run_box[1], sx1, run_box[3]]
        } else {
            run_box
        }
    } else {
        let sy0 = y0.min(y1).clamp(run_box[1], run_box[3]);
        let sy1 = y0.max(y1).clamp(run_box[1], run_box[3]);
        if sy1 > sy0 + 1.0 {
            [run_box[0], sy0, run_box[2], sy1]
        } else {
            run_box
        }
    }
}

fn rows_envelope(rows: &Rows) -> Option<[f64; 4]> {
    let mut b = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for r in &rows.rows {
        if let Some(e) = r.envelope.as_option() {
            b[0] = b[0].min(e.x0 as f64);
            b[1] = b[1].min(e.y0 as f64);
            b[2] = b[2].max(e.x1 as f64);
            b[3] = b[3].max(e.y1 as f64);
        }
    }
    b[0].is_finite().then_some(b)
}

fn map_prop_rect_to_logical(pr: [f64; 4], logical: &LogicalLayout, rows_prop: &Rows) -> [f64; 4] {
    let mut lb = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for row in &rows_prop.rows {
        let Some(e) = row.envelope.as_option() else {
            continue;
        };
        if (e.x0 as f64) < pr[2]
            && (e.x1 as f64) > pr[0]
            && (e.y0 as f64) < pr[3]
            && (e.y1 as f64) > pr[1]
            && let Some(lr) = logical.rows.get(&row.name)
        {
            lb[0] = lb[0].min(lr.x0 - 8.0);
            lb[1] = lb[1].min(lr.y0 - 6.0);
            lb[2] = lb[2].max(lr.x1 + 8.0);
            lb[3] = lb[3].max(lr.y1 + 6.0);
        }
    }
    if lb[0].is_finite() {
        return lb;
    }
    logical.extent
}

fn union_box(map: &mut BTreeMap<usize, [f64; 4]>, key: usize, rect: [f64; 4]) {
    map.entry(key)
        .and_modify(|b| {
            b[0] = b[0].min(rect[0]);
            b[1] = b[1].min(rect[1]);
            b[2] = b[2].max(rect[2]);
            b[3] = b[3].max(rect[3]);
        })
        .or_insert(rect);
}

fn row_kind_name(kind: RowKind) -> &'static str {
    match kind {
        RowKind::Transistors => "transistor row",
        RowKind::Taps => "tap rail",
        RowKind::Capacitors => "capacitor row",
        RowKind::Resistors => "resistor row",
        RowKind::Diodes => "diode row",
        RowKind::CapacitorUnits => "capacitor units",
        RowKind::Instances => "child cells row",
        RowKind::Unknown => "row",
    }
}

fn format_ordered_relation(rel: Option<ordered::Relation>) -> &'static str {
    match rel {
        Some(ordered::Relation::LEFT_OF) => "left_of",
        Some(ordered::Relation::RIGHT_OF) => "right_of",
        Some(ordered::Relation::BELOW) => "below",
        Some(ordered::Relation::ABOVE) => "above",
        Some(ordered::Relation::RELATION_UNSPECIFIED) | None => "near",
    }
}

fn format_gap(g: Option<&placed_rust_proto::ledare::rows::Gap>) -> String {
    match g.and_then(|g| g.gap.as_ref()) {
        Some(gap::Gap::Nm(nm)) => format!("exact {:.3} µm", *nm as f64 * 1e-3),
        Some(gap::Gap::AtLeast(0)) => "auto".to_owned(),
        Some(gap::Gap::AtLeast(nm)) => format!("at least {:.3} µm", *nm as f64 * 1e-3),
        None => "auto".to_owned(),
    }
}

fn compute_line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0usize];
    for (idx, byte) in text.bytes().enumerate() {
        if byte == b'\n' {
            starts.push(idx + 1);
        }
    }
    starts
}

fn byte_to_line(starts: &[usize], offset: usize) -> usize {
    match starts.binary_search(&offset) {
        Ok(i) => i + 1,
        Err(i) => i.max(1),
    }
}

fn net_accent_color(index: usize, name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("vdd") || lower.starts_with("avdd") {
        return "#ef4444".to_owned();
    }
    if lower.starts_with("vss") || lower.starts_with("gnd") {
        return "#60a5fa".to_owned();
    }
    const PALETTE: &[&str] = &[
        "#f59e0b", "#10b981", "#ec4899", "#a855f7", "#06b6d4", "#84cc16", "#f97316", "#38bdf8",
    ];
    PALETTE[index % PALETTE.len()].to_owned()
}
