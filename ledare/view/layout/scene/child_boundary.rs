// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Placed child [`PhysicalInterface`] boundaries in parent Logical and
//! Proportional scenes:
//! - resolves child placements and parent-promised axis coincidences before
//!   logical placement;
//! - builds transformed Proportional + Logical [`ChildBoundaryScene`]s from
//!   each child's `PhysicalInterface` alone (plus optional parent `Drawn`,
//!   `DrawingBindings`, and `InterfaceReport` for attachments, pads/cuts,
//!   continued-route highlights, and obligation status);
//! - preserves stable `(occurrence_path, resource_kind, public_key)` selection
//!   identities across view changes and reflections.

use std::collections::{BTreeMap, BTreeSet};

use cell_rust_proto::ledare::{Geometry, Shape};
use circuit_rust_proto::ledare::{Module, module, port};
use expansion_rust_proto::ledare::stick::{
    AuthoredLine, AuthoredLineSource, Expanded, authored_line, authored_line_source,
};
use gds_view::PdkLayers;
use graph_rust_proto::ledare::routing::{Graph, Node, Pin, Segment, node, segment};
use lowering_rust_proto::ledare::lowering::Drawn;
use physical_interface_rust_proto::ledare::{
    Axis, ConnectForm, ContributionKind, DrawingBindings, InterfaceCheckEntry,
    InterfaceCheckStatus, InterfacePort, InterfaceReport, LayerOwnership, PhysicalInterface,
    Requirement, Site, guarantee, requirement,
};
use placed_rust_proto::ledare::rows::{Row, Rows};
use placement_rust_proto::ledare::rows::{AlignAnchor, Declarations, align_anchor};
use serde::{Deserialize, Serialize};

use super::interface::{
    AttachmentEventItem, FeedPolicyRow, InspectorFields, InterfacePortGroupItem, MissingFeedItem,
    SelectionIdentity, SiteOriginItem, axis_name, convert_attachment, convert_diagnostics,
    edge_name, edge_outward_dir, format_origin_label, format_site_display, guarantee_status,
    incidental_edges_for_rects, interior_anchor, landmark_line_in_outline, landmark_tick_point,
    merge_counterexamples, outline_edge_line, rect_i64_to_f64, rects_bounds_i64, region_loops_f64,
    status_name, strip_end_segment, transform_axis, transform_edge, transform_landmark_qnm,
    transform_region_rects,
};
use super::mask::CellTransform;
use super::mask::passives::is_cut_layer;
use super::routing::cut_joins_layer;
use crate::logical::{
    ChildFeatureInput, ChildPlacementInput, LogicalChildLayout, LogicalLayout,
    PromisedAxisCoincidence,
};

/// Internal resolved placement metadata for one child instance with a supplied
/// [`PhysicalInterface`].
#[derive(Debug, Clone)]
pub(crate) struct ResolvedChildPlacement<'a> {
    pub(crate) instance: String,
    pub(crate) row: String,
    pub(crate) interface: &'a PhysicalInterface,
    pub(crate) prop_xf: CellTransform,
    pub(crate) prop_outline_nm: [i64; 4],
    pub(crate) parent_net_by_port: BTreeMap<String, String>,
    pub(crate) feature_ids_by_site: BTreeMap<(String, String), Vec<String>>,
    pub(crate) matched_contacts_by_site: BTreeMap<(String, String), Vec<String>>,
}

impl ResolvedChildPlacement<'_> {
    /// Whether a row's contact is one of this child's: its pin by the
    /// contact's `device`, or a contact without one (legacy
    /// `<row>.<inst>.<port>` naming) that matched one of its sites.
    pub(crate) fn owns_contact(&self, contact: &placed_rust_proto::ledare::rows::Contact) -> bool {
        if !contact.device.is_empty() {
            return contact.device == self.instance;
        }
        self.matched_contacts_by_site
            .values()
            .any(|names| names.contains(&contact.name))
    }
}

/// Transformed abutting edge on a placed child boundary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChildAbuttingEdge {
    pub edge: String,
    pub l_line: [f64; 4],
    pub p_line: [f64; 4],
    pub status: String,
    pub selection_key: SelectionIdentity,
    pub inspector: InspectorFields,
}

/// Transformed `line_at` tick on a placed child landmark.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChildLineAtTick {
    pub requested_nm: i64,
    pub requested_quarter_nm: i64,
    pub actual_quarter_nm: i64,
    pub actual_nm: f64,
    pub local_origin_p: [f64; 2],
    pub l_tick: [f64; 2],
    pub p_tick: [f64; 2],
    pub status: String,
    pub selection_key: SelectionIdentity,
    pub inspector: InspectorFields,
}

/// Transformed named landmark on a placed child boundary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChildLandmarkItem {
    pub name: String,
    pub axis: String,
    pub coordinate_quarter_nm: i64,
    pub coordinate_nm: f64,
    pub l_line: [f64; 4],
    pub p_line: [f64; 4],
    pub promised_coincident: bool,
    pub selection_key: SelectionIdentity,
    pub published_position: Option<ChildLineAtTick>,
    pub inspector: InspectorFields,
}

/// Transformed mating or continuable end mark on a placed child site.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChildMatingEndItem {
    pub side: String,
    pub continuable: bool,
    pub outward_direction: [i8; 2],
    pub l_end_segment: [f64; 4],
    pub p_end_segment: [f64; 4],
    pub width_nm: i64,
    pub used_by_parent: bool,
    pub status: String,
    pub selection_key: SelectionIdentity,
    pub inspector: InspectorFields,
}

/// Transformed designated conductor strip on a placed child site.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChildDesignatedStrip {
    pub orientation: String,
    pub layer: String,
    pub p_rect: [f64; 4],
    pub width_nm: i64,
    pub mating_ends: Vec<ChildMatingEndItem>,
}

/// Actual parent attachment onto a placed child site, shown separately from
/// unoccupied site metal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChildSiteAttachment {
    pub kind: String,
    pub layer: String,
    pub parent_net: String,
    pub p_rect: [f64; 4],
    pub l_point: [f64; 2],
    pub cut_count: u32,
    pub pad_rects: Vec<[f64; 4]>,
    pub cut_rects: Vec<[f64; 4]>,
    /// The cut layer of each of `cut_rects`, in its order.
    pub cut_layers: Vec<String>,
}

/// One placed child site in Logical and Proportional coordinates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChildSiteItem {
    pub key: String,
    pub display_name: String,
    pub layer: String,
    pub optional_site: bool,
    pub access_role: String,
    pub straight_orientation: String,
    pub selection_key: SelectionIdentity,
    pub p_loops: Vec<Vec<(f64, f64)>>,
    pub p_hit_rects: Vec<[f64; 4]>,
    pub p_bounds: Option<[f64; 4]>,
    pub p_anchor: Option<[f64; 2]>,
    pub l_box: [f64; 4],
    pub l_anchor: [f64; 2],
    pub designated: Option<ChildDesignatedStrip>,
    pub incidental_edge_sides: Vec<String>,
    pub origins: Vec<SiteOriginItem>,
    pub attachments: Vec<ChildSiteAttachment>,
    /// True when the site exposes accessible metal beyond actual parent
    /// attachments (drawn visibly without suggesting a via fits there).
    pub unoccupied_metal_present: bool,
    pub label_text: String,
    /// `"inline"`, `"leader"`, or `"inspector"` when multiple labels compete.
    pub label_placement: String,
    pub label_l: [f64; 2],
    pub leader_l: Option<[f64; 2]>,
    pub status: String,
    pub inspector: InspectorFields,
}

/// One placed child port with distinct child-local pin name and parent net
/// name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChildPortItem {
    pub child_port: String,
    pub parent_net: String,
    pub parent_net_index: Option<usize>,
    pub group: String,
    pub can_leave_open: bool,
    pub single_unnamed_site: bool,
    pub selection_key: SelectionIdentity,
    pub obligation_status: String,
    pub sites: Vec<ChildSiteItem>,
    pub policy_rows: Vec<FeedPolicyRow>,
    pub inspector: InspectorFields,
}

/// One constrained piece of a continued parent route extending a child's
/// `continuable` end up to its stopping terminal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContinuedRoutePiece {
    pub segment_name: String,
    pub l_rect: [f64; 4],
    pub p_rect: [f64; 4],
}

/// Highlighted continued route from a child's `continuable` end to its
/// stopping terminal, naming the declaration supplying its constrained width.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContinuedRouteItem {
    pub instance: String,
    pub child_port: String,
    pub site_key: String,
    pub side: String,
    pub layer: String,
    pub parent_net: String,
    pub width_nm: i64,
    pub width_source: String,
    pub stopping_terminal: String,
    pub selection_key: SelectionIdentity,
    pub pieces: Vec<ContinuedRoutePiece>,
    pub inspector: InspectorFields,
}

/// Indicator marking a geometric relation that Logical projection could not
/// preserve without distortion or a false join, pointing to a physical-scale
/// detail region.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhysicalDetailIndicator {
    pub kind: String,
    pub label: String,
    pub p_box: [f64; 4],
    pub l_anchor: [f64; 2],
    pub selection_keys: Vec<SelectionIdentity>,
}

/// Complete transformed boundary for one placed child instance inside the
/// parent's Logical and Proportional scenes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChildBoundaryScene {
    pub instance: String,
    pub row: String,
    pub target_label: String,
    pub top_cell: String,
    pub x: i64,
    pub y: i64,
    pub rotation: i32,
    pub mirror: bool,
    pub local_origin_p: [f64; 2],
    pub l_outline: [f64; 4],
    pub p_outline: [f64; 4],
    pub selection_key: SelectionIdentity,
    pub abutting_edges: Vec<ChildAbuttingEdge>,
    pub landmarks: Vec<ChildLandmarkItem>,
    pub port_groups: Vec<InterfacePortGroupItem>,
    pub ports: Vec<ChildPortItem>,
    pub continued_routes: Vec<ContinuedRouteItem>,
    pub detail_indicators: Vec<PhysicalDetailIndicator>,
    pub has_warning: bool,
    pub inspector: InspectorFields,
}

