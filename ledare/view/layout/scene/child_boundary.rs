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
use graph_rust_proto::ledare::routing::{Graph, Node, Pin, Segment, node, segment};
use lowering_rust_proto::ledare::lowering::Drawn;
use physical_interface_rust_proto::ledare::{
    Axis, ContributionKind, DrawingBindings, InterfaceCheckEntry, InterfaceCheckStatus,
    InterfacePort, Landmark, LayerOwnership, PhysicalInterface, PlacedInstanceBinding, Requirement,
    Site, guarantee,
};
use placed_rust_proto::ledare::rows::{Row, Rows};
use placement_rust_proto::ledare::rows::{AlignAnchor, Declarations, align_anchor};
use serde::{Deserialize, Serialize};

use super::interface::{
    FeedPolicyRow, InspectorFields, InterfacePortGroupItem, MissingFeedItem, MissingFeedsByPort,
    RowOrigin, RowSummary, SelectionIdentity, SiteOriginItem, authored_policy_rows, axis_name,
    build_port_groups, edge_name, edge_outward_dir, format_origins, format_site_display,
    guarantee_status, incidental_edges_for_rects, interior_anchor, landmark_line_in_outline,
    landmark_tick_point, line_at_key, mating_offer_key, mating_rule, outline_edge_line,
    rect_i64_to_f64, rects_bounds_i64, region_loops_f64, requirements_by_port, site_access_role,
    site_rule, status_name, strip_end_segment, strip_width_nm, transform_axis, transform_edge,
    transform_landmark_qnm, transform_region_rects,
};
use super::mask::CellTransform;
use super::mask::passives::is_cut_layer;
use super::routing::cut_joins_layer;
use super::{Inputs, SceneInput};
use crate::logical::{
    ChildFeatureInput, ChildPlacementInput, LogicalChildLayout, PromisedAxisCoincidence,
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

/// The parent's records of its placed instances: its drawing bindings', its
/// finished cell's, its circuit's and its rows', each by instance or by row.
struct PlacementRecords<'a> {
    rows_initial: &'a Rows,
    binding_by_inst: BTreeMap<&'a str, &'a PlacedInstanceBinding>,
    geom_pl_by_inst: BTreeMap<&'a str, &'a cell_rust_proto::ledare::Placement>,
    circuit_inst_by_name: BTreeMap<&'a str, &'a circuit_rust_proto::ledare::Instance>,
    /// Each instance's row and box, as the rows were placed first.
    initial_cells: BTreeMap<&'a str, (String, [i64; 4])>,
    /// The same, as the proportional scene has the rows.
    prop_cells: BTreeMap<&'a str, (String, [i64; 4])>,
    initial_rows_by_name: BTreeMap<&'a str, &'a Row>,
    prop_rows_by_name: BTreeMap<&'a str, &'a Row>,
}

impl<'a> PlacementRecords<'a> {
    fn new(
        inputs: &'a Inputs<'a>,
        rows_prop: &'a Rows,
        top_module: Option<&'a Module>,
        top_geom: Option<&'a Geometry>,
    ) -> Self {
        let rows_by_name =
            |rows: &'a Rows| rows.rows.iter().map(|r| (r.name.as_str(), r)).collect();
        let netlist = top_module.and_then(|m| match &m.body {
            Some(module::Body::Netlist(nl)) => Some(nl),
            _ => None,
        });
        Self {
            rows_initial: inputs.rows_initial,
            binding_by_inst: inputs
                .drawing_bindings
                .iter()
                .flat_map(|db| &db.instances)
                .map(|pi| (pi.instance.as_str(), pi))
                .collect(),
            geom_pl_by_inst: top_geom
                .iter()
                .flat_map(|geom| &geom.placements)
                .map(|pl| (pl.name.as_str(), pl))
                .collect(),
            circuit_inst_by_name: netlist
                .iter()
                .flat_map(|nl| &nl.instances)
                .map(|inst| (inst.name.as_str(), inst))
                .collect(),
            initial_cells: index_row_cells(inputs.rows_initial),
            prop_cells: index_row_cells(rows_prop),
            initial_rows_by_name: rows_by_name(inputs.rows_initial),
            prop_rows_by_name: rows_by_name(rows_prop),
        }
    }

    /// The placed instances and the row that each is recorded in, or an empty
    /// one, in deterministic order: the rows' own, then those that only the
    /// bindings or the finished cell name.
    fn instances(&self) -> Vec<(&'a str, &str)> {
        let in_objects = self.rows_initial.objects.iter().flat_map(|obj| {
            obj.cells
                .iter()
                .map(|rc| (rc.instance.as_str(), obj.row.as_str()))
        });
        let in_rows = self.rows_initial.rows.iter().flat_map(|row| {
            row.placed_instances
                .iter()
                .map(|pi| (pi.instance.as_str(), row.name.as_str()))
        });
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        let mut instances: Vec<(&str, &str)> = in_objects
            .chain(in_rows)
            .filter(|&(inst, _)| !inst.is_empty() && seen.insert(inst))
            .collect();
        for &inst in self
            .binding_by_inst
            .keys()
            .chain(self.geom_pl_by_inst.keys())
        {
            if seen.insert(inst) {
                let row = self.initial_cells.get(inst).map_or("", |(r, _)| r.as_str());
                instances.push((inst, row));
            }
        }
        instances
    }

    /// Where the bindings, else the finished cell, place an instance.
    fn recorded_transform(&self, inst: &str) -> Option<CellTransform> {
        if let Some(b) = self.binding_by_inst.get(inst) {
            Some(CellTransform::new(b.x, b.y, b.rotation, b.mirror))
        } else {
            self.geom_pl_by_inst
                .get(inst)
                .map(|pl| CellTransform::new(pl.x, pl.y, pl.rotation, pl.mirror))
        }
    }

    /// The row that an instance stands in: the one it is recorded in, else the
    /// first with a contact of its, else the first whose envelope contains the
    /// placed child outline. Empty for none.
    fn row_of(&self, inst: &str, recorded_row: &str, raw_outline: [i64; 4]) -> String {
        if !recorded_row.is_empty() {
            return recorded_row.to_owned();
        }
        if let Some((row, _)) = self.initial_cells.get(inst) {
            return row.clone();
        }
        let rows = &self.rows_initial.rows;
        rows.iter()
            .find(|r| r.contacts.iter().any(|c| c.device == inst))
            .or_else(|| {
                let probe_outline = self
                    .recorded_transform(inst)
                    .unwrap_or(CellTransform::IDENTITY)
                    .rect_i64(raw_outline);
                rows.iter().find(|r| {
                    r.envelope.as_option().is_some_and(|env| {
                        rects_overlap_i64([env.x0, env.y0, env.x1, env.y1], probe_outline)
                    })
                })
            })
            .map(|r| r.name.clone())
            .unwrap_or_default()
    }

    /// The parent's net on each of an instance's ports that has one: the
    /// circuit's, else the rows' own record of it.
    fn parent_nets(&self, inst: &str, row: &str) -> BTreeMap<String, String> {
        let mut net_by_port: BTreeMap<String, String> = self
            .circuit_inst_by_name
            .get(inst)
            .iter()
            .flat_map(|ci| &ci.connections)
            .map(|conn| (conn.port.clone(), conn.net.clone()))
            .collect();
        for row in [&self.initial_rows_by_name, &self.prop_rows_by_name]
            .into_iter()
            .filter_map(|rows| rows.get(row))
        {
            for pi in row.placed_instances.iter().filter(|pi| pi.instance == inst) {
                for pp in pi.ports.iter().filter(|pp| !pp.parent_net.is_empty()) {
                    net_by_port
                        .entry(pp.name.clone())
                        .or_insert_with(|| pp.parent_net.clone());
                }
            }
            for c in &row.contacts {
                if c.device == inst
                    && !c.terminal.is_empty()
                    && let Some(sh) = c.shape.as_option()
                    && !sh.net.is_empty()
                {
                    net_by_port
                        .entry(c.terminal.clone())
                        .or_insert_with(|| sh.net.clone());
                }
            }
        }
        net_by_port
    }
}

/// Resolves placed child instances against `child_interfaces` and produces
/// [`ChildPlacementInput`]s for [`crate::logical::place_with_children`].
pub(crate) fn prepare_child_placements<'a>(
    inputs: &'a Inputs<'a>,
    rows_prop: &'a Rows,
    top_module: Option<&'a Module>,
    top_geom: Option<&'a Geometry>,
) -> (Vec<ResolvedChildPlacement<'a>>, Vec<ChildPlacementInput>) {
    let mut resolved_list: Vec<ResolvedChildPlacement<'a>> = Vec::new();
    let mut logical_inputs: Vec<ChildPlacementInput> = Vec::new();
    let Some(child_interfaces) = inputs.child_interfaces.filter(|map| !map.is_empty()) else {
        return (resolved_list, logical_inputs);
    };
    let records = PlacementRecords::new(inputs, rows_prop, top_module, top_geom);
    // Explicit parent-promised axis coincidences from Expanded & Declarations.
    let promised_axes =
        collect_promised_axes(inputs.expanded, inputs.rows_initial, inputs.declarations);

    for (inst, recorded_row) in records.instances() {
        let Some(child_iface) = resolve_child_interface(
            child_interfaces,
            inst,
            records.binding_by_inst.get(inst).copied(),
            records.geom_pl_by_inst.get(inst).copied(),
            records.circuit_inst_by_name.get(inst).copied(),
        ) else {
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
        let (resolved, outline_nm, features) =
            place_child(&records, inst, recorded_row, child_iface, raw_outline);

        let child_prefix = format!("child.{inst}:");
        if !resolved.row.is_empty() {
            logical_inputs.push(ChildPlacementInput {
                instance: inst.to_owned(),
                row: resolved.row.clone(),
                outline_nm,
                features,
                promised_axes: promised_axes
                    .iter()
                    .filter(|p| {
                        p.first.starts_with(&child_prefix) || p.second.starts_with(&child_prefix)
                    })
                    .cloned()
                    .collect(),
            });
        }
        resolved_list.push(resolved);
    }

    (resolved_list, logical_inputs)
}

/// Places one child: what the proportional scene draws it from, and its
/// outline and its sites' and landmarks' features as the rows were placed
/// first, which the logical placement reads.
fn place_child<'a>(
    records: &PlacementRecords<'_>,
    inst: &str,
    recorded_row: &str,
    child_iface: &'a PhysicalInterface,
    raw_outline: [i64; 4],
) -> (ResolvedChildPlacement<'a>, [i64; 4], Vec<ChildFeatureInput>) {
    let row = records.row_of(inst, recorded_row, raw_outline);
    let init_box = records.initial_cells.get(inst).map(|(_, b)| *b);
    let prop_box = records.prop_cells.get(inst).map(|(_, b)| *b).or(init_box);

    // Determine exact transform in proportional coordinates and initial-row coordinates.
    let base_xf = records
        .recorded_transform(inst)
        .or_else(|| {
            prop_box.map(|pb| {
                CellTransform::new(pb[0] - raw_outline[0], pb[1] - raw_outline[1], 0, false)
            })
        })
        .unwrap_or(CellTransform::IDENTITY);
    // Align prop_xf and initial_xf Y offsets to row boxes when lowering
    // shifted row vertical offsets relative to drawn coordinates.
    let prop_xf = align_xf_to_box(base_xf, raw_outline, prop_box);
    let initial_xf = align_xf_to_box(base_xf, raw_outline, init_box);
    let initial_outline_nm = initial_xf.rect_i64(raw_outline);

    let parent_net_by_port = records.parent_nets(inst, &row);
    let row_contacts = records
        .initial_rows_by_name
        .get(row.as_str())
        .map_or(&[][..], |r| r.contacts.as_slice());

    // Match contacts on the child's row to child sites and build logical
    // ChildFeatureInputs.
    let mut features: Vec<ChildFeatureInput> = Vec::new();
    let mut feature_ids_by_site: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    let mut matched_contacts_by_site: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    for port in &child_iface.ports {
        for site in &port.sites {
            let Some(reg) = site.region.as_option() else {
                continue;
            };
            let t_rects = transform_region_rects(reg, initial_xf);
            let Some(bounds) = rects_bounds_i64(&t_rects) else {
                continue;
            };
            let matched_contacts = match_site_contacts(
                inst,
                port,
                site,
                &t_rects,
                row_contacts,
                parent_net_by_port.get(&port.name).map(String::as_str),
            );
            let site_id = (port.name.clone(), site.key.clone());
            feature_ids_by_site.insert(site_id.clone(), vec![site_feature_id(port, site)]);
            matched_contacts_by_site.insert(site_id, matched_contacts.clone());
            features.push(site_feature(
                port,
                site,
                bounds,
                matched_contacts,
                initial_xf,
                initial_outline_nm,
            ));
        }
    }
    features.extend(
        child_iface
            .landmarks
            .iter()
            .filter_map(|lm| landmark_feature(lm, initial_xf, initial_outline_nm)),
    );

    let resolved = ResolvedChildPlacement {
        instance: inst.to_owned(),
        row,
        interface: child_iface,
        prop_xf,
        prop_outline_nm: prop_xf.rect_i64(raw_outline),
        parent_net_by_port,
        feature_ids_by_site,
        matched_contacts_by_site,
    };
    (resolved, initial_outline_nm, features)
}

/// The id by which the logical placement knows a child's site.
fn site_feature_id(port: &InterfacePort, site: &Site) -> String {
    format!("site:{}:{}", port.name, site.key)
}