/// Resolves placed child instances against `child_interfaces` and produces
/// [`ChildPlacementInput`]s for [`crate::logical::place_with_children`].
#[allow(clippy::too_many_arguments)]
pub(crate) fn prepare_child_placements<'a>(
    child_interfaces: Option<&'a BTreeMap<String, PhysicalInterface>>,
    expanded: &Expanded,
    rows_initial: &Rows,
    rows_prop: &Rows,
    declarations: Option<&Declarations>,
    top_module: Option<&Module>,
    top_geom: Option<&Geometry>,
    drawing_bindings: Option<&DrawingBindings>,
) -> (Vec<ResolvedChildPlacement<'a>>, Vec<ChildPlacementInput>) {
    let Some(child_interfaces) = child_interfaces else {
        return (Vec::new(), Vec::new());
    };
    if child_interfaces.is_empty() {
        return (Vec::new(), Vec::new());
    }

    // Index placements from DrawingBindings and top_geom.placements.
    let mut binding_by_inst: BTreeMap<
        &str,
        &physical_interface_rust_proto::ledare::PlacedInstanceBinding,
    > = BTreeMap::new();
    if let Some(db) = drawing_bindings {
        for pi in &db.instances {
            binding_by_inst.insert(pi.instance.as_str(), pi);
        }
    }
    let mut geom_pl_by_inst: BTreeMap<&str, &cell_rust_proto::ledare::Placement> = BTreeMap::new();
    if let Some(geom) = top_geom {
        for pl in &geom.placements {
            geom_pl_by_inst.insert(pl.name.as_str(), pl);
        }
    }
    let mut circuit_inst_by_name: BTreeMap<&str, &circuit_rust_proto::ledare::Instance> =
        BTreeMap::new();
    if let Some(mod_) = top_module
        && let Some(module::Body::Netlist(nl)) = &mod_.body
    {
        for inst in &nl.instances {
            circuit_inst_by_name.insert(inst.name.as_str(), inst);
        }
    }

    // Index RowCell boxes by instance for both rows_initial and rows_prop.
    let initial_cells = index_row_cells(rows_initial);
    let prop_cells = index_row_cells(rows_prop);
    let initial_rows_by_name: BTreeMap<&str, &Row> = rows_initial
        .rows
        .iter()
        .map(|r| (r.name.as_str(), r))
        .collect();
    let prop_rows_by_name: BTreeMap<&str, &Row> = rows_prop
        .rows
        .iter()
        .map(|r| (r.name.as_str(), r))
        .collect();

    // Collect candidate placed instances in deterministic row order.
    let mut candidate_instances: Vec<(String, String)> = Vec::new();
    let mut seen_inst: BTreeSet<String> = BTreeSet::new();
    for obj in &rows_initial.objects {
        for rc in &obj.cells {
            if !rc.instance.is_empty() && seen_inst.insert(rc.instance.clone()) {
                candidate_instances.push((rc.instance.clone(), obj.row.clone()));
            }
        }
    }
    for row in &rows_initial.rows {
        for pi in &row.placed_instances {
            if !pi.instance.is_empty() && seen_inst.insert(pi.instance.clone()) {
                candidate_instances.push((pi.instance.clone(), row.name.clone()));
            }
        }
    }
    for inst_name in binding_by_inst.keys() {
        if seen_inst.insert((*inst_name).to_owned()) {
            let row = initial_cells
                .get(*inst_name)
                .map(|(r, _)| r.clone())
                .unwrap_or_default();
            candidate_instances.push(((*inst_name).to_owned(), row));
        }
    }
    for inst_name in geom_pl_by_inst.keys() {
        if seen_inst.insert((*inst_name).to_owned()) {
            let row = initial_cells
                .get(*inst_name)
                .map(|(r, _)| r.clone())
                .unwrap_or_default();
            candidate_instances.push(((*inst_name).to_owned(), row));
        }
    }

    // Collect explicit parent-promised axis coincidences from Expanded & Declarations.
    let promised_axes = collect_promised_axes(expanded, rows_initial, declarations);

    let mut resolved_list: Vec<ResolvedChildPlacement<'a>> = Vec::new();
    let mut logical_inputs: Vec<ChildPlacementInput> = Vec::new();

    for (inst_name, row_name) in candidate_instances {
        let binding = binding_by_inst.get(inst_name.as_str()).copied();
        let geom_pl = geom_pl_by_inst.get(inst_name.as_str()).copied();
        let circuit_inst = circuit_inst_by_name.get(inst_name.as_str()).copied();

        let Some(child_iface) =
            resolve_child_interface(child_interfaces, &inst_name, binding, geom_pl, circuit_inst)
        else {
            continue;
        };
        let Some(raw_outline) = child_iface
            .outline
            .as_option()
            .filter(|r| r.x0 < r.x1 && r.y0 < r.y1)
            .map(|r| [r.x0, r.y0, r.x1, r.y1])
        else {
            continue;
        };

        let init_box = initial_cells.get(inst_name.as_str()).map(|(_, b)| *b);
        let prop_box = prop_cells
            .get(inst_name.as_str())
            .map(|(_, b)| *b)
            .or(init_box);
        let effective_row = if !row_name.is_empty() {
            row_name
        } else if let Some((r, _)) = initial_cells.get(inst_name.as_str()) {
            r.clone()
        } else if let Some(r) = rows_initial
            .rows
            .iter()
            .find(|r| r.contacts.iter().any(|c| c.device == inst_name))
        {
            r.name.clone()
        } else {
            // Fall back to the first row whose envelope contains the placed child outline.
            let probe_xf = if let Some(b) = binding {
                CellTransform::new(b.x, b.y, b.rotation, b.mirror)
            } else if let Some(pl) = geom_pl {
                CellTransform::new(pl.x, pl.y, pl.rotation, pl.mirror)
            } else {
                CellTransform::IDENTITY
            };
            let probe_outline = probe_xf.rect_i64(raw_outline);
            rows_initial
                .rows
                .iter()
                .find(|r| {
                    r.envelope.as_option().is_some_and(|env| {
                        let er = [env.x0, env.y0, env.x1, env.y1];
                        rects_overlap_i64(er, probe_outline)
                    })
                })
                .map(|r| r.name.clone())
                .unwrap_or_default()
        };

        // Determine exact transform in proportional coordinates and initial-row coordinates.
        let base_xf = if let Some(b) = binding {
            CellTransform::new(b.x, b.y, b.rotation, b.mirror)
        } else if let Some(pl) = geom_pl {
            CellTransform::new(pl.x, pl.y, pl.rotation, pl.mirror)
        } else if let Some(pb) = prop_box {
            CellTransform::new(pb[0] - raw_outline[0], pb[1] - raw_outline[1], 0, false)
        } else {
            CellTransform::IDENTITY
        };

        // Align prop_xf and initial_xf Y offsets to row boxes when lowering
        // shifted row vertical offsets relative to drawn coordinates.
        let prop_xf = align_xf_to_box(base_xf, raw_outline, prop_box);
        let initial_xf = align_xf_to_box(base_xf, raw_outline, init_box);
        let prop_outline_nm = prop_xf.rect_i64(raw_outline);
        let initial_outline_nm = initial_xf.rect_i64(raw_outline);

        // Build child_port -> parent_net map.
        let mut parent_net_by_port: BTreeMap<String, String> = BTreeMap::new();
        if let Some(ci) = circuit_inst {
            for conn in &ci.connections {
                parent_net_by_port.insert(conn.port.clone(), conn.net.clone());
            }
        }
        for row in [
            initial_rows_by_name.get(effective_row.as_str()).copied(),
            prop_rows_by_name.get(effective_row.as_str()).copied(),
        ]
        .into_iter()
        .flatten()
        {
            for pi in &row.placed_instances {
                if pi.instance == inst_name {
                    for pp in &pi.ports {
                        if !pp.parent_net.is_empty() {
                            parent_net_by_port
                                .entry(pp.name.clone())
                                .or_insert_with(|| pp.parent_net.clone());
                        }
                    }
                }
            }
            for c in &row.contacts {
                if c.device == inst_name
                    && !c.terminal.is_empty()
                    && let Some(sh) = c.shape.as_option()
                    && !sh.net.is_empty()
                {
                    parent_net_by_port
                        .entry(c.terminal.clone())
                        .or_insert_with(|| sh.net.clone());
                }
            }
        }

        // Match contacts on `effective_row` to child sites and build logical
        // ChildFeatureInputs.
        let row_contacts: &[placed_rust_proto::ledare::rows::Contact] = initial_rows_by_name
            .get(effective_row.as_str())
            .map(|r| r.contacts.as_slice())
            .unwrap_or(&[]);

        let mut features: Vec<ChildFeatureInput> = Vec::new();
        let mut feature_ids_by_site: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
        let mut matched_contacts_by_site: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();

        for port in &child_iface.ports {
            for site in &port.sites {
                let Some(reg) = site.region.as_option() else {
                    continue;
                };
                let t_rects = transform_region_rects(reg, initial_xf);
                let Some(s_bounds) = rects_bounds_i64(&t_rects) else {
                    continue;
                };
                let matched_contacts = match_site_contacts(
                    &inst_name,
                    port,
                    site,
                    &t_rects,
                    row_contacts,
                    parent_net_by_port.get(&port.name).map(String::as_str),
                );

                // Detect opposite-end through-runs (e.g., left+right or bottom+top
                // mating ends on one strip) so Logical preserves full through-run extent.
                let (has_left_end, has_right_end, has_bot_end, has_top_end) = site
                    .designated
                    .as_option()
                    .map(|d| {
                        let mut l = false;
                        let mut r = false;
                        let mut b = false;
                        let mut t = false;
                        for end in &d.mating_ends {
                            if let Some(e) = end.side.as_known() {
                                match transform_edge(e, initial_xf.rotation, initial_xf.mirror) {
                                    port::Edge::LEFT => l = true,
                                    port::Edge::RIGHT => r = true,
                                    port::Edge::BOTTOM => b = true,
                                    port::Edge::TOP => t = true,
                                    port::Edge::EDGE_UNSPECIFIED => {}
                                }
                            }
                        }
                        (l, r, b, t)
                    })
                    .unwrap_or((false, false, false, false));

                let on_left = s_bounds[0] <= initial_outline_nm[0] + 1 || has_left_end;
                let on_right = s_bounds[2] >= initial_outline_nm[2] - 1 || has_right_end;
                let on_bottom = s_bounds[1] <= initial_outline_nm[1] + 1 || has_bot_end;
                let on_top = s_bounds[3] >= initial_outline_nm[3] - 1 || has_top_end;
                let spans_x = on_left && on_right;
                let spans_y = on_bottom && on_top;

                let fid = format!("site:{}:{}", port.name, site.key);
                feature_ids_by_site
                    .insert((port.name.clone(), site.key.clone()), vec![fid.clone()]);
                matched_contacts_by_site.insert(
                    (port.name.clone(), site.key.clone()),
                    matched_contacts.clone(),
                );
                features.push(ChildFeatureInput {
                    id: fid,
                    port: port.name.clone(),
                    site_key: site.key.clone(),
                    landmark: String::new(),
                    rect_nm: s_bounds,
                    landmark_qnm: None,
                    is_vertical_landmark: false,
                    is_horizontal_landmark: false,
                    attached_contacts: matched_contacts,
                    on_left,
                    on_right,
                    on_bottom,
                    on_top,
                    spans_x,
                    spans_y,
                });
            }
        }

        for lm in &child_iface.landmarks {
            let axis = lm.axis.as_known().unwrap_or(Axis::AXIS_UNSPECIFIED);
            let (t_axis, t_qnm) =
                transform_landmark_qnm(axis, lm.coordinate_quarter_nm, initial_xf);
            let is_v = t_axis == Axis::AXIS_VERTICAL;
            let is_h = t_axis == Axis::AXIS_HORIZONTAL;
            if !is_v && !is_h {
                continue;
            }
            let c_nm = t_qnm / 4;
            let rect_nm = if is_v {
                [c_nm, initial_outline_nm[1], c_nm, initial_outline_nm[3]]
            } else {
                [initial_outline_nm[0], c_nm, initial_outline_nm[2], c_nm]
            };
            features.push(ChildFeatureInput {
                id: format!("lm:{}", lm.name),
                port: String::new(),
                site_key: String::new(),
                landmark: lm.name.clone(),
                rect_nm,
                landmark_qnm: Some(t_qnm),
                is_vertical_landmark: is_v,
                is_horizontal_landmark: is_h,
                attached_contacts: Vec::new(),
                on_left: false,
                on_right: false,
                on_bottom: false,
                on_top: false,
                spans_x: is_h,
                spans_y: is_v,
            });
        }

        let child_prefix = format!("child.{inst_name}:");
        let child_promised: Vec<PromisedAxisCoincidence> = promised_axes
            .iter()
            .filter(|p| p.first.starts_with(&child_prefix) || p.second.starts_with(&child_prefix))
            .cloned()
            .collect();

        if !effective_row.is_empty() {
            logical_inputs.push(ChildPlacementInput {
                instance: inst_name.clone(),
                row: effective_row.clone(),
                outline_nm: initial_outline_nm,
                features,
                promised_axes: child_promised,
            });
        }
        resolved_list.push(ResolvedChildPlacement {
            instance: inst_name,
            row: effective_row,
            interface: child_iface,
            prop_xf,
            prop_outline_nm,
            parent_net_by_port,
            feature_ids_by_site,
            matched_contacts_by_site,
        });
    }

    (resolved_list, logical_inputs)
}

/// Builds complete transformed [`ChildBoundaryScene`]s for every resolved
/// child placement in the parent scene.
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_child_boundaries(
    resolved: &[ResolvedChildPlacement<'_>],
    logical: &LogicalLayout,
    graph: &Graph,
    drawn: Option<&Drawn>,
    drawing_bindings: Option<&DrawingBindings>,
    report: Option<&InterfaceReport>,
    net_index: &BTreeMap<String, usize>,
    prop_points: &BTreeMap<String, (f64, f64)>,
    prop_pins: &BTreeMap<&str, &Shape>,
    pdk_layers: Option<&PdkLayers>,
) -> Vec<ChildBoundaryScene> {
    let report_entries: &[InterfaceCheckEntry] = report.map_or(&[], |r| r.entries.as_slice());

    // Pre-collect parent via pads, cuts, and wire shapes for attachment and
    // continued-route highlighting.
    let parent_shapes: Vec<ParentShapeInfo<'_>> = collect_parent_shapes(drawn, drawing_bindings);

    let mut out = Vec::with_capacity(resolved.len());
    for rc in resolved {
        let inst = &rc.instance;
        let child_iface = rc.interface;
        let xf = rc.prop_xf;
        let p_outline = rect_i64_to_f64(rc.prop_outline_nm);
        let l_child: Option<&LogicalChildLayout> = logical.children.get(inst);
        let l_outline = l_child.map(|c| c.l_outline).unwrap_or(p_outline);
        let local_origin_p = [xf.x as f64, xf.y as f64];

        let identity = child_iface.identity.as_option();
        let target_label = identity
            .map(|id| id.target_label.clone())
            .unwrap_or_default();
        let top_cell = identity.map(|id| id.top_cell.clone()).unwrap_or_default();

        // Index child's own guarantees.
        let mut published_pos_by_lm: BTreeMap<&str, (Axis, i64)> = BTreeMap::new();
        let mut abutting_edges_seen: BTreeSet<String> = BTreeSet::new();
        let mut abutting_edges: Vec<ChildAbuttingEdge> = Vec::new();

        for g in &child_iface.guarantees {
            match &g.kind {
                Some(guarantee::Kind::Abutment(abut)) => {
                    for e in &abut.edges {
                        let Some(edge) = e.as_known() else { continue };
                        let Some(orig_ename) = edge_name(edge) else {
                            continue;
                        };
                        let t_edge = transform_edge(edge, xf.rotation, xf.mirror);
                        let Some(ename) = edge_name(t_edge) else {
                            continue;
                        };
                        if abutting_edges_seen.insert(ename.to_owned()) {
                            let p_line =
                                outline_edge_line(rc.prop_outline_nm, t_edge).unwrap_or(p_outline);
                            let l_line = rect_edge_line_f64(l_outline, t_edge);
                            let status = if identity.is_some_and(|id| id.unchecked) {
                                "unchecked".to_owned()
                            } else {
                                "passed".to_owned()
                            };
                            abutting_edges.push(ChildAbuttingEdge {
                                edge: ename.to_owned(),
                                l_line,
                                p_line,
                                status: status.clone(),
                                selection_key: SelectionIdentity::guarantee(
                                    inst,
                                    &format!("abut:{orig_ename}"),
                                ),
                                inspector: InspectorFields {
                                    rule: "abutment".to_owned(),
                                    source: String::new(),
                                    owner: inst.clone(),
                                    units: String::new(),
                                    status,
                                    detail: format!(
                                        "Child `{inst}` abutting {ename} edge (transformed)."
                                    ),
                                },
                            });
                        }
                    }
                }
                Some(guarantee::Kind::PublishedPosition(pos)) => {
                    let axis = pos.axis.as_known().unwrap_or(Axis::AXIS_UNSPECIFIED);
                    published_pos_by_lm.insert(pos.landmark.as_str(), (axis, pos.coordinate_nm));
                }
                _ => {}
            }
        }

        // Build transformed child landmarks with `line_at` ticks.
        let promised_lm_set = l_child.map(|c| &c.promised_coincident_landmarks);
        let mut landmarks: Vec<ChildLandmarkItem> = Vec::with_capacity(child_iface.landmarks.len());
        for lm in &child_iface.landmarks {
            let axis = lm.axis.as_known().unwrap_or(Axis::AXIS_UNSPECIFIED);
            let (t_axis, t_qnm) = transform_landmark_qnm(axis, lm.coordinate_quarter_nm, xf);
            let axis_str = axis_name(t_axis);
            let coord_nm = t_qnm as f64 / 4.0;
            let p_line =
                landmark_line_in_outline(rc.prop_outline_nm, t_axis, t_qnm).unwrap_or(p_outline);
            let l_line = match t_axis {
                Axis::AXIS_VERTICAL => {
                    let lx = l_child
                        .and_then(|c| c.v_landmark_lx.get(&lm.name).copied())
                        .unwrap_or_else(|| {
                            interp_in_span(
                                coord_nm,
                                p_outline[0],
                                p_outline[2],
                                l_outline[0],
                                l_outline[2],
                            )
                        });
                    [lx, l_outline[1], lx, l_outline[3]]
                }
                Axis::AXIS_HORIZONTAL => {
                    let ly = l_child
                        .and_then(|c| c.h_landmark_ly.get(&lm.name).copied())
                        .unwrap_or_else(|| {
                            interp_in_span(
                                coord_nm,
                                p_outline[1],
                                p_outline[3],
                                l_outline[1],
                                l_outline[3],
                            )
                        });
                    [l_outline[0], ly, l_outline[2], ly]
                }
                Axis::AXIS_UNSPECIFIED => l_outline,
            };
            let promised_coincident = promised_lm_set.is_some_and(|s| s.contains(&lm.name));
            let published_position =
                published_pos_by_lm
                    .get(lm.name.as_str())
                    .map(|&(_orig_ax, requested_nm)| {
                        let p_tick =
                            landmark_tick_point(rc.prop_outline_nm, t_axis, t_qnm, local_origin_p)
                                .unwrap_or([
                                    (p_line[0] + p_line[2]) * 0.5,
                                    (p_line[1] + p_line[3]) * 0.5,
                                ]);
                        let l_tick = [(l_line[0] + l_line[2]) * 0.5, (l_line[1] + l_line[3]) * 0.5];
                        let gkey = format!("guarantee:line_at:{}", lm.name);
                        let status = if identity.is_some_and(|id| id.unchecked) {
                            "unchecked".to_owned()
                        } else {
                            "passed".to_owned()
                        };
                        ChildLineAtTick {
                            requested_nm,
                            requested_quarter_nm: requested_nm.saturating_mul(4),
                            actual_quarter_nm: t_qnm,
                            actual_nm: coord_nm,
                            local_origin_p,
                            l_tick,
                            p_tick,
                            status: status.clone(),
                            selection_key: SelectionIdentity::guarantee(inst, &gkey),
                            inspector: InspectorFields {
                                rule: "line_at".to_owned(),
                                source: String::new(),
                                owner: inst.clone(),
                                units: "nm".to_owned(),
                                status,
                                detail: format!(
                                    "Child `{inst}` line_at `{}`: local {} nm, placed {} nm.",
                                    lm.name, requested_nm, coord_nm
                                ),
                            },
                        }
                    });
            let status = if identity.is_some_and(|id| id.unchecked) {
                "unchecked".to_owned()
            } else {
                "passed".to_owned()
            };
            landmarks.push(ChildLandmarkItem {
                name: lm.name.clone(),
                axis: axis_str.to_owned(),
                coordinate_quarter_nm: t_qnm,
                coordinate_nm: coord_nm,
                l_line,
                p_line,
                promised_coincident,
                selection_key: SelectionIdentity::landmark(inst, &lm.name),
                published_position,
                inspector: InspectorFields {
                    rule: "landmark".to_owned(),
                    source: String::new(),
                    owner: inst.clone(),
                    units: "quarter_nm".to_owned(),
                    status,
                    detail: format!(
                        "{axis_str} landmark `{}.{}` at {} nm{}.",
                        inst,
                        lm.name,
                        coord_nm,
                        if promised_coincident {
                            " (promised axis coincidence)"
                        } else {
                            ""
                        }
                    ),
                },
            });
        }

        // Group child's own requirements by port.
        let mut child_reqs_by_port: BTreeMap<&str, Vec<&Requirement>> = BTreeMap::new();
        for req in &child_iface.requirements {
            child_reqs_by_port
                .entry(req.port.as_str())
                .or_default()
                .push(req);
        }

        // Build child ports & sites in schematic / authored order (stable under
        // reflection & rotation!).
        let mut ports: Vec<ChildPortItem> = Vec::with_capacity(child_iface.ports.len());
        let mut port_index_by_name: BTreeMap<&str, usize> = BTreeMap::new();
        let mut port_missing_feeds: BTreeMap<&str, Vec<MissingFeedItem>> = BTreeMap::new();
        let mut continued_routes: Vec<ContinuedRouteItem> = Vec::new();
        let mut detail_indicators: Vec<PhysicalDetailIndicator> = Vec::new();

        // Carry unpreserved logical relations from the solver.
        if let Some(lc) = l_child {
            for rel in &lc.unpreserved_relations {
                detail_indicators.push(PhysicalDetailIndicator {
                    kind: rel.kind.clone(),
                    label: rel.label.clone(),
                    p_box: rel.p_box,
                    l_anchor: rel.l_anchor,
                    selection_keys: rel
                        .feature_ids
                        .iter()
                        .map(|fid| SelectionIdentity::new(inst, "feature", fid.clone()))
                        .collect(),
                });
            }
        }

        // Track placed label anchors across this child so competing labels
        // (such as two aliases on a single wire) cleanly move to leaders or
        // the inspector.
        let mut occupied_label_spots: Vec<[f64; 2]> = Vec::new();

        for (pidx, cport) in child_iface.ports.iter().enumerate() {
            port_index_by_name.insert(cport.name.as_str(), pidx);
            let parent_net = rc
                .parent_net_by_port
                .get(&cport.name)
                .cloned()
                .unwrap_or_default();
            let parent_net_index = net_index.get(&parent_net).copied();
            let cport_reqs = child_reqs_by_port
                .get(cport.name.as_str())
                .map(Vec::as_slice)
                .unwrap_or(&[]);

            // Evaluate parent integration entries for this child port.
            let occ_entries =
                collect_child_port_report_entries(report_entries, inst, &cport.name, &parent_net);
            let policy_rows = build_child_policy_rows(
                inst,
                cport,
                &parent_net,
                cport_reqs,
                &occ_entries,
                report.is_some_and(|r| r.checked),
            );
            let obligation_status = derive_child_obligation_status(
                &policy_rows,
                &occ_entries,
                report.is_some_and(|r| r.checked),
            );

            let mut sites: Vec<ChildSiteItem> = Vec::with_capacity(cport.sites.len());
            for site in &cport.sites {
                let t_rects = site
                    .region
                    .as_option()
                    .map(|reg| transform_region_rects(reg, xf))
                    .unwrap_or_default();
                let p_loops = region_loops_f64(&t_rects);
                let p_hit_rects: Vec<[f64; 4]> =
                    t_rects.iter().copied().map(rect_i64_to_f64).collect();
                let p_bounds = rects_bounds_i64(&t_rects).map(rect_i64_to_f64);
                let p_anchor = interior_anchor(&t_rects);

                // Retrieve solved Logical box from LogicalChildLayout.
                let fid = rc
                    .feature_ids_by_site
                    .get(&(cport.name.clone(), site.key.clone()))
                    .and_then(|v| v.first())
                    .cloned()
                    .unwrap_or_else(|| format!("site:{}:{}", cport.name, site.key));
                let l_box = l_child
                    .and_then(|c| c.feature_l_box.get(&fid).copied())
                    .unwrap_or_else(|| {
                        p_bounds.map_or(l_outline, |pb| {
                            map_rect_between_outlines(pb, p_outline, l_outline)
                        })
                    });
                let l_anchor = [(l_box[0] + l_box[2]) * 0.5, (l_box[1] + l_box[3]) * 0.5];

                // Flag nonrectangular cavity/notch geometry (e.g. U-shape or
                // hollow frame) for physical-scale detail inspection if Logical
                // simplifies it to a box.
                if is_nonrectangular_with_cavity(&t_rects, &p_loops)
                    && let Some(pb) = p_bounds
                {
                    detail_indicators.push(PhysicalDetailIndicator {
                        kind: "cavity_geometry".to_owned(),
                        label: format!(
                            "Site `{}.{}` has nonrectangular cavity/notch geometry; inspect at physical scale.",
                            inst,
                            format_site_display(&cport.name, &site.key)
                        ),
                        p_box: pb,
                        l_anchor,
                        selection_keys: vec![SelectionIdentity::site(inst, &cport.name, &site.key)],
                    });
                }

                // Collect actual parent attachments (pads, cuts, wire touches)
                // separately from unoccupied site metal, placing each
                // attachment's logical marker at its actual via/wire anchor.
                let site_contacts = rc
                    .matched_contacts_by_site
                    .get(&(cport.name.clone(), site.key.clone()))
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                let attachments = collect_site_attachments(
                    inst,
                    &cport.name,
                    site,
                    &parent_net,
                    &t_rects,
                    p_bounds,
                    l_box,
                    l_anchor,
                    site_contacts,
                    graph,
                    logical,
                    prop_points,
                    &occ_entries,
                    report.is_some_and(|r| r.checked),
                    &parent_shapes,
                    pdk_layers,
                );
                let unoccupied_metal_present = site_has_unoccupied_metal(&t_rects, &attachments);

                // Transform designated conductor strip & mating/continuable ends,
                // and trace continued routes on continuable ends.
                let mut offered_edges: BTreeSet<i32> = BTreeSet::new();
                let designated = site.designated.as_option().and_then(|d| {
                    if d.x0 >= d.x1 || d.y0 >= d.y1 {
                        return None;
                    }
                    let t_strip = xf.rect_i64([d.x0, d.y0, d.x1, d.y1]);
                    let orig_orient = d.orientation.as_known().unwrap_or(Axis::AXIS_UNSPECIFIED);
                    let t_orient = transform_axis(orig_orient, xf.rotation);
                    let width_nm = match t_orient {
                        Axis::AXIS_HORIZONTAL => t_strip[3] - t_strip[1],
                        Axis::AXIS_VERTICAL => t_strip[2] - t_strip[0],
                        Axis::AXIS_UNSPECIFIED => {
                            (t_strip[2] - t_strip[0]).min(t_strip[3] - t_strip[1])
                        }
                    };
                    let mut mating_ends = Vec::with_capacity(d.mating_ends.len());
                    for end in &d.mating_ends {
                        let Some(orig_edge) = end.side.as_known() else {
                            continue;
                        };
                        let Some(orig_ename) = edge_name(orig_edge) else {
                            continue;
                        };
                        let t_edge = transform_edge(orig_edge, xf.rotation, xf.mirror);
                        let Some(ename) = edge_name(t_edge) else {
                            continue;
                        };
                        offered_edges.insert(t_edge as i32);
                        let p_seg = strip_end_segment(t_strip, t_edge);
                        let l_seg = rect_edge_line_f64(l_box, t_edge);
                        let out_dir = edge_outward_dir(t_edge);
                        let gkey = format!(
                            "guarantee:mating_offer:{}:{}:{orig_ename}",
                            cport.name, site.key
                        );
                        let mut used_by_parent = parent_uses_mating_end(
                            p_seg,
                            out_dir,
                            &site.layer,
                            &parent_net,
                            &parent_shapes,
                        );

                        if end.continuable
                            && let Some(cont) = trace_continued_route(
                                inst,
                                &cport.name,
                                &site.key,
                                ename,
                                out_dir,
                                &site.layer,
                                &parent_net,
                                t_strip,
                                width_nm,
                                site_contacts,
                                graph,
                                logical,
                                prop_points,
                                prop_pins,
                                &parent_shapes,
                            )
                        {
                            used_by_parent = true;
                            continued_routes.push(cont);
                        }

                        let rule = if end.continuable {
                            "continuable"
                        } else {
                            "reaches"
                        };
                        let status =
                            guarantee_status(occ_entries.iter().copied().find(|e| e.key == gkey));
                        mating_ends.push(ChildMatingEndItem {
                            side: ename.to_owned(),
                            continuable: end.continuable,
                            outward_direction: out_dir,
                            l_end_segment: l_seg,
                            p_end_segment: p_seg,
                            width_nm,
                            used_by_parent,
                            status: status.clone(),
                            selection_key: SelectionIdentity::guarantee(inst, &gkey),
                            inspector: InspectorFields {
                                rule: rule.to_owned(),
                                source: String::new(),
                                owner: inst.clone(),
                                units: "nm".to_owned(),
                                status,
                                detail: format!(
                                    "{} {rule} end on `{}.{}` ({ename}, {}, {width_nm} nm).",
                                    if used_by_parent { "Used" } else { "Offered" },
                                    inst,
                                    format_site_display(&cport.name, &site.key),
                                    site.layer,
                                ),
                            },
                        });
                    }
                    Some(ChildDesignatedStrip {
                        orientation: axis_name(t_orient).to_owned(),
                        layer: site.layer.clone(),
                        p_rect: rect_i64_to_f64(t_strip),
                        width_nm,
                        mating_ends,
                    })
                });

                let incidental_edge_sides =
                    incidental_edges_for_rects(&t_rects, rc.prop_outline_nm, &offered_edges);
                let origins: Vec<SiteOriginItem> = site
                    .origins
                    .iter()
                    .map(|o| {
                        let nested_occ = if o.instance.is_empty() {
                            inst.clone()
                        } else {
                            format!("{inst}/{}", o.instance)
                        };
                        SiteOriginItem {
                            instance: o.instance.clone(),
                            port: o.port.clone(),
                            site_key: o.site_key.clone(),
                            selection_key: SelectionIdentity::site(
                                &nested_occ,
                                &o.port,
                                &o.site_key,
                            ),
                        }
                    })
                    .collect();

                // Label text distinguishing child-local pin name from parent net name,
                // plus automatic leader/inspector deconfliction when labels compete.
                let display_name = format_site_display(&cport.name, &site.key);
                let label_text = if parent_net.is_empty() || parent_net == cport.name {
                    display_name.clone()
                } else {
                    format!("{display_name} ({parent_net})")
                };
                let collisions = occupied_label_spots
                    .iter()
                    .filter(|s| {
                        (s[0] - l_anchor[0]).abs() < 12.0 && (s[1] - l_anchor[1]).abs() < 10.0
                    })
                    .count();
                occupied_label_spots.push(l_anchor);
                let (label_placement, leader_l) = match collisions {
                    0 => ("inline".to_owned(), None),
                    1 => (
                        "leader".to_owned(),
                        Some([l_anchor[0] + 14.0, l_anchor[1] + 10.0]),
                    ),
                    _ => ("inspector".to_owned(), None),
                };

                let access_role = if site.optional_site {
                    "extra_access".to_owned()
                } else {
                    "required_access".to_owned()
                };
                let report_checked = report.is_some_and(|r| r.checked);
                let site_violated = occ_entries.iter().any(|e| {
                    entry_violates_child_site(
                        e,
                        inst,
                        &cport.name,
                        site,
                        cport.single_unnamed_site,
                        !attachments.is_empty(),
                    )
                });
                let site_status = if site_violated {
                    "violated".to_owned()
                } else if obligation_status == "violated" {
                    if !attachments.is_empty() {
                        "satisfied_locally".to_owned()
                    } else if report_checked {
                        "passed".to_owned()
                    } else {
                        "unchecked".to_owned()
                    }
                } else {
                    obligation_status.clone()
                };
                let mut detail_parts = vec![format!(
                    "Child site `{inst}.{display_name}` on `{}`",
                    site.layer
                )];
                if !parent_net.is_empty() {
                    detail_parts.push(format!("parent net `{parent_net}`"));
                } else {
                    detail_parts.push("unconnected".to_owned());
                }
                if site.optional_site {
                    detail_parts.push("extra access".to_owned());
                }
                if !attachments.is_empty() {
                    let cuts: u32 = attachments.iter().map(|a| a.cut_count).sum();
                    detail_parts.push(format!(
                        "{} attachment(s), {cuts} cut(s)",
                        attachments.len()
                    ));
                } else {
                    detail_parts.push("no parent attachment".to_owned());
                }
                if !origins.is_empty() {
                    let origs: Vec<String> = origins
                        .iter()
                        .map(|o| format_origin_label(&o.instance, &o.port, &o.site_key))
                        .collect();
                    detail_parts.push(format!("origins: {}", origs.join(", ")));
                }
                sites.push(ChildSiteItem {
                    key: site.key.clone(),
                    display_name,
                    layer: site.layer.clone(),
                    optional_site: site.optional_site,
                    access_role,
                    straight_orientation: axis_name(transform_axis(
                        site.straight_orientation
                            .as_known()
                            .unwrap_or(Axis::AXIS_UNSPECIFIED),
                        xf.rotation,
                    ))
                    .to_owned(),
                    selection_key: SelectionIdentity::site(inst, &cport.name, &site.key),
                    p_loops,
                    p_hit_rects,
                    p_bounds,
                    p_anchor,
                    l_box,
                    l_anchor,
                    designated,
                    incidental_edge_sides,
                    origins,
                    attachments,
                    unoccupied_metal_present,
                    label_text,
                    label_placement,
                    label_l: l_anchor,
                    leader_l,
                    status: site_status.clone(),
                    inspector: InspectorFields {
                        rule: if site.optional_site {
                            "optional_site".to_owned()
                        } else {
                            "site".to_owned()
                        },
                        source: String::new(),
                        owner: inst.clone(),
                        units: "nm".to_owned(),
                        status: site_status,
                        detail: detail_parts.join("; "),
                    },
                });
            }

            if obligation_status == "violated" {
                let detail = policy_rows
                    .iter()
                    .find(|r| r.status == "violated")
                    .map(|r| r.inspector.detail.clone())
                    .unwrap_or_else(|| format!("{inst}.{} violated", cport.name));
                let violated_site_keys: Vec<String> = sites
                    .iter()
                    .filter(|s| s.status == "violated")
                    .map(|s| s.key.clone())
                    .collect();
                let missing_keys = if !violated_site_keys.is_empty() {
                    violated_site_keys
                } else {
                    vec![
                        sites
                            .iter()
                            .find(|s| !s.optional_site && s.attachments.is_empty())
                            .or_else(|| sites.first())
                            .map(|s| s.key.clone())
                            .unwrap_or_default(),
                    ]
                };
                for sk in missing_keys {
                    port_missing_feeds
                        .entry(cport.name.as_str())
                        .or_default()
                        .push(MissingFeedItem {
                            instance: inst.clone(),
                            port: cport.name.clone(),
                            site_key: sk.clone(),
                            detail: detail.clone(),
                            selection_key: SelectionIdentity::site(inst, &cport.name, &sk),
                        });
                }
            }

            let port_detail = if parent_net.is_empty() {
                format!(
                    "Child port `{inst}.{}` (unconnected, status: {obligation_status}).",
                    cport.name
                )
            } else {
                format!(
                    "Child port `{inst}.{}` -> parent net `{parent_net}` (status: {obligation_status}).",
                    cport.name
                )
            };
            ports.push(ChildPortItem {
                child_port: cport.name.clone(),
                parent_net,
                parent_net_index,
                group: cport.group.clone(),
                can_leave_open: cport.can_leave_open,
                single_unnamed_site: cport.single_unnamed_site,
                selection_key: SelectionIdentity::port(inst, &cport.name),
                obligation_status: obligation_status.clone(),
                sites,
                policy_rows,
                inspector: InspectorFields {
                    rule: "child_port".to_owned(),
                    source: String::new(),
                    owner: inst.clone(),
                    units: String::new(),
                    status: obligation_status,
                    detail: port_detail,
                },
            });
        }

        // Ordered child port groups (invariant under reflection/rotation).
        let mut port_groups: Vec<InterfacePortGroupItem> =
            Vec::with_capacity(child_iface.port_groups.len());
        for pg in &child_iface.port_groups {
            let mut indices = Vec::with_capacity(pg.ports.len());
            let mut missing_feeds = Vec::new();
            for pname in &pg.ports {
                if let Some(&idx) = port_index_by_name.get(pname.as_str()) {
                    indices.push(idx);
                }
                if let Some(mf) = port_missing_feeds.get(pname.as_str()) {
                    missing_feeds.extend(mf.iter().cloned());
                }
            }
            let has_warning = !missing_feeds.is_empty()
                || indices.iter().any(|&i| {
                    ports
                        .get(i)
                        .is_some_and(|p| p.obligation_status == "violated")
                });
            port_groups.push(InterfacePortGroupItem {
                name: pg.name.clone(),
                port_indices: indices,
                port_names: pg.ports.clone(),
                selection_key: SelectionIdentity::port_group(inst, &pg.name),
                has_warning,
                missing_feeds,
            });
        }

        let has_warning = ports.iter().any(|p| p.obligation_status == "violated")
            || !detail_indicators.is_empty();
        let child_status = if ports.iter().any(|p| p.obligation_status == "violated") {
            "violated".to_owned()
        } else if report.is_some_and(|r| r.checked) {
            "satisfied_locally".to_owned()
        } else {
            "unchecked".to_owned()
        };

        out.push(ChildBoundaryScene {
            instance: inst.clone(),
            row: rc.row.clone(),
            target_label: target_label.clone(),
            top_cell: top_cell.clone(),
            x: xf.x,
            y: xf.y,
            rotation: xf.rotation.rem_euclid(360),
            mirror: xf.mirror,
            local_origin_p,
            l_outline,
            p_outline,
            selection_key: SelectionIdentity::new(inst, "instance", inst.clone()),
            abutting_edges,
            landmarks,
            port_groups,
            ports,
            continued_routes,
            detail_indicators,
            has_warning,
            inspector: InspectorFields {
                rule: "child_boundary".to_owned(),
                source: String::new(),
                owner: inst.clone(),
                units: "nm".to_owned(),
                status: child_status,
                detail: format!(
                    "Placed child `{inst}` ({}) at ({}, {}) nm, rot={}°, mirror={}.",
                    if !top_cell.is_empty() {
                        top_cell.as_str()
                    } else if !target_label.is_empty() {
                        target_label.as_str()
                    } else {
                        inst.as_str()
                    },
                    xf.x,
                    xf.y,
                    xf.rotation.rem_euclid(360),
                    xf.mirror
                ),
            },
        });
    }
    out
}

// =============================================================================
// Internal Helpers
// =============================================================================

fn index_row_cells(rows: &Rows) -> BTreeMap<&str, (String, [i64; 4])> {
    let mut map = BTreeMap::new();
    for obj in &rows.objects {
        for rc in &obj.cells {
            if !rc.instance.is_empty()
                && let Some(r) = rc.rect.as_option()
            {
                map.insert(
                    rc.instance.as_str(),
                    (obj.row.clone(), [r.x0, r.y0, r.x1, r.y1]),
                );
            }
        }
    }
    map
}

fn resolve_child_interface<'a>(
    child_interfaces: &'a BTreeMap<String, PhysicalInterface>,
    inst_name: &str,
    binding: Option<&physical_interface_rust_proto::ledare::PlacedInstanceBinding>,
    geom_pl: Option<&cell_rust_proto::ledare::Placement>,
    circuit_inst: Option<&circuit_rust_proto::ledare::Instance>,
) -> Option<&'a PhysicalInterface> {
    // The binding states which child the instance is, and the build keys the
    // interfaces by child field: that comes before the instance's own name,
    // which another child's field may share.
    let bound = |key: &str| {
        if key.is_empty() {
            None
        } else {
            child_interfaces.get(key)
        }
    };
    if let Some(b) = binding
        && let Some(ci) = bound(&b.child_field).or_else(|| bound(&b.child_target_label))
    {
        return Some(ci);
    }
    if let Some(ci) = child_interfaces.get(inst_name) {
        return Some(ci);
    }
    if let Some(b) = binding
        && let Some(ci) = bound(&b.child_top_cell)
    {
        return Some(ci);
    }
    if let Some(pl) = geom_pl
        && !pl.cell.is_empty()
        && let Some(ci) = child_interfaces.get(pl.cell.as_str())
    {
        return Some(ci);
    }
    if let Some(ci_mod) = circuit_inst
        && !ci_mod.module.is_empty()
        && let Some(ci) = child_interfaces.get(ci_mod.module.as_str())
    {
        return Some(ci);
    }
    // Match by identity.top_cell or identity.target_label when unique.
    let cell_name = binding
        .map(|b| b.child_top_cell.as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| geom_pl.map(|p| p.cell.as_str()).filter(|s| !s.is_empty()))
        .or_else(|| {
            circuit_inst
                .map(|i| i.module.as_str())
                .filter(|s| !s.is_empty())
        });
    if let Some(cname) = cell_name {
        let matched: Vec<&PhysicalInterface> = child_interfaces
            .values()
            .filter(|ci| {
                ci.identity
                    .as_option()
                    .is_some_and(|id| id.top_cell == cname || id.target_label == cname)
            })
            .collect();
        if matched.len() == 1 {
            return Some(matched[0]);
        }
    }
    None
}