/// A child's site for the logical placement, placed by `xf` with the bounding
/// box `bounds` in a child of outline `outline`.
fn site_feature(
    port: &InterfacePort,
    site: &Site,
    bounds: [i64; 4],
    attached_contacts: Vec<String>,
    xf: CellTransform,
    outline: [i64; 4],
) -> ChildFeatureInput {
    // Detect opposite-end through-runs (e.g., left+right or bottom+top
    // mating ends on one strip) so Logical preserves full through-run extent.
    let ends: Vec<port::Edge> = site
        .designated
        .as_option()
        .iter()
        .flat_map(|d| &d.mating_ends)
        .filter_map(|end| end.side.as_known())
        .map(|edge| transform_edge(edge, xf.rotation, xf.mirror))
        .collect();
    let on_left = bounds[0] <= outline[0] + 1 || ends.contains(&port::Edge::LEFT);
    let on_right = bounds[2] >= outline[2] - 1 || ends.contains(&port::Edge::RIGHT);
    let on_bottom = bounds[1] <= outline[1] + 1 || ends.contains(&port::Edge::BOTTOM);
    let on_top = bounds[3] >= outline[3] - 1 || ends.contains(&port::Edge::TOP);
    ChildFeatureInput {
        id: site_feature_id(port, site),
        port: port.name.clone(),
        site_key: site.key.clone(),
        landmark: String::new(),
        rect_nm: bounds,
        landmark_qnm: None,
        is_vertical_landmark: false,
        is_horizontal_landmark: false,
        attached_contacts,
        on_left,
        on_right,
        on_bottom,
        on_top,
        spans_x: on_left && on_right,
        spans_y: on_bottom && on_top,
    }
}

/// A child's landmark for the logical placement, placed by `xf` in a child of
/// outline `outline`, or none for one without an axis.
fn landmark_feature(
    lm: &Landmark,
    xf: CellTransform,
    outline: [i64; 4],
) -> Option<ChildFeatureInput> {
    let axis = lm.axis.as_known().unwrap_or(Axis::AXIS_UNSPECIFIED);
    let (t_axis, t_qnm) = transform_landmark_qnm(axis, lm.coordinate_quarter_nm, xf);
    let c_nm = t_qnm / 4;
    let (is_vertical, rect_nm) = match t_axis {
        Axis::AXIS_VERTICAL => (true, [c_nm, outline[1], c_nm, outline[3]]),
        Axis::AXIS_HORIZONTAL => (false, [outline[0], c_nm, outline[2], c_nm]),
        Axis::AXIS_UNSPECIFIED => return None,
    };
    Some(ChildFeatureInput {
        id: format!("lm:{}", lm.name),
        port: String::new(),
        site_key: String::new(),
        landmark: lm.name.clone(),
        rect_nm,
        landmark_qnm: Some(t_qnm),
        is_vertical_landmark: is_vertical,
        is_horizontal_landmark: !is_vertical,
        attached_contacts: Vec::new(),
        on_left: false,
        on_right: false,
        on_bottom: false,
        on_top: false,
        spans_x: !is_vertical,
        spans_y: is_vertical,
    })
}

/// One placed child, and what of the parent's scene its boundary is read from.
struct PlacedChild<'a> {
    scene: &'a SceneInput<'a>,
    net_index: &'a BTreeMap<String, usize>,
    /// Parent via pads, cuts, and wire shapes for attachment and
    /// continued-route highlighting.
    parent_shapes: &'a [ParentShapeInfo<'a>],
    placement: &'a ResolvedChildPlacement<'a>,
    inst: &'a str,
    iface: &'a PhysicalInterface,
    /// The child as the logical placement solved it, or none where it had no
    /// row to place it in.
    l_child: Option<&'a LogicalChildLayout>,
    l_outline: [f64; 4],
    p_outline: [f64; 4],
}

impl<'a> PlacedChild<'a> {
    fn new(
        scene: &'a SceneInput<'a>,
        net_index: &'a BTreeMap<String, usize>,
        parent_shapes: &'a [ParentShapeInfo<'a>],
        placement: &'a ResolvedChildPlacement<'a>,
    ) -> Self {
        let p_outline = rect_i64_to_f64(placement.prop_outline_nm);
        let l_child = scene.logical.children.get(&placement.instance);
        Self {
            scene,
            net_index,
            parent_shapes,
            placement,
            inst: &placement.instance,
            iface: placement.interface,
            l_child,
            l_outline: l_child.map_or(p_outline, |c| c.l_outline),
            p_outline,
        }
    }

    fn report_checked(&self) -> bool {
        self.scene
            .inputs
            .interface_report
            .is_some_and(|r| r.checked)
    }

    /// The status of what the child's own check vouches for.
    fn own_status(&self) -> String {
        let unchecked = self
            .iface
            .identity
            .as_option()
            .is_some_and(|id| id.unchecked);
        if unchecked { "unchecked" } else { "passed" }.to_owned()
    }

    fn local_origin_p(&self) -> [f64; 2] {
        let xf = self.placement.prop_xf;
        [xf.x as f64, xf.y as f64]
    }
}

/// One of a child's ports as the parent binds it.
struct BoundPort<'a> {
    port: &'a InterfacePort,
    /// Empty for a port that the parent leaves open.
    parent_net: String,
    /// The report's entries that bear on the port.
    entries: Vec<&'a InterfaceCheckEntry>,
    obligation_status: String,
}

/// One of a child's sites in the parent's coordinates, physical (`p_`) and
/// logical (`l_`).
struct PlacedSite<'a> {
    site: &'a Site,
    rects: Vec<[i64; 4]>,
    p_bounds: Option<[f64; 4]>,
    l_box: [f64; 4],
    l_anchor: [f64; 2],
    /// The parent row's contacts that are on the site.
    contacts: &'a [String],
}

impl<'a> PlacedSite<'a> {
    fn new(child: &PlacedChild<'a>, port: &InterfacePort, site: &'a Site) -> Self {
        let placement = child.placement;
        let rects = site
            .region
            .as_option()
            .map(|reg| transform_region_rects(reg, placement.prop_xf))
            .unwrap_or_default();
        let p_bounds = rects_bounds_i64(&rects).map(rect_i64_to_f64);
        let site_id = (port.name.clone(), site.key.clone());
        // Retrieve solved Logical box from LogicalChildLayout.
        let fid = placement
            .feature_ids_by_site
            .get(&site_id)
            .and_then(|v| v.first())
            .cloned()
            .unwrap_or_else(|| site_feature_id(port, site));
        let l_box = child
            .l_child
            .and_then(|c| c.feature_l_box.get(&fid).copied())
            .unwrap_or_else(|| {
                p_bounds.map_or(child.l_outline, |pb| {
                    map_rect_between_outlines(pb, child.p_outline, child.l_outline)
                })
            });
        Self {
            site,
            rects,
            p_bounds,
            l_box,
            l_anchor: [(l_box[0] + l_box[2]) * 0.5, (l_box[1] + l_box[3]) * 0.5],
            contacts: placement
                .matched_contacts_by_site
                .get(&site_id)
                .map(Vec::as_slice)
                .unwrap_or(&[]),
        }
    }
}

/// What a child's sites add to its boundary beside themselves, in the order of
/// the sites.
struct BoundaryMarks {
    continued_routes: Vec<ContinuedRouteItem>,
    detail_indicators: Vec<PhysicalDetailIndicator>,
    /// Placed label anchors across this child so competing labels
    /// (such as two aliases on a single wire) cleanly move to leaders or
    /// the inspector.
    label_spots: Vec<[f64; 2]>,
}