fn align_xf_to_box(
    xf: CellTransform,
    raw_outline: [i64; 4],
    target_box: Option<[i64; 4]>,
) -> CellTransform {
    let Some(tb) = target_box else {
        return xf;
    };
    let cur = xf.rect_i64(raw_outline);
    let dx = tb[0] - cur[0];
    let dy = tb[1] - cur[1];
    // Preserve exact placement when sizes match; only apply row offset shift
    // when the transformed box matches target_box dimensions.
    if (cur[2] - cur[0]) == (tb[2] - tb[0]) && (cur[3] - cur[1]) == (tb[3] - tb[1]) {
        CellTransform::new(xf.x + dx, xf.y + dy, xf.rotation, xf.mirror)
    } else {
        xf
    }
}

fn match_site_contacts(
    inst_name: &str,
    port: &InterfacePort,
    site: &Site,
    t_rects: &[[i64; 4]],
    contacts: &[placed_rust_proto::ledare::rows::Contact],
    parent_net: Option<&str>,
) -> Vec<String> {
    let mut matched = Vec::new();
    for c in contacts {
        let same_inst_port = c.device == inst_name && c.terminal == port.name;
        let same_site = same_inst_port
            && (c.site_key == site.key
                || (port.single_unnamed_site && c.site_key.is_empty())
                || (site.key.is_empty() && c.site_key.is_empty()));
        if same_site {
            matched.push(c.name.clone());
            continue;
        }
        // Fallback for contacts carrying legacy `<row>.<inst>.<port>` naming
        // without `site_key`: match by exact geometric overlap on the site's layer.
        if (same_inst_port || c.name.contains(&format!(".{inst_name}.{}", port.name)))
            && c.site_key.is_empty()
            && let Some(sh) = c.shape.as_option()
            && sh.layer == site.layer
            && parent_net.is_none_or(|pn| sh.net == pn)
            && let Some(r) = sh.rect.as_option()
        {
            let cr = [r.x0, r.y0, r.x1, r.y1];
            if t_rects.iter().any(|&sr| rects_overlap_i64(sr, cr)) {
                matched.push(c.name.clone());
            }
        }
    }
    matched
}

fn collect_promised_axes(
    expanded: &Expanded,
    rows: &Rows,
    declarations: Option<&Declarations>,
) -> Vec<PromisedAxisCoincidence> {
    let mut out = Vec::new();

    // 1. `Expanded.authored_interface.line_positions`: two lines promised at the same
    //    `(axis, at_nm)` or a child landmark promised at the parent's mirror axis.
    if let Some(ai) = expanded.authored_interface.as_option() {
        let mut by_axis_coord: BTreeMap<(i32, i64), Vec<(String, String)>> = BTreeMap::new();
        for la in &ai.line_positions {
            let axis = la.axis.as_known().unwrap_or(Axis::AXIS_UNSPECIFIED);
            if axis == Axis::AXIS_UNSPECIFIED {
                continue;
            }
            if let Some(line) = la.line.as_option()
                && let Some(key) = authored_line_key(line)
            {
                by_axis_coord
                    .entry((axis as i32, la.at_nm))
                    .or_default()
                    .push((key, la.label.clone()));
            }
        }
        for ((axis_i32, at_nm), items) in by_axis_coord {
            let axis_str = if axis_i32 == Axis::AXIS_VERTICAL as i32 {
                "vertical"
            } else if axis_i32 == Axis::AXIS_HORIZONTAL as i32 {
                "horizontal"
            } else {
                continue;
            };
            for pair in items.windows(2) {
                if pair[0].0 != pair[1].0 {
                    out.push(PromisedAxisCoincidence {
                        axis: axis_str,
                        first: pair[0].0.clone(),
                        second: pair[1].0.clone(),
                        reason: format!(
                            "parent line_at at {at_nm} nm ({} == {})",
                            pair[0].1, pair[1].1
                        ),
                    });
                }
            }
        }
    }

    // 2. `Declarations.align_links` referencing child landmarks or sites.
    if let Some(decl) = declarations {
        for link in &decl.align_links {
            if let (Some(a), Some(b)) = (
                link.anchor.as_option().and_then(align_anchor_key),
                link.ref_anchor.as_option().and_then(align_anchor_key),
            ) && a != b
            {
                out.push(PromisedAxisCoincidence {
                    axis: "horizontal",
                    first: a.clone(),
                    second: b.clone(),
                    reason: format!("frame align_link ({a} == {b})"),
                });
            }
        }
        // 3. `Declarations.meets` & `Declarations.line_ups` pairing single child sites.
        for m in &decl.meets {
            if let (Some(ka), Some(kb)) = (
                m.a.as_option()
                    .and_then(|ps| single_pinset_site_key(ps, rows)),
                m.b.as_option()
                    .and_then(|ps| single_pinset_site_key(ps, rows)),
            ) && ka != kb
            {
                out.push(PromisedAxisCoincidence {
                    axis: "vertical",
                    first: ka.clone(),
                    second: kb.clone(),
                    reason: format!("parent meet ({ka} == {kb})"),
                });
            }
        }
        for lu in &decl.line_ups {
            if let (Some(ka), Some(kb)) = (
                lu.a.as_option()
                    .and_then(|ps| single_pinset_site_key(ps, rows)),
                lu.b.as_option()
                    .and_then(|ps| single_pinset_site_key(ps, rows)),
            ) && ka != kb
            {
                out.push(PromisedAxisCoincidence {
                    axis: "vertical",
                    first: ka.clone(),
                    second: kb.clone(),
                    reason: format!("parent line_up ({ka} == {kb})"),
                });
            }
        }
    }

    out
}

fn authored_line_key(line: &AuthoredLine) -> Option<String> {
    match &line.kind {
        Some(authored_line::Kind::Mirror(_)) => Some("parent:axis".to_owned()),
        Some(authored_line::Kind::Single(src)) => authored_source_key(src),
        _ => None,
    }
}

fn authored_source_key(src: &AuthoredLineSource) -> Option<String> {
    match &src.kind {
        Some(authored_line_source::Kind::ChildLandmark(cl)) => {
            Some(format!("child.{}:lm:{}", cl.instance, cl.landmark))
        }
        Some(authored_line_source::Kind::ChildSite(cs)) => Some(format!(
            "child.{}:site:{}:{}",
            cs.instance, cs.child_port, cs.child_site_key
        )),
        _ => None,
    }
}

fn align_anchor_key(anchor: &AlignAnchor) -> Option<String> {
    match anchor.kind.as_known() {
        Some(align_anchor::Kind::LANDMARK) if !anchor.instance.is_empty() => {
            Some(format!("child.{}:lm:{}", anchor.instance, anchor.landmark))
        }
        Some(align_anchor::Kind::SITE) if !anchor.instance.is_empty() => Some(format!(
            "child.{}:site:{}:{}",
            anchor.instance, anchor.port, anchor.site
        )),
        _ => None,
    }
}

fn single_pinset_site_key(
    ps: &placement_rust_proto::ledare::rows::PinSet,
    rows: &Rows,
) -> Option<String> {
    if let Some(placement_rust_proto::ledare::rows::pin_set::Filter::Only(list)) = &ps.filter
        && list.pins.len() == 1
    {
        let p = &list.pins[0];
        if !p.device.is_empty() && !p.terminal.is_empty() {
            return Some(format!("child.{}:site:{}:{}", p.device, p.terminal, p.site));
        }
    }
    // Single-contact match in `ps.row` on `ps.net`.
    if let Some(row) = rows.rows.iter().find(|r| r.name == ps.row) {
        let matching: Vec<_> = row
            .contacts
            .iter()
            .filter(|c| {
                !c.device.is_empty()
                    && !c.terminal.is_empty()
                    && c.shape.as_option().is_some_and(|s| s.net == ps.net)
            })
            .collect();
        if matching.len() == 1 {
            let c = matching[0];
            return Some(format!(
                "child.{}:site:{}:{}",
                c.device, c.terminal, c.site_key
            ));
        }
    }
    None
}

struct ParentShapeInfo<'a> {
    layer: &'a str,
    net: &'a str,
    rect: [i64; 4],
    is_via_cut: bool,
    is_via_pad: bool,
    owner: &'a str,
}

type PhysicalShapeKey<'a> = (u32, &'a str, &'a str, [i64; 4]);

fn collect_parent_shapes<'a>(
    drawn: Option<&'a Drawn>,
    bindings: Option<&'a DrawingBindings>,
) -> Vec<ParentShapeInfo<'a>> {
    let mut out = Vec::new();
    let has_binding_shapes = bindings
        .is_some_and(|db| !db.layer_ownership.is_empty() || !db.run_contributions.is_empty());
    if let Some(db) = bindings {
        // Deduplicate by physical shape identity across `run_contributions` and
        // `layer_ownership`, excluding finishing additions and shapes whose only
        // contribution is a forwarded child site copy.
        let mut excluded_finishing: BTreeSet<PhysicalShapeKey<'a>> = BTreeSet::new();
        for fp in &db.finishing_provenance {
            if let Some(r) = fp.rect.as_option() {
                excluded_finishing.insert((
                    fp.shape_index,
                    fp.layer.as_str(),
                    fp.net.as_str(),
                    [r.x0, r.y0, r.x1, r.y1],
                ));
            }
        }

        let mut forwarded_copy_keys: BTreeSet<PhysicalShapeKey<'a>> = BTreeSet::new();
        let mut real_contrib_keys: BTreeSet<PhysicalShapeKey<'a>> = BTreeSet::new();
        for rc in &db.run_contributions {
            let Some(r) = rc.rect.as_option() else {
                continue;
            };
            let key: PhysicalShapeKey<'a> = (
                rc.shape_index,
                rc.layer.as_str(),
                rc.net.as_str(),
                [r.x0, r.y0, r.x1, r.y1],
            );
            match rc.kind.as_known() {
                Some(ContributionKind::CONTRIBUTION_FORWARDED_COPY) => {
                    forwarded_copy_keys.insert(key);
                }
                Some(
                    ContributionKind::CONTRIBUTION_RELAXED_STRIP
                    | ContributionKind::CONTRIBUTION_END_PAD
                    | ContributionKind::CONTRIBUTION_NOTCH_FILL,
                ) => {
                    excluded_finishing.insert(key);
                }
                Some(
                    ContributionKind::CONTRIBUTION_WIRE
                    | ContributionKind::CONTRIBUTION_VIA_PAD
                    | ContributionKind::CONTRIBUTION_VIA_CUT
                    | ContributionKind::CONTRIBUTION_TERMINAL,
                )
                | None
                | Some(ContributionKind::CONTRIBUTION_KIND_UNSPECIFIED) => {
                    real_contrib_keys.insert(key);
                }
            }
        }
        let pure_forwarded_keys: BTreeSet<PhysicalShapeKey<'a>> = forwarded_copy_keys
            .difference(&real_contrib_keys)
            .copied()
            .collect();

        let mut ownership_by_key: BTreeMap<PhysicalShapeKey<'a>, &'a LayerOwnership> =
            BTreeMap::new();
        for lo in &db.layer_ownership {
            if let Some(r) = lo.rect.as_option() {
                let key: PhysicalShapeKey<'a> = (
                    lo.shape_index,
                    lo.layer.as_str(),
                    lo.net.as_str(),
                    [r.x0, r.y0, r.x1, r.y1],
                );
                ownership_by_key.entry(key).or_insert(lo);
            }
        }

        let mut seen_keys: BTreeSet<PhysicalShapeKey<'a>> = BTreeSet::new();
        for rc in &db.run_contributions {
            let Some(r) = rc.rect.as_option() else {
                continue;
            };
            let kind = rc.kind.as_known();
            if matches!(
                kind,
                Some(
                    ContributionKind::CONTRIBUTION_FORWARDED_COPY
                        | ContributionKind::CONTRIBUTION_RELAXED_STRIP
                        | ContributionKind::CONTRIBUTION_END_PAD
                        | ContributionKind::CONTRIBUTION_NOTCH_FILL
                )
            ) {
                continue;
            }
            let rect = [r.x0, r.y0, r.x1, r.y1];
            let key: PhysicalShapeKey<'a> =
                (rc.shape_index, rc.layer.as_str(), rc.net.as_str(), rect);
            if excluded_finishing.contains(&key)
                || pure_forwarded_keys.contains(&key)
                || !seen_keys.insert(key)
            {
                continue;
            }
            let lo = ownership_by_key.get(&key).copied();
            let is_cut = kind == Some(ContributionKind::CONTRIBUTION_VIA_CUT)
                || lo.is_some_and(|l| l.is_via_cut)
                || is_cut_layer(&rc.layer);
            let is_pad = !is_cut
                && (kind == Some(ContributionKind::CONTRIBUTION_VIA_PAD)
                    || lo.is_some_and(|l| l.is_via_pad));
            let owner = if !rc.run_id.is_empty() {
                rc.run_id.as_str()
            } else {
                lo.map(|l| l.owner_id.as_str()).unwrap_or("")
            };
            out.push(ParentShapeInfo {
                layer: rc.layer.as_str(),
                net: rc.net.as_str(),
                rect,
                is_via_cut: is_cut,
                is_via_pad: is_pad,
                owner,
            });
        }

        for lo in &db.layer_ownership {
            let Some(r) = lo.rect.as_option() else {
                continue;
            };
            let rect = [r.x0, r.y0, r.x1, r.y1];
            let key: PhysicalShapeKey<'a> =
                (lo.shape_index, lo.layer.as_str(), lo.net.as_str(), rect);
            if excluded_finishing.contains(&key)
                || pure_forwarded_keys.contains(&key)
                || !seen_keys.insert(key)
            {
                continue;
            }
            // When `run_contributions` was omitted in synthetic bindings, still
            // avoid treating a pure forwarded copy in `layer_ownership` as a
            // parent wire attachment.
            if db.run_contributions.is_empty()
                && !lo.is_via_cut
                && !lo.is_via_pad
                && db.forwarded_copies.iter().any(|fc| {
                    fc.layer == lo.layer
                        && fc
                            .rect
                            .as_option()
                            .is_some_and(|fr| [fr.x0, fr.y0, fr.x1, fr.y1] == rect)
                        && (fc.parent_port == lo.net || fc.child_port == lo.net)
                })
            {
                continue;
            }
            let is_cut = lo.is_via_cut || is_cut_layer(&lo.layer);
            out.push(ParentShapeInfo {
                layer: lo.layer.as_str(),
                net: lo.net.as_str(),
                rect,
                is_via_cut: is_cut,
                is_via_pad: !is_cut && lo.is_via_pad,
                owner: lo.owner_id.as_str(),
            });
        }
    }
    if !has_binding_shapes && let Some(d) = drawn {
        for owned in &d.shapes {
            if let Some(sh) = owned.shape.as_option()
                && let Some(r) = sh.rect.as_option()
            {
                let is_cut = is_cut_layer(&sh.layer);
                let is_pad = !is_cut && owned.owner.contains('@');
                out.push(ParentShapeInfo {
                    layer: sh.layer.as_str(),
                    net: sh.net.as_str(),
                    rect: [r.x0, r.y0, r.x1, r.y1],
                    is_via_cut: is_cut,
                    is_via_pad: is_pad,
                    owner: owned.owner.as_str(),
                });
            }
        }
    }
    out
}

fn format_child_site_branch(inst: &str, child_port: &str, site_key: &str) -> String {
    if site_key.is_empty() {
        format!("{inst}.{child_port}")
    } else {
        format!("{inst}.{child_port}:{site_key}")
    }
}

fn branch_matches_child_port(branch: &str, inst: &str, child_port: &str) -> bool {
    let prefix = format!("{inst}.{child_port}");
    branch == prefix
        || branch
            .strip_prefix(&prefix)
            .is_some_and(|rest| rest.starts_with(':'))
}

fn entry_violates_child_site(
    entry: &InterfaceCheckEntry,
    inst: &str,
    child_port: &str,
    site: &Site,
    single_unnamed_site: bool,
    has_attachments: bool,
) -> bool {
    if entry.status.as_known() != Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED) {
        return false;
    }
    let site_branch = format_child_site_branch(inst, child_port, &site.key);
    let ce = entry.counterexample.as_option();
    if entry.occurrence_path == inst {
        if !entry.site_key.is_empty() {
            return entry.site_key == site.key;
        }
        if let Some(c) = ce
            && !c.unfed_branches.is_empty()
        {
            return c.unfed_branches.iter().any(|b| b == &site_branch);
        }
        if entry.key == format!("external_wiring:open_pin:{inst}:{child_port}") {
            return !site.optional_site;
        }
        return single_unnamed_site || (!site.optional_site && !has_attachments);
    }
    if entry.occurrence_path.is_empty() {
        if let Some(c) = ce
            && !c.unfed_branches.is_empty()
        {
            return c.unfed_branches.iter().any(|b| b == &site_branch);
        }
        if !entry.site_key.is_empty() {
            return false;
        }
        return !site.optional_site && (single_unnamed_site || !has_attachments);
    }
    false
}