impl BoundaryMarks {
    /// Starts from the logical relations that the solver did not preserve.
    fn new(child: &PlacedChild<'_>) -> Self {
        let detail_indicators = child
            .l_child
            .iter()
            .flat_map(|lc| &lc.unpreserved_relations)
            .map(|rel| PhysicalDetailIndicator {
                kind: rel.kind.clone(),
                label: rel.label.clone(),
                p_box: rel.p_box,
                l_anchor: rel.l_anchor,
                selection_keys: rel
                    .feature_ids
                    .iter()
                    .map(|fid| SelectionIdentity::new(child.inst, "feature", fid.clone()))
                    .collect(),
            })
            .collect();
        Self {
            continued_routes: Vec::new(),
            detail_indicators,
            label_spots: Vec::new(),
        }
    }

    /// Takes a label's spot at `anchor` and says how it is placed among those
    /// already taken, with its leader's end where it has one.
    fn place_label(&mut self, anchor: [f64; 2]) -> (&'static str, Option<[f64; 2]>) {
        let collisions = self
            .label_spots
            .iter()
            .filter(|s| (s[0] - anchor[0]).abs() < 12.0 && (s[1] - anchor[1]).abs() < 10.0)
            .count();
        self.label_spots.push(anchor);
        match collisions {
            0 => ("inline", None),
            1 => ("leader", Some([anchor[0] + 14.0, anchor[1] + 10.0])),
            _ => ("inspector", None),
        }
    }
}

/// Builds complete transformed [`ChildBoundaryScene`]s for every resolved
/// child placement in the parent scene. `net_index` numbers the parent's nets.
pub(crate) fn build_child_boundaries(
    scene: &SceneInput<'_>,
    net_index: &BTreeMap<String, usize>,
) -> Vec<ChildBoundaryScene> {
    let parent_shapes = collect_parent_shapes(scene.inputs.drawn, scene.inputs.drawing_bindings);
    scene
        .resolved_children
        .iter()
        .map(|rc| build_child_boundary(&PlacedChild::new(scene, net_index, &parent_shapes, rc)))
        .collect()
}

fn build_child_boundary(child: &PlacedChild<'_>) -> ChildBoundaryScene {
    let inst = child.inst;
    let xf = child.placement.prop_xf;
    let identity = child.iface.identity.as_option();
    let target_label = identity
        .map(|id| id.target_label.clone())
        .unwrap_or_default();
    let top_cell = identity.map(|id| id.top_cell.clone()).unwrap_or_default();

    let mut marks = BoundaryMarks::new(child);
    let (ports, missing_feeds) = build_child_ports(child, &mut marks);
    let port_groups = build_port_groups(child.iface, inst, &missing_feeds, |i| {
        ports[i].obligation_status == "violated"
    });

    let any_violated = ports.iter().any(|p| p.obligation_status == "violated");
    let status = if any_violated {
        "violated"
    } else if child.report_checked() {
        "satisfied_locally"
    } else {
        "unchecked"
    };
    let rotation = xf.rotation.rem_euclid(360);
    let shown_as = [top_cell.as_str(), target_label.as_str()]
        .into_iter()
        .find(|label| !label.is_empty())
        .unwrap_or(inst);
    let detail = format!(
        "Placed child `{inst}` ({shown_as}) at ({}, {}) nm, rot={rotation}°, mirror={}.",
        xf.x, xf.y, xf.mirror
    );
    ChildBoundaryScene {
        instance: inst.to_owned(),
        row: child.placement.row.clone(),
        target_label,
        top_cell,
        x: xf.x,
        y: xf.y,
        rotation,
        mirror: xf.mirror,
        local_origin_p: child.local_origin_p(),
        l_outline: child.l_outline,
        p_outline: child.p_outline,
        selection_key: SelectionIdentity::new(inst, "instance", inst),
        abutting_edges: child_abutting_edges(child),
        landmarks: child_landmarks(child),
        port_groups,
        ports,
        has_warning: any_violated || !marks.detail_indicators.is_empty(),
        continued_routes: marks.continued_routes,
        detail_indicators: marks.detail_indicators,
        inspector: InspectorFields {
            rule: "child_boundary".to_owned(),
            source: String::new(),
            owner: inst.to_owned(),
            units: "nm".to_owned(),
            status: status.to_owned(),
            detail,
        },
    }
}

/// The edges that a child's own guarantees abut, as it is placed, each once.
fn child_abutting_edges(child: &PlacedChild<'_>) -> Vec<ChildAbuttingEdge> {
    let inst = child.inst;
    let xf = child.placement.prop_xf;
    let abutted = child
        .iface
        .guarantees
        .iter()
        .filter_map(|g| match &g.kind {
            Some(guarantee::Kind::Abutment(abut)) => Some(&abut.edges),
            _ => None,
        })
        .flatten()
        .filter_map(|e| {
            let edge = e.as_known()?;
            let t_edge = transform_edge(edge, xf.rotation, xf.mirror);
            Some((edge_name(edge)?, t_edge, edge_name(t_edge)?))
        });
    let mut edges: Vec<ChildAbuttingEdge> = Vec::new();
    for (orig_ename, t_edge, ename) in abutted {
        if edges.iter().any(|seen| seen.edge == ename) {
            continue;
        }
        let status = child.own_status();
        edges.push(ChildAbuttingEdge {
            edge: ename.to_owned(),
            l_line: rect_edge_line_f64(child.l_outline, t_edge),
            p_line: outline_edge_line(child.placement.prop_outline_nm, t_edge)
                .unwrap_or(child.p_outline),
            status: status.clone(),
            selection_key: SelectionIdentity::guarantee(inst, &format!("abut:{orig_ename}")),
            inspector: InspectorFields {
                rule: "abutment".to_owned(),
                source: String::new(),
                owner: inst.to_owned(),
                units: String::new(),
                status,
                detail: format!("Child `{inst}` abutting {ename} edge (transformed)."),
            },
        });
    }
    edges
}

/// Transformed child landmarks with `line_at` ticks.
fn child_landmarks(child: &PlacedChild<'_>) -> Vec<ChildLandmarkItem> {
    let requested_nm_by_landmark: BTreeMap<&str, i64> = child
        .iface
        .guarantees
        .iter()
        .filter_map(|g| match &g.kind {
            Some(guarantee::Kind::PublishedPosition(pos)) => {
                Some((pos.landmark.as_str(), pos.coordinate_nm))
            }
            _ => None,
        })
        .collect();
    child
        .iface
        .landmarks
        .iter()
        .map(|lm| {
            let requested_nm = requested_nm_by_landmark.get(lm.name.as_str()).copied();
            build_child_landmark(child, lm, requested_nm)
        })
        .collect()
}

/// One of a child's landmarks as it is placed, with its tick where the child
/// publishes it at `requested_nm`.
fn build_child_landmark(
    child: &PlacedChild<'_>,
    lm: &Landmark,
    requested_nm: Option<i64>,
) -> ChildLandmarkItem {
    let inst = child.inst;
    let axis = lm.axis.as_known().unwrap_or(Axis::AXIS_UNSPECIFIED);
    let (t_axis, t_qnm) =
        transform_landmark_qnm(axis, lm.coordinate_quarter_nm, child.placement.prop_xf);
    let axis_str = axis_name(t_axis);
    let coord_nm = t_qnm as f64 / 4.0;
    let outline_nm = child.placement.prop_outline_nm;
    let p_line = landmark_line_in_outline(outline_nm, t_axis, t_qnm).unwrap_or(child.p_outline);
    let l_line = child_landmark_logical_line(child, &lm.name, t_axis, coord_nm);
    let promised_coincident = child
        .l_child
        .is_some_and(|c| c.promised_coincident_landmarks.contains(&lm.name));
    let status = child.own_status();

    let published_position = requested_nm.map(|requested_nm| {
        let local_origin_p = child.local_origin_p();
        ChildLineAtTick {
            requested_nm,
            requested_quarter_nm: requested_nm.saturating_mul(4),
            actual_quarter_nm: t_qnm,
            actual_nm: coord_nm,
            local_origin_p,
            l_tick: middle_of(l_line),
            p_tick: landmark_tick_point(outline_nm, t_axis, t_qnm, local_origin_p)
                .unwrap_or_else(|| middle_of(p_line)),
            status: status.clone(),
            selection_key: SelectionIdentity::guarantee(inst, &line_at_key(&lm.name)),
            inspector: InspectorFields {
                rule: "line_at".to_owned(),
                source: String::new(),
                owner: inst.to_owned(),
                units: "nm".to_owned(),
                status: status.clone(),
                detail: format!(
                    "Child `{inst}` line_at `{}`: local {requested_nm} nm, placed {coord_nm} nm.",
                    lm.name
                ),
            },
        }
    });
    ChildLandmarkItem {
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
            owner: inst.to_owned(),
            units: "quarter_nm".to_owned(),
            status,
            detail: format!(
                "{axis_str} landmark `{inst}.{}` at {coord_nm} nm{}.",
                lm.name,
                if promised_coincident {
                    " (promised axis coincidence)"
                } else {
                    ""
                }
            ),
        },
    }
}

/// The line across a child's logical outline of its landmark `name`, placed on
/// `axis` at `coord_nm`: where the logical placement solved it, else in
/// proportion.
fn child_landmark_logical_line(
    child: &PlacedChild<'_>,
    name: &str,
    axis: Axis,
    coord_nm: f64,
) -> [f64; 4] {
    let (l, p) = (child.l_outline, child.p_outline);
    match axis {
        Axis::AXIS_VERTICAL => {
            let lx = child
                .l_child
                .and_then(|c| c.v_landmark_lx.get(name).copied())
                .unwrap_or_else(|| interp_in_span(coord_nm, p[0], p[2], l[0], l[2]));
            [lx, l[1], lx, l[3]]
        }
        Axis::AXIS_HORIZONTAL => {
            let ly = child
                .l_child
                .and_then(|c| c.h_landmark_ly.get(name).copied())
                .unwrap_or_else(|| interp_in_span(coord_nm, p[1], p[3], l[1], l[3]));
            [l[0], ly, l[2], ly]
        }
        Axis::AXIS_UNSPECIFIED => l,
    }
}

fn middle_of(r: [f64; 4]) -> [f64; 2] {
    [(r[0] + r[2]) * 0.5, (r[1] + r[3]) * 0.5]
}

/// Builds child ports & sites in schematic / authored order (stable under
/// reflection & rotation!), and the feeds that each port misses.
fn build_child_ports<'a>(
    child: &PlacedChild<'a>,
    marks: &mut BoundaryMarks,
) -> (Vec<ChildPortItem>, MissingFeedsByPort<'a>) {
    let reqs_by_port = requirements_by_port(child.iface);
    let mut ports = Vec::with_capacity(child.iface.ports.len());
    let mut missing_feeds = MissingFeedsByPort::new();
    for port in &child.iface.ports {
        let reqs = reqs_by_port
            .get(port.name.as_str())
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let (item, missing) = build_child_port(child, port, reqs, marks);
        ports.push(item);
        missing_feeds
            .entry(port.name.as_str())
            .or_default()
            .extend(missing);
    }
    (ports, missing_feeds)
}

fn build_child_port<'a>(
    child: &PlacedChild<'a>,
    port: &'a InterfacePort,
    reqs: &[&Requirement],
    marks: &mut BoundaryMarks,
) -> (ChildPortItem, Vec<MissingFeedItem>) {
    let inst = child.inst;
    let parent_net = child
        .placement
        .parent_net_by_port
        .get(&port.name)
        .cloned()
        .unwrap_or_default();

    // Evaluate parent integration entries for this child port.
    let report_entries = child
        .scene
        .inputs
        .interface_report
        .map_or(&[][..], |r| r.entries.as_slice());
    let entries = collect_child_port_report_entries(report_entries, inst, &port.name, &parent_net);
    let policy_rows = build_child_policy_rows(
        inst,
        port,
        &parent_net,
        reqs,
        &entries,
        child.report_checked(),
    );
    let obligation_status =
        derive_child_obligation_status(&policy_rows, &entries, child.report_checked());
    let bound = BoundPort {
        port,
        parent_net,
        entries,
        obligation_status,
    };

    let sites: Vec<ChildSiteItem> = port
        .sites
        .iter()
        .map(|site| build_child_site(child, &bound, site, marks))
        .collect();
    let missing_feeds = child_port_missing_feeds(inst, &bound, &policy_rows, &sites);

    let BoundPort {
        parent_net,
        obligation_status,
        ..
    } = bound;
    let detail = if parent_net.is_empty() {
        format!(
            "Child port `{inst}.{}` (unconnected, status: {obligation_status}).",
            port.name
        )
    } else {
        format!(
            "Child port `{inst}.{}` -> parent net `{parent_net}` (status: {obligation_status}).",
            port.name
        )
    };
    let item = ChildPortItem {
        child_port: port.name.clone(),
        parent_net_index: child.net_index.get(&parent_net).copied(),
        parent_net,
        group: port.group.clone(),
        can_leave_open: port.can_leave_open,
        single_unnamed_site: port.single_unnamed_site,
        selection_key: SelectionIdentity::port(inst, &port.name),
        obligation_status: obligation_status.clone(),
        sites,
        policy_rows,
        inspector: InspectorFields {
            rule: "child_port".to_owned(),
            source: String::new(),
            owner: inst.to_owned(),
            units: String::new(),
            status: obligation_status,
            detail,
        },
    };
    (item, missing_feeds)
}