/// Whether `entry.port` names a net of the parent, not a port of the child
/// at `entry.occurrence_path`: the wiring check's entries of a net
/// (`external_wiring:net:<net>`, `:internal:<net>`) and of one internal
/// choice on it (`:coverage:<net>:<i>`, `:internal_choice:<net>:<i>`), whose
/// occurrence is the choice's child. Its other entries at a child
/// (`:open_pin:`, `:via_landing:`) name the child's own port.
fn entry_port_is_parent_net(entry: &InterfaceCheckEntry) -> bool {
    [
        "external_wiring:net:",
        "external_wiring:internal:",
        "external_wiring:coverage:",
        "external_wiring:internal_choice:",
    ]
    .iter()
    .any(|prefix| entry.key.starts_with(prefix))
}

/// Whether `entry`, of one internal choice at child `inst` on a net, is of
/// the child's port `child_port`: by the choice's declaration
/// (`<inst>.<port> <requirement>`), else by the branches that it leaves
/// unfed, else, with neither, by the net alone.
fn choice_entry_is_of_child_port(
    entry: &InterfaceCheckEntry,
    inst: &str,
    child_port: &str,
) -> bool {
    if !entry.required_declaration.is_empty() {
        return entry
            .required_declaration
            .strip_prefix(&format!("{inst}.{child_port}"))
            .is_some_and(|rest| rest.starts_with(' '));
    }
    entry
        .counterexample
        .as_option()
        .filter(|ce| !ce.unfed_branches.is_empty())
        .is_none_or(|ce| {
            ce.unfed_branches
                .iter()
                .any(|b| branch_matches_child_port(b, inst, child_port))
        })
}

/// The report's entries that bear on child `inst`'s port `child_port`, which
/// the parent binds to `parent_net`.
///
/// An entry that names a net of the parent ([`entry_port_is_parent_net`]) is
/// the port's by the net that the port is bound to, never by the port's own
/// name: a child's port may carry the name of another of the parent's nets
/// (`parent outp -> XC.outn`).
fn collect_child_port_report_entries<'a>(
    entries: &'a [InterfaceCheckEntry],
    inst: &str,
    child_port: &str,
    parent_net: &str,
) -> Vec<&'a InterfaceCheckEntry> {
    let open_key = format!("external_wiring:open_pin:{inst}:{child_port}");
    entries
        .iter()
        .filter(|e| {
            if e.key == open_key {
                return true;
            }
            if !entry_port_is_parent_net(e) {
                return e.occurrence_path == inst && e.port == child_port;
            }
            if parent_net.is_empty() || e.port != parent_net {
                return false;
            }
            if e.occurrence_path == inst {
                return choice_entry_is_of_child_port(e, inst, child_port);
            }
            if e.occurrence_path.is_empty()
                && !e.key.starts_with("external_wiring:internal_choice:")
            {
                if e.status.as_known()
                    == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
                    && let Some(ce) = e.counterexample.as_option()
                    && !ce.unfed_branches.is_empty()
                {
                    return ce
                        .unfed_branches
                        .iter()
                        .any(|b| branch_matches_child_port(b, inst, child_port));
                }
                return true;
            }
            false
        })
        .collect()
}

fn build_child_policy_rows(
    inst: &str,
    cport: &InterfacePort,
    parent_net: &str,
    reqs: &[&Requirement],
    occ_entries: &[&InterfaceCheckEntry],
    report_checked: bool,
) -> Vec<FeedPolicyRow> {
    let required_site_keys: BTreeSet<&str> = cport
        .sites
        .iter()
        .filter(|s| !s.optional_site)
        .map(|s| s.key.as_str())
        .collect();
    let mut rows = Vec::new();

    type ChildRowStatus = (
        String,
        Vec<String>,
        Vec<Vec<String>>,
        Vec<AttachmentEventItem>,
        Option<super::interface::CounterexampleItem>,
        Vec<super::interface::InterfaceDiagnosticItem>,
    );

    // Helper computing parent-context status for one requirement row.
    let eval_status = |site_keys: &[String]| -> ChildRowStatus {
        let mut covering = Vec::new();
        let mut paths = Vec::new();
        let mut attachments = Vec::new();
        let mut ce = None;
        let mut diags = Vec::new();
        let key_set: BTreeSet<&str> = site_keys.iter().map(String::as_str).collect();
        let row_branches: BTreeSet<String> = site_keys
            .iter()
            .map(|k| format_child_site_branch(inst, &cport.name, k))
            .collect();
        let mut best_status: Option<InterfaceCheckStatus> = None;

        for e in occ_entries {
            let matches_site = if !e.site_key.is_empty() {
                e.occurrence_path == inst && key_set.contains(e.site_key.as_str())
            } else if let Some(c) = e.counterexample.as_option()
                && !c.unfed_branches.is_empty()
            {
                c.unfed_branches.iter().any(|b| row_branches.contains(b))
            } else {
                true
            };
            if !matches_site {
                continue;
            }
            if let Some(st) = e.status.as_known() {
                best_status = Some(match (best_status, st) {
                    (Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED), _)
                    | (_, InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED) => {
                        InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED
                    }
                    (_, InterfaceCheckStatus::INTERFACE_CHECK_STATUS_DELIBERATELY_UNUSED) => {
                        InterfaceCheckStatus::INTERFACE_CHECK_STATUS_DELIBERATELY_UNUSED
                    }
                    (None, other) => other,
                    (Some(prev), _) => prev,
                });
            }
            for c in &e.covering_requirements {
                if !covering.contains(c) {
                    covering.push(c.clone());
                }
            }
            for cp in &e.component_paths {
                if !paths.contains(&cp.nodes) {
                    paths.push(cp.nodes.clone());
                }
            }
            for ev in &e.attachment_events {
                if ev.instance == inst
                    && ev.port == cport.name
                    && (key_set.is_empty() || key_set.contains(ev.site_key.as_str()))
                {
                    let item = convert_attachment(ev);
                    if !attachments.contains(&item) {
                        attachments.push(item);
                    }
                }
            }
            if let Some(c) = e.counterexample.as_option() {
                merge_counterexamples(&mut ce, c);
            }
            diags.extend(convert_diagnostics(e));
        }

        let status = match best_status {
            Some(st) => status_name(Some(st)),
            None if report_checked => "satisfied_locally".to_owned(),
            None => "unchecked".to_owned(),
        };
        (status, covering, paths, attachments, ce, diags)
    };

    if reqs.is_empty() {
        let active: Vec<&Site> = cport.sites.iter().filter(|s| !s.optional_site).collect();
        if active.len() == 1 {
            let site_keys = vec![active[0].key.clone()];
            let (status, covering, paths, attachments, ce, diags) = eval_status(&site_keys);
            let label = if active[0].key.is_empty() {
                "sole site".to_owned()
            } else {
                format!("sole site {}", active[0].key)
            };
            rows.push(FeedPolicyRow {
                selection_key: SelectionIdentity::requirement(
                    inst,
                    &cport.name,
                    "implicit_sole",
                    &site_keys,
                    None,
                ),
                form: "implicit_sole".to_owned(),
                label,
                requirement_kind_note: "authored physical requirement".to_owned(),
                site_keys,
                origin_kind: "child".to_owned(),
                origin_instance: inst.to_owned(),
                origin_port: cport.name.clone(),
                status: status.clone(),
                open_to_parent: false,
                covering_requirements: covering,
                component_paths: paths,
                attachments,
                counterexample: ce,
                inspector: InspectorFields {
                    rule: "connect".to_owned(),
                    source: diags
                        .first()
                        .map(|d| d.declaring_location.clone())
                        .unwrap_or_default(),
                    owner: inst.to_owned(),
                    units: String::new(),
                    status: status.clone(),
                    detail: diags.first().map(|d| d.message.clone()).unwrap_or_else(|| {
                        format!(
                            "Child obligation `{inst}.{}` (parent net `{parent_net}`): {status}.",
                            cport.name
                        )
                    }),
                },
            });
        }
        return rows;
    }

    for req in reqs {
        match &req.kind {
            Some(requirement::Kind::Connect(c)) => {
                let authored_keys = c.site_keys.clone();
                let (canonical_form, display_form, label) = match c.form.as_known() {
                    Some(ConnectForm::CONNECT_FORM_ANY_OF) => (
                        "any_of",
                        "any_of",
                        format!("one of {}", authored_keys.join(", ")),
                    ),
                    Some(ConnectForm::CONNECT_FORM_ALL_OF) => {
                        let key_set: BTreeSet<&str> =
                            authored_keys.iter().map(String::as_str).collect();
                        if !required_site_keys.is_empty() && key_set == required_site_keys {
                            (
                                "all_of",
                                "all_sites",
                                format!("all sites ({})", authored_keys.join(", ")),
                            )
                        } else {
                            (
                                "all_of",
                                "all_of",
                                format!("all of {}", authored_keys.join(", ")),
                            )
                        }
                    }
                    _ => ("unspecified", "unspecified", authored_keys.join(", ")),
                };
                let (status, covering, paths, attachments, ce, diags) = eval_status(&authored_keys);
                rows.push(FeedPolicyRow {
                    selection_key: SelectionIdentity::requirement(
                        inst,
                        &cport.name,
                        canonical_form,
                        &authored_keys,
                        None,
                    ),
                    form: display_form.to_owned(),
                    label: label.clone(),
                    requirement_kind_note: "authored physical requirement".to_owned(),
                    site_keys: authored_keys,
                    origin_kind: "child".to_owned(),
                    origin_instance: inst.to_owned(),
                    origin_port: cport.name.clone(),
                    status: status.clone(),
                    open_to_parent: false,
                    covering_requirements: covering,
                    component_paths: paths,
                    attachments,
                    counterexample: ce,
                    inspector: InspectorFields {
                        rule: "connect".to_owned(),
                        source: diags
                            .first()
                            .map(|d| d.declaring_location.clone())
                            .unwrap_or_default(),
                        owner: inst.to_owned(),
                        units: String::new(),
                        status: status.clone(),
                        detail: diags.first().map(|d| d.message.clone()).unwrap_or_else(|| {
                            format!(
                                "Child obligation `{inst}.{}` `{label}` (parent net `{parent_net}`): {status}.",
                                cport.name
                            )
                        }),
                    },
                });
            }
            Some(requirement::Kind::WholeForward(wf)) => {
                let authored_keys = wf.site_keys.clone();
                let (status, covering, paths, attachments, ce, diags) = eval_status(&authored_keys);
                let label = format!("whole forward from {}.{}", wf.instance, wf.child_port);
                rows.push(FeedPolicyRow {
                    selection_key: SelectionIdentity::requirement(
                        inst,
                        &cport.name,
                        "whole_forward",
                        &authored_keys,
                        Some((&wf.instance, &wf.child_port)),
                    ),
                    form: "whole_forward".to_owned(),
                    label: label.clone(),
                    requirement_kind_note: "authored physical requirement".to_owned(),
                    site_keys: authored_keys,
                    origin_kind: "child".to_owned(),
                    origin_instance: wf.instance.clone(),
                    origin_port: wf.child_port.clone(),
                    status: status.clone(),
                    open_to_parent: false,
                    covering_requirements: covering,
                    component_paths: paths,
                    attachments,
                    counterexample: ce,
                    inspector: InspectorFields {
                        rule: "whole_forward".to_owned(),
                        source: diags
                            .first()
                            .map(|d| d.declaring_location.clone())
                            .unwrap_or_default(),
                        owner: inst.to_owned(),
                        units: String::new(),
                        status: status.clone(),
                        detail: diags.first().map(|d| d.message.clone()).unwrap_or_else(|| {
                            format!(
                                "Child whole-forward obligation `{inst}.{}` (`{label}`): {status}.",
                                cport.name
                            )
                        }),
                    },
                });
            }
            None => {}
        }
    }
    rows
}

fn derive_child_obligation_status(
    rows: &[FeedPolicyRow],
    occ_entries: &[&InterfaceCheckEntry],
    report_checked: bool,
) -> String {
    if rows.iter().any(|r| r.status == "violated")
        || occ_entries.iter().any(|e| {
            e.status.as_known() == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
        })
    {
        return "violated".to_owned();
    }
    if occ_entries.iter().any(|e| {
        e.status.as_known()
            == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_DELIBERATELY_UNUSED)
    }) {
        return "deliberately_unused".to_owned();
    }
    if rows
        .iter()
        .any(|r| r.status == "covered_by_public_requirement")
        || occ_entries.iter().any(|e| {
            e.status.as_known()
                == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT)
        })
    {
        return "covered_by_public_requirement".to_owned();
    }
    if rows.iter().any(|r| r.status == "satisfied_locally")
        || occ_entries.iter().any(|e| {
            e.status.as_known()
                == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY)
        })
    {
        return "satisfied_locally".to_owned();
    }
    if report_checked {
        "satisfied_locally".to_owned()
    } else {
        "unchecked".to_owned()
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_site_attachments(
    inst: &str,
    child_port: &str,
    site: &Site,
    parent_net: &str,
    t_rects: &[[i64; 4]],
    p_bounds: Option<[f64; 4]>,
    l_box: [f64; 4],
    l_anchor: [f64; 2],
    matched_contacts: &[String],
    graph: &Graph,
    logical: &LogicalLayout,
    prop_points: &BTreeMap<String, (f64, f64)>,
    occ_entries: &[&InterfaceCheckEntry],
    report_checked: bool,
    parent_shapes: &[ParentShapeInfo<'_>],
    pdk_layers: Option<&PdkLayers>,
) -> Vec<ChildSiteAttachment> {
    let mut out: Vec<ChildSiteAttachment> = Vec::new();
    let mut pad_rects_all: Vec<[f64; 4]> = Vec::new();
    // Only the cuts that land on the site's own layer attach to it: a `via1`
    // cut under an `m3` site joins `m1` to `m2`, whatever it overlaps.
    let mut cuts_all: Vec<([f64; 4], &str)> = Vec::new();

    if !parent_net.is_empty() {
        for sh in parent_shapes {
            if sh.net != parent_net {
                continue;
            }
            if !t_rects.iter().any(|&sr| rects_overlap_i64(sr, sh.rect)) {
                continue;
            }
            if sh.is_via_cut {
                if cut_joins_layer(pdk_layers, sh.layer, &site.layer) {
                    cuts_all.push((rect_i64_to_f64(sh.rect), sh.layer));
                }
            } else if sh.is_via_pad && sh.layer == site.layer {
                pad_rects_all.push(rect_i64_to_f64(sh.rect));
            }
        }
    }

    // 1. Authoritative attachment events from InterfaceReport (deduplicated
    //    across multiple entries sharing the same net attachment list).
    let mut seen_events: BTreeSet<(&str, &str, [i64; 4], u32)> = BTreeSet::new();
    for e in occ_entries {
        for ev in &e.attachment_events {
            if ev.instance == inst && ev.port == child_port && ev.site_key == site.key {
                let rect_i = ev
                    .rect
                    .as_option()
                    .map(|r| [r.x0, r.y0, r.x1, r.y1])
                    .unwrap_or([0; 4]);
                if !seen_events.insert((
                    ev.layer.as_str(),
                    ev.parent_net.as_str(),
                    rect_i,
                    ev.cut_count,
                )) {
                    continue;
                }
                let p_rect = rect_i64_to_f64(rect_i);
                // The report's count is the checker's own: a same-layer
                // join or a mating seam has no cuts, and a landing has
                // exactly its via's cuts on this layer, however many others
                // overlap it. A via beside a join is its own event, so the
                // join takes neither its pads nor its cuts.
                let is_landing = ev.cut_count > 0;
                let matching_pads: Vec<[f64; 4]> = if is_landing {
                    pad_rects_all
                        .iter()
                        .copied()
                        .filter(|&pr| rects_overlap_f64_or_touch(pr, p_rect))
                        .collect()
                } else {
                    Vec::new()
                };
                let matching_cuts: Vec<([f64; 4], &str)> = if is_landing {
                    cuts_all
                        .iter()
                        .copied()
                        .filter(|&(cr, _)| rects_overlap_f64_or_touch(cr, p_rect))
                        .collect()
                } else {
                    Vec::new()
                };
                let kind = if is_landing { "via" } else { "wire_touch" };
                let l_point = attachment_logical_point(
                    p_rect,
                    t_rects,
                    p_bounds,
                    l_box,
                    l_anchor,
                    matched_contacts,
                    graph,
                    logical,
                    prop_points,
                );
                out.push(ChildSiteAttachment {
                    kind: kind.to_owned(),
                    layer: ev.layer.clone(),
                    parent_net: ev.parent_net.clone(),
                    p_rect,
                    l_point,
                    cut_count: ev.cut_count,
                    pad_rects: matching_pads,
                    cut_rects: matching_cuts.iter().map(|&(r, _)| r).collect(),
                    cut_layers: matching_cuts
                        .iter()
                        .map(|&(_, layer)| layer.to_owned())
                        .collect(),
                });
            }
        }
    }

    // 2. Fallback without a checked InterfaceReport (none, or an unchecked
    //    legacy or external-GDS projection): infer actual parent via pads/cuts
    //    or touching parent wires from Drawn / DrawingBindings. Under a checked
    //    report the checker's events are the site's attachments, and a site
    //    with none has none: a landing that the checker rejected (`via_landing`)
    //    still overlaps the site.
    if out.is_empty() && !report_checked && !parent_net.is_empty() {
        if !cuts_all.is_empty() || !pad_rects_all.is_empty() {
            let mut bbox = [
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            ];
            for r in pad_rects_all.iter().chain(cuts_all.iter().map(|(r, _)| r)) {
                bbox[0] = bbox[0].min(r[0]);
                bbox[1] = bbox[1].min(r[1]);
                bbox[2] = bbox[2].max(r[2]);
                bbox[3] = bbox[3].max(r[3]);
            }
            let l_point = attachment_logical_point(
                bbox,
                t_rects,
                p_bounds,
                l_box,
                l_anchor,
                matched_contacts,
                graph,
                logical,
                prop_points,
            );
            out.push(ChildSiteAttachment {
                kind: "via".to_owned(),
                layer: site.layer.clone(),
                parent_net: parent_net.to_owned(),
                p_rect: bbox,
                l_point,
                cut_count: cuts_all.len() as u32,
                pad_rects: pad_rects_all,
                cut_rects: cuts_all.iter().map(|&(r, _)| r).collect(),
                cut_layers: cuts_all
                    .iter()
                    .map(|&(_, layer)| layer.to_owned())
                    .collect(),
            });
        } else {
            for sh in parent_shapes {
                if sh.net == parent_net
                    && sh.layer == site.layer
                    && !sh.is_via_cut
                    && !sh.is_via_pad
                    && t_rects
                        .iter()
                        .any(|&sr| rects_touch_or_overlap_i64(sr, sh.rect))
                {
                    let p_rect = rect_i64_to_f64(sh.rect);
                    let l_point = attachment_logical_point(
                        p_rect,
                        t_rects,
                        p_bounds,
                        l_box,
                        l_anchor,
                        matched_contacts,
                        graph,
                        logical,
                        prop_points,
                    );
                    out.push(ChildSiteAttachment {
                        kind: "wire_touch".to_owned(),
                        layer: site.layer.clone(),
                        parent_net: parent_net.to_owned(),
                        p_rect,
                        l_point,
                        cut_count: 0,
                        pad_rects: Vec::new(),
                        cut_rects: Vec::new(),
                        cut_layers: Vec::new(),
                    });
                    break;
                }
            }
        }
    }

    out
}

#[allow(clippy::too_many_arguments)]
fn attachment_logical_point(
    p_rect: [f64; 4],
    t_rects: &[[i64; 4]],
    p_bounds: Option<[f64; 4]>,
    l_box: [f64; 4],
    l_anchor: [f64; 2],
    matched_contacts: &[String],
    graph: &Graph,
    logical: &LogicalLayout,
    prop_points: &BTreeMap<String, (f64, f64)>,
) -> [f64; 2] {
    let has_rect = p_rect[2] > p_rect[0] || p_rect[3] > p_rect[1];
    let p_mid = [(p_rect[0] + p_rect[2]) * 0.5, (p_rect[1] + p_rect[3]) * 0.5];

    // 1. Prefer the exact solved logical coordinate of a parent graph pin/via
    //    node matched to this site whose proportional point lands on `p_rect`.
    if !matched_contacts.is_empty() {
        let mut pin_node_names: BTreeSet<&str> = BTreeSet::new();
        for n in &graph.nodes {
            if let Some(node::Kind::Pin(pin)) = &n.kind
                && matched_contacts.iter().any(|c| c == &pin.source)
            {
                pin_node_names.insert(pin.name.as_str());
            }
        }
        let mut candidate_nodes: Vec<&str> = pin_node_names.iter().copied().collect();
        for n in &graph.nodes {
            if let Some(node::Kind::Via(v)) = &n.kind
                && v.at
                    .as_deref()
                    .is_some_and(|at| pin_node_names.contains(at))
            {
                candidate_nodes.push(v.name.as_str());
            }
        }

        let mut best: Option<(f64, f64, [f64; 2])> = None;
        for nname in candidate_nodes {
            let Some(&(lx, ly)) = logical.nodes.get(nname) else {
                continue;
            };
            if lx < l_box[0] - 1e-3
                || lx > l_box[2] + 1e-3
                || ly < l_box[1] - 1e-3
                || ly > l_box[3] + 1e-3
            {
                continue;
            }
            let (edge_dist, center_dist) =
                if has_rect && let Some(&(px, py)) = prop_points.get(nname) {
                    let dx = if px < p_rect[0] {
                        p_rect[0] - px
                    } else if px > p_rect[2] {
                        px - p_rect[2]
                    } else {
                        0.0
                    };
                    let dy = if py < p_rect[1] {
                        p_rect[1] - py
                    } else if py > p_rect[3] {
                        py - p_rect[3]
                    } else {
                        0.0
                    };
                    let ed = dx.hypot(dy);
                    let cd = (px - p_mid[0]).hypot(py - p_mid[1]);
                    (ed, cd)
                } else if !has_rect {
                    (0.0, 0.0)
                } else {
                    continue;
                };
            if edge_dist <= 1.0 {
                let pt = [lx.clamp(l_box[0], l_box[2]), ly.clamp(l_box[1], l_box[3])];
                let replace = best.is_none_or(|(bed, bcd, _)| {
                    edge_dist < bed - 1e-6 || ((edge_dist - bed).abs() <= 1e-6 && center_dist < bcd)
                });
                if replace {
                    best = Some((edge_dist, center_dist, pt));
                }
            }
        }
        if let Some((_, _, pt)) = best {
            return pt;
        }
    }

    // 2. Geometric fallback: intersect/touch `p_rect` with the site's physical
    //    metal slabs and map the contact midpoint proportionally into `l_box`.
    if has_rect && let Some(pb) = p_bounds {
        let mut ix0 = f64::INFINITY;
        let mut iy0 = f64::INFINITY;
        let mut ix1 = f64::NEG_INFINITY;
        let mut iy1 = f64::NEG_INFINITY;
        for &sr in t_rects {
            let srf = rect_i64_to_f64(sr);
            let ox0 = p_rect[0].max(srf[0]);
            let oy0 = p_rect[1].max(srf[1]);
            let ox1 = p_rect[2].min(srf[2]);
            let oy1 = p_rect[3].min(srf[3]);
            if ox0 <= ox1 && oy0 <= oy1 {
                ix0 = ix0.min(ox0);
                iy0 = iy0.min(oy0);
                ix1 = ix1.max(ox1);
                iy1 = iy1.max(oy1);
            }
        }
        let (mx, my) = if ix0.is_finite() && iy0.is_finite() {
            ((ix0 + ix1) * 0.5, (iy0 + iy1) * 0.5)
        } else {
            (p_mid[0].clamp(pb[0], pb[2]), p_mid[1].clamp(pb[1], pb[3]))
        };
        let lx = interp_in_span(mx, pb[0], pb[2], l_box[0], l_box[2]).clamp(l_box[0], l_box[2]);
        let ly = interp_in_span(my, pb[1], pb[3], l_box[1], l_box[3]).clamp(l_box[1], l_box[3]);
        return [lx, ly];
    }

    l_anchor
}

fn site_has_unoccupied_metal(t_rects: &[[i64; 4]], attachments: &[ChildSiteAttachment]) -> bool {
    let site_area: i128 = t_rects
        .iter()
        .map(|&[x0, y0, x1, y1]| i128::from((x1 - x0).max(0)) * i128::from((y1 - y0).max(0)))
        .sum();
    if site_area <= 0 {
        return false;
    }
    if attachments.is_empty() {
        return true;
    }
    let att_area: f64 = attachments
        .iter()
        .map(|a| ((a.p_rect[2] - a.p_rect[0]).max(0.0)) * ((a.p_rect[3] - a.p_rect[1]).max(0.0)))
        .sum();
    att_area < (site_area as f64) * 0.95
}

fn parent_uses_mating_end(
    p_seg: [f64; 4],
    out_dir: [i8; 2],
    layer: &str,
    parent_net: &str,
    parent_shapes: &[ParentShapeInfo<'_>],
) -> bool {
    if parent_net.is_empty() {
        return false;
    }
    let seg_i = [
        p_seg[0].round() as i64,
        p_seg[1].round() as i64,
        p_seg[2].round() as i64,
        p_seg[3].round() as i64,
    ];
    parent_shapes.iter().any(|sh| {
        if sh.net != parent_net || sh.layer != layer || sh.is_via_cut {
            return false;
        }
        shape_extends_from_end(sh.rect, seg_i, out_dir)
    })
}

fn shape_extends_from_end(rect: [i64; 4], end_seg: [i64; 4], out_dir: [i8; 2]) -> bool {
    match out_dir {
        [-1, 0] => {
            rect[2] >= end_seg[0]
                && rect[0] < end_seg[0]
                && rect[1] <= end_seg[1] + 1
                && rect[3] >= end_seg[3] - 1
        }
        [1, 0] => {
            rect[0] <= end_seg[2]
                && rect[2] > end_seg[2]
                && rect[1] <= end_seg[1] + 1
                && rect[3] >= end_seg[3] - 1
        }
        [0, -1] => {
            rect[3] >= end_seg[1]
                && rect[1] < end_seg[1]
                && rect[0] <= end_seg[0] + 1
                && rect[2] >= end_seg[2] - 1
        }
        [0, 1] => {
            rect[1] <= end_seg[3]
                && rect[3] > end_seg[3]
                && rect[0] <= end_seg[0] + 1
                && rect[2] >= end_seg[2] - 1
        }
        _ => false,
    }
}

/// The route that continues a site's `side` end, as the lowering continues it
/// (`proofs::continuing`): none unless a pin of the site asks for one, by
/// `Pin.continues` or by a `Segment.continues` segment that starts at it.
///
/// A continuation that `Pin.continues` asks for runs on, straight and on its
/// layer, past each via, junction and pin of another layer, to the boundary,
/// pin, reaching junction or end of the run that stops it
/// (`straight_runs::trace_collinear_continuation`). One that
/// `Segment.continues` asks for runs on through the segments that are marked
/// so, each from the end of the one before it.
#[allow(clippy::too_many_arguments)]
fn trace_continued_route(
    inst: &str,
    child_port: &str,
    site_key: &str,
    side: &str,
    out_dir: [i8; 2],
    layer: &str,
    parent_net: &str,
    t_strip: [i64; 4],
    width_nm: i64,
    matched_contacts: &[String],
    graph: &Graph,
    logical: &LogicalLayout,
    prop_points: &BTreeMap<String, (f64, f64)>,
    prop_pins: &BTreeMap<&str, &Shape>,
    parent_shapes: &[ParentShapeInfo<'_>],
) -> Option<ContinuedRouteItem> {
    if parent_net.is_empty() {
        return None;
    }
    let horizontal = out_dir[0] != 0;
    let end_edge = match out_dir {
        [-1, 0] => [t_strip[0], t_strip[1], t_strip[0], t_strip[3]],
        [1, 0] => [t_strip[2], t_strip[1], t_strip[2], t_strip[3]],
        [0, -1] => [t_strip[0], t_strip[1], t_strip[2], t_strip[1]],
        [0, 1] => [t_strip[0], t_strip[3], t_strip[2], t_strip[3]],
        _ => return None,
    };
    let expected_dir = match out_dir {
        [-1, 0] => segment::Direction::LEFT,
        [1, 0] => segment::Direction::RIGHT,
        [0, -1] => segment::Direction::DOWN,
        [0, 1] => segment::Direction::UP,
        _ => return None,
    };

    let start = continuation_start(
        inst,
        child_port,
        site_key,
        matched_contacts,
        layer,
        expected_dir,
        end_edge,
        graph,
        prop_points,
    )?;
    let (path, stopping_terminal) = continued_path(graph, &start, expected_dir, layer, prop_pins)?;

    let pieces: Vec<ContinuedRoutePiece> = path
        .iter()
        .map(|seg| {
            let ends = (seg.start.as_str(), seg.end.as_str());
            let l_rect = match (logical.nodes.get(ends.0), logical.nodes.get(ends.1)) {
                (Some(&(x0, y0)), Some(&(x1, y1))) => [
                    x0.min(x1) - 3.0,
                    y0.min(y1) - 3.0,
                    x0.max(x1) + 3.0,
                    y0.max(y1) + 3.0,
                ],
                _ => [0.0; 4],
            };
            let p_rect = match (prop_points.get(ends.0), prop_points.get(ends.1)) {
                (Some(&(x0, y0)), Some(&(x1, y1))) => {
                    let half = (width_nm as f64) * 0.5;
                    [
                        x0.min(x1) - if horizontal { 0.0 } else { half },
                        y0.min(y1) - if horizontal { half } else { 0.0 },
                        x0.max(x1) + if horizontal { 0.0 } else { half },
                        y0.max(y1) + if horizontal { half } else { 0.0 },
                    ]
                }
                // Without its ends' drawn points, the segment's own drawn wire.
                _ => parent_shapes
                    .iter()
                    .find(|sh| {
                        sh.owner == seg.name
                            && sh.net == parent_net
                            && sh.layer == layer
                            && !sh.is_via_cut
                    })
                    .map(|sh| rect_i64_to_f64(sh.rect))
                    .unwrap_or([0.0; 4]),
            };
            ContinuedRoutePiece {
                segment_name: seg.name.clone(),
                l_rect,
                p_rect,
            }
        })
        .collect();

    let site_disp = format_site_display(child_port, site_key);
    let width_source = format!("{inst}.{site_disp} continuable {side} ({layer}, {width_nm} nm)");
    let key = format!("continued:{inst}:{child_port}:{site_key}:{side}");
    Some(ContinuedRouteItem {
        instance: inst.to_owned(),
        child_port: child_port.to_owned(),
        site_key: site_key.to_owned(),
        side: side.to_owned(),
        layer: layer.to_owned(),
        parent_net: parent_net.to_owned(),
        width_nm,
        width_source: width_source.clone(),
        stopping_terminal: stopping_terminal.clone(),
        selection_key: SelectionIdentity::new(inst, "continued_route", key),
        pieces,
        inspector: InspectorFields {
            rule: "continuable".to_owned(),
            source: width_source.clone(),
            owner: inst.to_owned(),
            units: "nm".to_owned(),
            status: "active".to_owned(),
            detail: format!(
                "Continued route from `{width_source}` on `{parent_net}` up to {stopping_terminal}."
            ),
        },
    })
}

/// Where the route that continues a site's end starts: a pin of the site and
/// the segment that leaves it.
struct ContinuationStart<'a> {
    pin: &'a Pin,
    first: &'a Segment,
}

/// The start of the route that continues a site's end: of the pins on the
/// site, one that asks for a continuation and that a segment of `layer`
/// leaves towards `expected_dir`, and of several, the one nearest the end.
///
/// A pin asks for a continuation by `Pin.continues`, of the segment that
/// leaves it, or by a `Segment.continues` segment that starts at it. A wire
/// that leaves a site's pin otherwise continues nothing.
///
/// A site continued at both ends has a pin at each (`<run>/<contact>.left_end`
/// and `.right_end`, of one source), and each end's route leaves its own.
#[allow(clippy::too_many_arguments)]
fn continuation_start<'a>(
    inst: &str,
    child_port: &str,
    site_key: &str,
    matched_contacts: &[String],
    layer: &str,
    expected_dir: segment::Direction,
    end_edge: [i64; 4],
    graph: &'a Graph,
    prop_points: &BTreeMap<String, (f64, f64)>,
) -> Option<ContinuationStart<'a>> {
    let pins = || {
        graph.nodes.iter().filter_map(|n| match &n.kind {
            Some(node::Kind::Pin(p)) => Some(&**p),
            _ => None,
        })
    };
    // The site's own row contacts name its pins. Without them, a pin is the
    // site's by its source's `<row>.<inst>.<port>` naming.
    let mut on_site: Vec<&Pin> = pins()
        .filter(|p| matched_contacts.iter().any(|c| c == &p.source))
        .collect();
    if on_site.is_empty() {
        let port_suffix = format!(".{inst}.{child_port}");
        on_site = pins()
            .filter(|p| {
                p.source.contains(&port_suffix)
                    && (site_key.is_empty()
                        || p.source.contains(site_key)
                        || p.name.contains(site_key))
            })
            .collect();
    }

    let continuing = |pin: &'a Pin| {
        graph.segments.iter().find(|s| {
            s.layer == layer
                && (pin.continues || (s.continues && s.start == pin.name))
                && straight_runs::depart_from(s, &pin.name, |n| n)
                    .is_some_and(|(dir, _)| dir == expected_dir)
        })
    };
    let end_mid = [
        (end_edge[0] + end_edge[2]) as f64 * 0.5,
        (end_edge[1] + end_edge[3]) as f64 * 0.5,
    ];
    // A pin without a drawn point is as far as any other, so the first of
    // them in the graph's order stands.
    let distance_to_end = |pin: &Pin| {
        prop_points.get(&pin.name).map_or(f64::INFINITY, |&(x, y)| {
            (x - end_mid[0]).hypot(y - end_mid[1])
        })
    };
    on_site
        .into_iter()
        .filter_map(|pin| {
            Some(ContinuationStart {
                pin,
                first: continuing(pin)?,
            })
        })
        .min_by(|a, b| distance_to_end(a.pin).total_cmp(&distance_to_end(b.pin)))
}