/// The feeds that a child's port misses where its obligation is violated: its
/// violated sites', or where none is, the first required site's without an
/// attachment, or where each has one, its first site's.
fn child_port_missing_feeds(
    inst: &str,
    bound: &BoundPort<'_>,
    policy_rows: &[FeedPolicyRow],
    sites: &[ChildSiteItem],
) -> Vec<MissingFeedItem> {
    if bound.obligation_status != "violated" {
        return Vec::new();
    }
    let port = &bound.port.name;
    let detail = policy_rows
        .iter()
        .find(|r| r.status == "violated")
        .map(|r| r.inspector.detail.clone())
        .unwrap_or_else(|| format!("{inst}.{port} violated"));
    let mut site_keys: Vec<&str> = sites
        .iter()
        .filter(|s| s.status == "violated")
        .map(|s| s.key.as_str())
        .collect();
    if site_keys.is_empty() {
        let unfed = sites
            .iter()
            .find(|s| !s.optional_site && s.attachments.is_empty())
            .or_else(|| sites.first());
        site_keys.push(unfed.map_or("", |s| s.key.as_str()));
    }
    site_keys
        .into_iter()
        .map(|site_key| MissingFeedItem {
            instance: inst.to_owned(),
            port: port.clone(),
            site_key: site_key.to_owned(),
            detail: detail.clone(),
            selection_key: SelectionIdentity::site(inst, port, site_key),
        })
        .collect()
}

fn build_child_site<'a>(
    child: &PlacedChild<'a>,
    bound: &BoundPort<'_>,
    site: &'a Site,
    marks: &mut BoundaryMarks,
) -> ChildSiteItem {
    let inst = child.inst;
    let port = bound.port;
    let xf = child.placement.prop_xf;
    let placed = PlacedSite::new(child, port, site);
    let display_name = format_site_display(&port.name, &site.key);
    let selection_key = SelectionIdentity::site(inst, &port.name, &site.key);
    let p_loops = region_loops_f64(&placed.rects);

    // Flag nonrectangular cavity/notch geometry (e.g. U-shape or
    // hollow frame) for physical-scale detail inspection if Logical
    // simplifies it to a box.
    if is_nonrectangular_with_cavity(&placed.rects, &p_loops)
        && let Some(p_box) = placed.p_bounds
    {
        marks.detail_indicators.push(PhysicalDetailIndicator {
            kind: "cavity_geometry".to_owned(),
            label: format!(
                "Site `{inst}.{display_name}` has nonrectangular cavity/notch geometry; inspect at physical scale."
            ),
            p_box,
            l_anchor: placed.l_anchor,
            selection_keys: vec![selection_key.clone()],
        });
    }

    let attachments = collect_site_attachments(child, bound, &placed);
    let (designated, offered_edges) = build_child_strip(child, bound, &placed, marks);
    let origins = child_site_origins(inst, site);

    // Label text distinguishing child-local pin name from parent net name,
    // plus automatic leader/inspector deconfliction when labels compete.
    let label_text = if bound.parent_net.is_empty() || bound.parent_net == port.name {
        display_name.clone()
    } else {
        format!("{display_name} ({})", bound.parent_net)
    };
    let (label_placement, leader_l) = marks.place_label(placed.l_anchor);

    let status = child_site_status(child, bound, site, !attachments.is_empty());
    let detail = child_site_detail(inst, bound, site, &attachments, &origins);
    ChildSiteItem {
        key: site.key.clone(),
        display_name,
        layer: site.layer.clone(),
        optional_site: site.optional_site,
        access_role: site_access_role(site).to_owned(),
        straight_orientation: axis_name(transform_axis(
            site.straight_orientation
                .as_known()
                .unwrap_or(Axis::AXIS_UNSPECIFIED),
            xf.rotation,
        ))
        .to_owned(),
        selection_key,
        p_loops,
        p_hit_rects: placed.rects.iter().copied().map(rect_i64_to_f64).collect(),
        p_bounds: placed.p_bounds,
        p_anchor: interior_anchor(&placed.rects),
        l_box: placed.l_box,
        l_anchor: placed.l_anchor,
        designated,
        incidental_edge_sides: incidental_edges_for_rects(
            &placed.rects,
            child.placement.prop_outline_nm,
            &offered_edges,
        ),
        origins,
        unoccupied_metal_present: site_has_unoccupied_metal(&placed.rects, &attachments),
        attachments,
        label_text,
        label_placement: label_placement.to_owned(),
        label_l: placed.l_anchor,
        leader_l,
        status: status.clone(),
        inspector: InspectorFields {
            rule: site_rule(site).to_owned(),
            source: String::new(),
            owner: inst.to_owned(),
            units: "nm".to_owned(),
            status,
            detail,
        },
    }
}

/// The sites of a child's own children that one of its sites is of, each under
/// its path from the parent.
fn child_site_origins(inst: &str, site: &Site) -> Vec<SiteOriginItem> {
    site.origins
        .iter()
        .map(|o| {
            let nested_occ = if o.instance.is_empty() {
                inst.to_owned()
            } else {
                format!("{inst}/{}", o.instance)
            };
            SiteOriginItem {
                instance: o.instance.clone(),
                port: o.port.clone(),
                site_key: o.site_key.clone(),
                selection_key: SelectionIdentity::site(&nested_occ, &o.port, &o.site_key),
            }
        })
        .collect()
}

/// The status of one site of a child's port: its own violation, else its
/// port's, which under a violated port is what the site itself shows.
fn child_site_status(
    child: &PlacedChild<'_>,
    bound: &BoundPort<'_>,
    site: &Site,
    has_attachments: bool,
) -> String {
    let violated = bound.entries.iter().any(|e| {
        entry_violates_child_site(
            e,
            child.inst,
            &bound.port.name,
            site,
            bound.port.single_unnamed_site,
            has_attachments,
        )
    });
    if violated {
        "violated".to_owned()
    } else if bound.obligation_status != "violated" {
        bound.obligation_status.clone()
    } else if has_attachments {
        "satisfied_locally".to_owned()
    } else if child.report_checked() {
        "passed".to_owned()
    } else {
        "unchecked".to_owned()
    }
}

fn child_site_detail(
    inst: &str,
    bound: &BoundPort<'_>,
    site: &Site,
    attachments: &[ChildSiteAttachment],
    origins: &[SiteOriginItem],
) -> String {
    let mut parts = vec![format!(
        "Child site `{inst}.{}` on `{}`",
        format_site_display(&bound.port.name, &site.key),
        site.layer
    )];
    if bound.parent_net.is_empty() {
        parts.push("unconnected".to_owned());
    } else {
        parts.push(format!("parent net `{}`", bound.parent_net));
    }
    if site.optional_site {
        parts.push("extra access".to_owned());
    }
    if attachments.is_empty() {
        parts.push("no parent attachment".to_owned());
    } else {
        let cuts: u32 = attachments.iter().map(|a| a.cut_count).sum();
        parts.push(format!(
            "{} attachment(s), {cuts} cut(s)",
            attachments.len()
        ));
    }
    if !origins.is_empty() {
        parts.push(format_origins(origins));
    }
    parts.join("; ")
}