/// The segments of the route that continues a site's end from `start`, in
/// order from the site, and what stops it.
///
/// `prop_pins` holds each pin's terminal by its source, whose layer tells a
/// pin on the route's layer, which stops it, from one of another layer,
/// which it passes. `None` where the graph's segments make no one route:
/// two that leave a point the same way, or a cycle.
fn continued_path<'a>(
    graph: &'a Graph,
    start: &ContinuationStart<'a>,
    expected_dir: segment::Direction,
    layer: &str,
    prop_pins: &BTreeMap<&str, &Shape>,
) -> Option<(Vec<&'a Segment>, String)> {
    let node_by_name: BTreeMap<&str, &Node> = graph
        .nodes
        .iter()
        .filter_map(|n| Some((straight_runs::node_name(n)?, n)))
        .collect();
    let aliases = straight_runs::node_aliases(&graph.nodes);

    let path: Vec<&Segment> = if start.pin.continues {
        let pin_on_layer = |name: &str| match node_by_name.get(name).and_then(|n| n.kind.as_ref()) {
            Some(node::Kind::Pin(p)) => prop_pins
                .get(p.source.as_str())
                .is_some_and(|terminal| terminal.layer == layer),
            _ => false,
        };
        let trace = straight_runs::trace_collinear_continuation(
            &graph.segments,
            start.first,
            expected_dir,
            &start.pin.name,
            layer,
            |n| node_by_name.get(n).copied(),
            |n| straight_runs::alias_of(&aliases, n),
            pin_on_layer,
        )
        .ok()?;
        let segment_by_name: BTreeMap<&str, &Segment> = graph
            .segments
            .iter()
            .map(|s| (s.name.as_str(), s))
            .collect();
        trace
            .segments
            .iter()
            .map(|name| segment_by_name.get(name.as_str()).copied())
            .collect::<Option<_>>()?
    } else {
        let mut path = vec![start.first];
        loop {
            let last = path[path.len() - 1];
            let mut following = graph.segments.iter().filter(|s| {
                s.continues
                    && s.start == last.end
                    && s.layer == layer
                    && s.direction.as_known() == Some(expected_dir)
            });
            let (Some(next), None) = (following.next(), following.next()) else {
                break;
            };
            if path.iter().any(|s| s.name == next.name) {
                return None;
            }
            path.push(next);
        }
        path
    };

    // The node that the route stops at: its last segment's far end.
    let mut stop = start.pin.name.as_str();
    for seg in &path {
        stop = if straight_runs::alias_of(&aliases, &seg.start)
            == straight_runs::alias_of(&aliases, stop)
        {
            &seg.end
        } else {
            &seg.start
        };
    }
    let kind = |name: &str| node_by_name.get(name).and_then(|n| n.kind.as_ref());
    let root = straight_runs::alias_of(&aliases, stop);
    let stopping_terminal = match (kind(stop), kind(root)) {
        (Some(node::Kind::Boundary(b)), _) => format!("boundary `{}`", b.name),
        // A pin, or a via that stands at one.
        (_, Some(node::Kind::Pin(p))) => format!("pin `{}`", p.source),
        (Some(node::Kind::Via(v)), _) => format!("via `{}`", v.name),
        (Some(node::Kind::Junction(j)), _) => {
            let turns = graph.segments.iter().any(|s| {
                !path.iter().any(|on| on.name == s.name)
                    && straight_runs::depart_from(s, root, |n| straight_runs::alias_of(&aliases, n))
                        .is_some_and(|(dir, _)| {
                            dir != expected_dir && dir != opposite_dir(expected_dir)
                        })
            });
            if turns {
                format!("turn/branch `{}`", j.name)
            } else {
                format!("junction `{}`", j.name)
            }
        }
        _ => "route end".to_owned(),
    };
    Some((path, stopping_terminal))
}

fn opposite_dir(dir: segment::Direction) -> segment::Direction {
    match dir {
        segment::Direction::LEFT => segment::Direction::RIGHT,
        segment::Direction::RIGHT => segment::Direction::LEFT,
        segment::Direction::UP => segment::Direction::DOWN,
        segment::Direction::DOWN => segment::Direction::UP,
        segment::Direction::DIRECTION_UNSPECIFIED => segment::Direction::DIRECTION_UNSPECIFIED,
    }
}

fn is_nonrectangular_with_cavity(rects: &[[i64; 4]], loops: &[Vec<(f64, f64)>]) -> bool {
    if loops.len() > 1 {
        return true;
    }
    if loops.first().is_some_and(|ring| ring.len() >= 8) {
        return true;
    }
    let Some(bounds) = rects_bounds_i64(rects) else {
        return false;
    };
    let box_area =
        i128::from((bounds[2] - bounds[0]).max(0)) * i128::from((bounds[3] - bounds[1]).max(0));
    let reg_area: i128 = rects
        .iter()
        .map(|&[x0, y0, x1, y1]| i128::from((x1 - x0).max(0)) * i128::from((y1 - y0).max(0)))
        .sum();
    reg_area < box_area
}

fn rect_edge_line_f64(r: [f64; 4], edge: port::Edge) -> [f64; 4] {
    match edge {
        port::Edge::LEFT => [r[0], r[1], r[0], r[3]],
        port::Edge::RIGHT => [r[2], r[1], r[2], r[3]],
        port::Edge::BOTTOM => [r[0], r[1], r[2], r[1]],
        port::Edge::TOP => [r[0], r[3], r[2], r[3]],
        port::Edge::EDGE_UNSPECIFIED => r,
    }
}

fn interp_in_span(val: f64, p0: f64, p1: f64, l0: f64, l1: f64) -> f64 {
    if p1 > p0 {
        l0 + ((val - p0) / (p1 - p0)) * (l1 - l0)
    } else {
        (l0 + l1) * 0.5
    }
}

pub(crate) fn map_rect_between_outlines(r: [f64; 4], p_out: [f64; 4], l_out: [f64; 4]) -> [f64; 4] {
    let lx0 = interp_in_span(r[0], p_out[0], p_out[2], l_out[0], l_out[2]);
    let lx1 = interp_in_span(r[2], p_out[0], p_out[2], l_out[0], l_out[2]);
    let ly0 = interp_in_span(r[1], p_out[1], p_out[3], l_out[1], l_out[3]);
    let ly1 = interp_in_span(r[3], p_out[1], p_out[3], l_out[1], l_out[3]);
    [lx0.min(lx1), ly0.min(ly1), lx0.max(lx1), ly0.max(ly1)]
}

fn rects_overlap_i64(a: [i64; 4], b: [i64; 4]) -> bool {
    a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1]
}

fn rects_touch_or_overlap_i64(a: [i64; 4], b: [i64; 4]) -> bool {
    a[0] <= b[2] && a[2] >= b[0] && a[1] <= b[3] && a[3] >= b[1]
}

fn rects_overlap_f64_or_touch(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] <= b[2] + 1.0 && a[2] >= b[0] - 1.0 && a[1] <= b[3] + 1.0 && a[3] >= b[1] - 1.0
}