/// Transforms a site's designated conductor strip & mating/continuable ends,
/// and traces continued routes on continuable ends. Gives with the strip the
/// edges of the placed child that it offers an end on.
fn build_child_strip(
    child: &PlacedChild<'_>,
    bound: &BoundPort<'_>,
    placed: &PlacedSite<'_>,
    marks: &mut BoundaryMarks,
) -> (Option<ChildDesignatedStrip>, BTreeSet<i32>) {
    let site = placed.site;
    let xf = child.placement.prop_xf;
    let mut offered_edges: BTreeSet<i32> = BTreeSet::new();
    let Some(d) = site
        .designated
        .as_option()
        .filter(|d| d.x0 < d.x1 && d.y0 < d.y1)
    else {
        return (None, offered_edges);
    };
    let strip = xf.rect_i64([d.x0, d.y0, d.x1, d.y1]);
    let orientation = transform_axis(
        d.orientation.as_known().unwrap_or(Axis::AXIS_UNSPECIFIED),
        xf.rotation,
    );
    let width_nm = strip_width_nm(strip, orientation);
    let mut mating_ends = Vec::with_capacity(d.mating_ends.len());
    for end in &d.mating_ends {
        let Some(orig_edge) = end.side.as_known() else {
            continue;
        };
        let edge = transform_edge(orig_edge, xf.rotation, xf.mirror);
        let (Some(orig_ename), Some(side)) = (edge_name(orig_edge), edge_name(edge)) else {
            continue;
        };
        offered_edges.insert(edge as i32);
        let placed_end = PlacedEnd {
            side,
            out_dir: edge_outward_dir(edge),
            strip,
            width_nm,
        };
        let continued = end
            .continuable
            .then(|| trace_continued_route(child, bound, placed, &placed_end))
            .flatten();
        let used_by_parent = continued.is_some()
            || parent_uses_mating_end(
                strip_end_segment(strip, edge),
                placed_end.out_dir,
                &site.layer,
                &bound.parent_net,
                child.parent_shapes,
            );
        marks.continued_routes.extend(continued);

        let key = mating_offer_key(&bound.port.name, &site.key, orig_ename);
        let status = guarantee_status(bound.entries.iter().copied().find(|e| e.key == key));
        let rule = mating_rule(end.continuable);
        mating_ends.push(ChildMatingEndItem {
            side: side.to_owned(),
            continuable: end.continuable,
            outward_direction: placed_end.out_dir,
            l_end_segment: rect_edge_line_f64(placed.l_box, edge),
            p_end_segment: strip_end_segment(strip, edge),
            width_nm,
            used_by_parent,
            status: status.clone(),
            selection_key: SelectionIdentity::guarantee(child.inst, &key),
            inspector: InspectorFields {
                rule: rule.to_owned(),
                source: String::new(),
                owner: child.inst.to_owned(),
                units: "nm".to_owned(),
                status,
                detail: format!(
                    "{} {rule} end on `{}.{}` ({side}, {}, {width_nm} nm).",
                    if used_by_parent { "Used" } else { "Offered" },
                    child.inst,
                    format_site_display(&bound.port.name, &site.key),
                    site.layer,
                ),
            },
        });
    }
    let designated = ChildDesignatedStrip {
        orientation: axis_name(orientation).to_owned(),
        layer: site.layer.clone(),
        p_rect: rect_i64_to_f64(strip),
        width_nm,
        mating_ends,
    };
    (Some(designated), offered_edges)
}

/// A mating or continuable end of a placed child's designated strip.
struct PlacedEnd {
    side: &'static str,
    out_dir: [i8; 2],
    strip: [i64; 4],
    width_nm: i64,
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
    binding: Option<&PlacedInstanceBinding>,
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

/// The feed policy rows of a child's port `cport`, each with what the parent's
/// report, by the entries that bear on the port, says of it.
fn build_child_policy_rows(
    inst: &str,
    cport: &InterfacePort,
    parent_net: &str,
    reqs: &[&Requirement],
    occ_entries: &[&InterfaceCheckEntry],
    report_checked: bool,
) -> Vec<FeedPolicyRow> {
    authored_policy_rows(inst, cport, reqs, |_| RowOrigin::child(inst, &cport.name))
        .into_iter()
        .map(|row| {
            let summary =
                summarize_child_row(inst, cport, &row.site_keys, occ_entries, report_checked);
            let status = &summary.status;
            let first = summary.diagnostics.first();
            let source = first
                .map(|d| d.declaring_location.clone())
                .unwrap_or_default();
            let detail = first.map(|d| d.message.clone()).unwrap_or_else(|| {
                let port = format!("{inst}.{}", cport.name);
                match row.form {
                    "implicit_sole" => {
                        format!("Child obligation `{port}` (parent net `{parent_net}`): {status}.")
                    }
                    "whole_forward" => format!(
                        "Child whole-forward obligation `{port}` (`{}`): {status}.",
                        row.label
                    ),
                    _ => format!(
                        "Child obligation `{port}` `{}` (parent net `{parent_net}`): {status}.",
                        row.label
                    ),
                }
            });
            row.reported(summary, inst, source, detail)
        })
        .collect()
}

/// The parent-context status of one requirement row of a child's port, on the
/// sites `site_keys`, and what the report's entries say of it.
fn summarize_child_row(
    inst: &str,
    cport: &InterfacePort,
    site_keys: &[String],
    occ_entries: &[&InterfaceCheckEntry],
    report_checked: bool,
) -> RowSummary {
    let key_set: BTreeSet<&str> = site_keys.iter().map(String::as_str).collect();
    let row_branches: BTreeSet<String> = site_keys
        .iter()
        .map(|k| format_child_site_branch(inst, &cport.name, k))
        .collect();
    let mut summary = RowSummary::default();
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
        summary.add_entry(e, |ev| {
            ev.instance == inst
                && ev.port == cport.name
                && (key_set.is_empty() || key_set.contains(ev.site_key.as_str()))
        });
    }

    summary.status = match best_status {
        Some(st) => status_name(Some(st)),
        None if report_checked => "satisfied_locally".to_owned(),
        None => "unchecked".to_owned(),
    };
    summary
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

/// The parent's via metal on a site of the parent's net: the pads on the
/// site's layer, and the cuts, each with its layer.
struct SiteVias<'a> {
    pads: Vec<[f64; 4]>,
    /// Only the cuts that land on the site's own layer attach to it: a `via1`
    /// cut under an `m3` site joins `m1` to `m2`, whatever it overlaps.
    cuts: Vec<([f64; 4], &'a str)>,
}

impl<'a> SiteVias<'a> {
    fn collect(child: &PlacedChild<'a>, parent_net: &str, placed: &PlacedSite<'_>) -> Self {
        let layer = &placed.site.layer;
        let mut vias = Self {
            pads: Vec::new(),
            cuts: Vec::new(),
        };
        if parent_net.is_empty() {
            return vias;
        }
        for sh in child.parent_shapes {
            if sh.net != parent_net
                || !placed
                    .rects
                    .iter()
                    .any(|&sr| rects_overlap_i64(sr, sh.rect))
            {
                continue;
            }
            if sh.is_via_cut {
                if cut_joins_layer(child.scene.inputs.pdk_layers, sh.layer, layer) {
                    vias.cuts.push((rect_i64_to_f64(sh.rect), sh.layer));
                }
            } else if sh.is_via_pad && sh.layer == layer {
                vias.pads.push(rect_i64_to_f64(sh.rect));
            }
        }
        vias
    }

    /// Those of the vias that overlap or touch `p_rect`.
    fn at(&self, p_rect: [f64; 4]) -> Self {
        Self {
            pads: self
                .pads
                .iter()
                .copied()
                .filter(|&pr| rects_overlap_f64_or_touch(pr, p_rect))
                .collect(),
            cuts: self
                .cuts
                .iter()
                .copied()
                .filter(|&(cr, _)| rects_overlap_f64_or_touch(cr, p_rect))
                .collect(),
        }
    }

    fn cut_rects(&self) -> Vec<[f64; 4]> {
        self.cuts.iter().map(|&(r, _)| r).collect()
    }

    fn cut_layers(&self) -> Vec<String> {
        self.cuts
            .iter()
            .map(|&(_, layer)| layer.to_owned())
            .collect()
    }
}

/// Collects actual parent attachments (pads, cuts, wire touches)
/// separately from unoccupied site metal, placing each
/// attachment's logical marker at its actual via/wire anchor.
fn collect_site_attachments(
    child: &PlacedChild<'_>,
    bound: &BoundPort<'_>,
    placed: &PlacedSite<'_>,
) -> Vec<ChildSiteAttachment> {
    let vias = SiteVias::collect(child, &bound.parent_net, placed);
    let reported = reported_site_attachments(child, bound, placed, &vias);
    if !reported.is_empty() || child.report_checked() || bound.parent_net.is_empty() {
        return reported;
    }
    inferred_site_attachment(child, &bound.parent_net, placed, &vias)
        .into_iter()
        .collect()
}

/// Authoritative attachment events from InterfaceReport (deduplicated
/// across multiple entries sharing the same net attachment list).
fn reported_site_attachments(
    child: &PlacedChild<'_>,
    bound: &BoundPort<'_>,
    placed: &PlacedSite<'_>,
    vias: &SiteVias<'_>,
) -> Vec<ChildSiteAttachment> {
    let mut out: Vec<ChildSiteAttachment> = Vec::new();
    let mut seen_events: BTreeSet<(&str, &str, [i64; 4], u32)> = BTreeSet::new();
    for ev in bound.entries.iter().flat_map(|e| &e.attachment_events) {
        if ev.instance != child.inst || ev.port != bound.port.name || ev.site_key != placed.site.key
        {
            continue;
        }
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
        let landing = (ev.cut_count > 0).then(|| vias.at(p_rect));
        out.push(ChildSiteAttachment {
            kind: if landing.is_some() {
                "via"
            } else {
                "wire_touch"
            }
            .to_owned(),
            layer: ev.layer.clone(),
            parent_net: ev.parent_net.clone(),
            p_rect,
            l_point: attachment_logical_point(child.scene, placed, p_rect),
            cut_count: ev.cut_count,
            cut_rects: landing
                .as_ref()
                .map(SiteVias::cut_rects)
                .unwrap_or_default(),
            cut_layers: landing
                .as_ref()
                .map(SiteVias::cut_layers)
                .unwrap_or_default(),
            pad_rects: landing.map(|vias| vias.pads).unwrap_or_default(),
        });
    }
    out
}

/// Fallback without a checked InterfaceReport (none, or an unchecked
/// legacy or external-GDS projection): infer actual parent via pads/cuts
/// or touching parent wires from Drawn / DrawingBindings. Under a checked
/// report the checker's events are the site's attachments, and a site
/// with none has none: a landing that the checker rejected (`via_landing`)
/// still overlaps the site.
fn inferred_site_attachment(
    child: &PlacedChild<'_>,
    parent_net: &str,
    placed: &PlacedSite<'_>,
    vias: &SiteVias<'_>,
) -> Option<ChildSiteAttachment> {
    let layer = &placed.site.layer;
    let via_metal = vias.pads.iter().chain(vias.cuts.iter().map(|(r, _)| r));
    let via_box = via_metal.copied().reduce(|a, r| {
        [
            a[0].min(r[0]),
            a[1].min(r[1]),
            a[2].max(r[2]),
            a[3].max(r[3]),
        ]
    });
    let (kind, p_rect) = if let Some(via_box) = via_box {
        ("via", via_box)
    } else {
        let wire = child.parent_shapes.iter().find(|sh| {
            sh.net == parent_net
                && sh.layer == layer
                && !sh.is_via_cut
                && !sh.is_via_pad
                && placed
                    .rects
                    .iter()
                    .any(|&sr| rects_touch_or_overlap_i64(sr, sh.rect))
        })?;
        ("wire_touch", rect_i64_to_f64(wire.rect))
    };
    Some(ChildSiteAttachment {
        kind: kind.to_owned(),
        layer: layer.clone(),
        parent_net: parent_net.to_owned(),
        p_rect,
        l_point: attachment_logical_point(child.scene, placed, p_rect),
        cut_count: vias.cuts.len() as u32,
        pad_rects: vias.pads.clone(),
        cut_rects: vias.cut_rects(),
        cut_layers: vias.cut_layers(),
    })
}

/// Where the attachment that lands on `p_rect` of a site stands in Logical.
fn attachment_logical_point(
    scene: &SceneInput<'_>,
    placed: &PlacedSite<'_>,
    p_rect: [f64; 4],
) -> [f64; 2] {
    let &PlacedSite {
        p_bounds,
        l_box,
        l_anchor,
        contacts: matched_contacts,
        ..
    } = placed;
    let (graph, logical) = (scene.graph, &scene.logical);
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
                if has_rect && let Some(&(px, py)) = scene.prop_points.get(nname) {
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
        for &sr in &placed.rects {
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
fn trace_continued_route(
    child: &PlacedChild<'_>,
    bound: &BoundPort<'_>,
    placed: &PlacedSite<'_>,
    end: &PlacedEnd,
) -> Option<ContinuedRouteItem> {
    let inst = child.inst;
    let child_port = &bound.port.name;
    let parent_net = &bound.parent_net;
    let Site {
        key: site_key,
        layer,
        ..
    } = placed.site;
    let &PlacedEnd {
        side,
        out_dir,
        strip: t_strip,
        width_nm,
    } = end;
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

    let SceneInput {
        graph,
        logical,
        prop_points,
        prop_pins,
        ..
    } = child.scene;
    let start = continuation_start(child, bound, placed, expected_dir, end_edge)?;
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
                _ => child
                    .parent_shapes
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
        child_port: child_port.clone(),
        site_key: site_key.clone(),
        side: side.to_owned(),
        layer: layer.clone(),
        parent_net: parent_net.clone(),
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
fn continuation_start<'a>(
    child: &PlacedChild<'a>,
    bound: &BoundPort<'_>,
    placed: &PlacedSite<'_>,
    expected_dir: segment::Direction,
    end_edge: [i64; 4],
) -> Option<ContinuationStart<'a>> {
    let graph: &'a Graph = child.scene.graph;
    let prop_points = &child.scene.prop_points;
    let matched_contacts = placed.contacts;
    let Site {
        key: site_key,
        layer,
        ..
    } = placed.site;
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
        let port_suffix = format!(".{}.{}", child.inst, bound.port.name);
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
            s.layer == *layer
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
