// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Physical interface scene builder: converts a block's [`PhysicalInterface`]
//! (plus optional private [`DrawingBindings`] and [`InterfaceReport`]) into a
//! typed, self-contained [`InterfaceScene`] ready for Interface-mode rendering,
//! inspection, and stable cross-view selection.
//!
//! Also provides exact canonical-slab orthogonal geometry helpers (union loops,
//! seam suppression, hole/notch preservation, exact hit testing, and integer
//! transforms) reused by placed child boundaries in Logical and Proportional
//! scenes.

use std::collections::{BTreeMap, BTreeSet};

use circuit_rust_proto::ledare::port;
use expansion_rust_proto::ledare::stick::{
    AuthoredInterface, AuthoredLine, AuthoredLineSource, authored_line, authored_line_source,
};
use physical_interface_rust_proto::ledare::{
    AttachmentEvent, Axis, CanonicalRegion, ConnectForm, ContributionKind, Counterexample,
    DrawingBindings, InterfaceCheckEntry, InterfaceCheckEntryKind, InterfaceCheckStatus,
    InterfaceDiagnostic, InterfacePort, InterfaceReport, PhysicalInterface, Requirement, Site,
    SourceLocation, guarantee, requirement, requirement_origin,
};
use serde::{Deserialize, Serialize};

use super::mask::CellTransform;
use crate::union;

/// Stable selection identity preserved across Interface, Logical, Proportional,
/// Mask, reflection, drill-down, and return.
///
/// Landmarks (`resource_kind = "landmark"`) stay distinct from ports (`"port"`)
/// and sites (`"site"`) of the same name. Requirements are keyed by form and
/// sorted site keys while their display list preserves authored order.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectionIdentity {
    pub occurrence_path: String,
    pub resource_kind: String,
    pub public_key: String,
}

impl SelectionIdentity {
    #[must_use]
    pub fn new(occurrence_path: &str, resource_kind: &str, public_key: impl Into<String>) -> Self {
        Self {
            occurrence_path: occurrence_path.to_owned(),
            resource_kind: resource_kind.to_owned(),
            public_key: public_key.into(),
        }
    }

    #[must_use]
    pub fn port_group(occurrence_path: &str, group: &str) -> Self {
        Self::new(occurrence_path, "port_group", group)
    }

    #[must_use]
    pub fn port(occurrence_path: &str, port: &str) -> Self {
        Self::new(occurrence_path, "port", port)
    }

    #[must_use]
    pub fn site(occurrence_path: &str, port: &str, site_key: &str) -> Self {
        let key = if site_key.is_empty() {
            port.to_owned()
        } else {
            format!("{port}:{site_key}")
        };
        Self::new(occurrence_path, "site", key)
    }

    #[must_use]
    pub fn landmark(occurrence_path: &str, name: &str) -> Self {
        Self::new(occurrence_path, "landmark", name)
    }

    #[must_use]
    pub fn guarantee(occurrence_path: &str, key: &str) -> Self {
        Self::new(occurrence_path, "guarantee", key)
    }

    #[must_use]
    pub fn requirement(
        occurrence_path: &str,
        port: &str,
        canonical_form: &str,
        site_keys: &[String],
        whole_forward_origin: Option<(&str, &str)>,
    ) -> Self {
        let mut sorted: Vec<String> = site_keys.to_vec();
        sorted.sort();
        sorted.dedup();
        let key = match whole_forward_origin {
            Some((inst, child_port)) => {
                format!(
                    "{port}:{canonical_form}:{inst}.{child_port}:{}",
                    sorted.join(",")
                )
            }
            None => format!("{port}:{canonical_form}:{}", sorted.join(",")),
        };
        Self::new(occurrence_path, "requirement", key)
    }
}

/// Color-independent textual inspector metadata attached to every inspectable
/// interface resource, guarantee, policy row, and diagnostic.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectorFields {
    pub rule: String,
    pub source: String,
    pub owner: String,
    pub units: String,
    pub status: String,
    pub detail: String,
}

/// Formatted diagnostic entry carried into the Interface scene.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InterfaceDiagnosticItem {
    pub key: String,
    pub rule: String,
    pub status: String,
    pub message: String,
    pub declaring_location: String,
    pub using_location: String,
    pub occurrence_path: String,
    pub port: String,
    pub site_key: String,
}

/// Measured witness (requested vs actual value with units).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeasuredWitnessItem {
    pub label: String,
    pub unit: String,
    pub actual: i64,
    pub requested: i64,
    pub detail: String,
}

/// Actual parent attachment event recorded on a site.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentEventItem {
    pub instance: String,
    pub port: String,
    pub site_key: String,
    pub layer: String,
    pub rect: [f64; 4],
    pub cut_count: u32,
    pub parent_net: String,
    pub pad_rects: Vec<[f64; 4]>,
    pub cut_rects: Vec<[f64; 4]>,
    /// The cut layer of each of `cut_rects`, in its order.
    pub cut_layers: Vec<String>,
}

/// Counterexample hookup showing how a permitted parent connection leaves an
/// internal branch unfed.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CounterexampleItem {
    pub description: String,
    pub connected_sites: Vec<String>,
    pub unfed_branches: Vec<String>,
}

/// One abutting outline edge drawn as a second outline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AbuttingEdgeItem {
    pub edge: String,
    pub line: Option<[f64; 4]>,
    pub status: String,
    pub selection_key: SelectionIdentity,
    pub inspector: InspectorFields,
}

/// Shared-source highlight linking a landmark to a port site strictly from
/// `DrawingBindings` provenance (never inferred from matching names).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedSourceLink {
    pub port: String,
    pub site_key: String,
    pub handle: String,
    pub selection_key: SelectionIdentity,
}

/// `line_at` guarantee tick drawn on its named landmark relative to the local
/// origin, showing requested vs actual coordinates and check status.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineAtTickItem {
    pub requested_nm: i64,
    pub requested_quarter_nm: i64,
    pub actual_quarter_nm: i64,
    pub actual_nm: f64,
    pub local_origin_nm: [f64; 2],
    pub tick_point: Option<[f64; 2]>,
    pub status: String,
    pub selection_key: SelectionIdentity,
    pub diagnostics: Vec<InterfaceDiagnosticItem>,
    pub inspector: InspectorFields,
}

/// Named axis/line landmark rendered as a dashed line with optional `line_at`
/// tick and provenance-only shared-source highlights.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InterfaceLandmarkItem {
    pub name: String,
    pub axis: String,
    pub coordinate_quarter_nm: i64,
    pub coordinate_nm: f64,
    pub line: Option<[f64; 4]>,
    pub selection_key: SelectionIdentity,
    pub published_position: Option<LineAtTickItem>,
    pub shared_sources: Vec<SharedSourceLink>,
    pub inspector: InspectorFields,
}

/// Offered mating or continuable end on a designated conductor strip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatingEndMarkItem {
    pub side: String,
    pub continuable: bool,
    pub outward_direction: [i8; 2],
    pub end_segment: [f64; 4],
    pub width_nm: i64,
    pub used_by_parent: bool,
    pub status: String,
    pub selection_key: SelectionIdentity,
    pub inspector: InspectorFields,
}

/// Designated conductor strip supporting mating and/or continuation ends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesignatedStripItem {
    pub orientation: String,
    pub layer: String,
    pub rect: [f64; 4],
    pub width_nm: i64,
    pub mating_ends: Vec<MatingEndMarkItem>,
}

/// Direct child site origin contributing to a forwarded or unioned site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteOriginItem {
    pub instance: String,
    pub port: String,
    pub site_key: String,
    pub selection_key: SelectionIdentity,
}

/// One physical access site belonging to an [`InterfacePortItem`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InterfaceSiteItem {
    pub key: String,
    pub display_name: String,
    pub layer: String,
    pub optional_site: bool,
    pub access_role: String,
    pub straight_orientation: String,
    pub selection_key: SelectionIdentity,
    /// Exact orthogonal union polygon loops (CCW outer boundaries, CW holes),
    /// preserving cavities and notches while suppressing internal seams.
    pub loops: Vec<Vec<(f64, f64)>>,
    /// Exact canonical slab rectangles in nm for region queries / hit testing.
    pub hit_rects: Vec<[f64; 4]>,
    pub bounds: Option<[f64; 4]>,
    /// Interior representative anchor point guaranteed inside the site metal
    /// (never inside an empty cavity or notch).
    pub anchor: Option<[f64; 2]>,
    pub designated: Option<DesignatedStripItem>,
    /// Outline edges touched by site metal without an offered mating end.
    pub incidental_edge_sides: Vec<String>,
    pub origins: Vec<SiteOriginItem>,
    pub attachments: Vec<AttachmentEventItem>,
    pub status: String,
    pub inspector: InspectorFields,
}

/// Coverage of one required feed choice on a specific side of the outline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SideChoiceCoverage {
    pub choice_label: String,
    pub required_sites: Vec<String>,
    pub offered_sites: Vec<String>,
    pub covered: bool,
}

/// Derived side-coverage summary for one side (`left`, `right`, `top`, `bottom`)
/// of an [`InterfacePortItem`]. Optional sites contribute to no choice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SideCoverageItem {
    pub side: String,
    pub covers_all: bool,
    pub offered_sites: Vec<String>,
    pub choices: Vec<SideChoiceCoverage>,
    pub missing_choices: Vec<String>,
}

/// One feed-policy requirement row grouped under its port.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedPolicyRow {
    pub selection_key: SelectionIdentity,
    pub form: String,
    pub label: String,
    pub requirement_kind_note: String,
    /// Site keys in exact authored display order (`selection_key` sorts them).
    pub site_keys: Vec<String>,
    pub origin_kind: String,
    pub origin_instance: String,
    pub origin_port: String,
    pub status: String,
    pub open_to_parent: bool,
    pub covering_requirements: Vec<String>,
    pub component_paths: Vec<Vec<String>>,
    pub attachments: Vec<AttachmentEventItem>,
    pub counterexample: Option<CounterexampleItem>,
    pub inspector: InspectorFields,
}

/// One schematic port in the Interface scene, in schematic declaration order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InterfacePortItem {
    pub name: String,
    pub group: String,
    pub can_leave_open: bool,
    pub can_leave_open_detail: String,
    pub single_unnamed_site: bool,
    pub selection_key: SelectionIdentity,
    pub sites: Vec<InterfaceSiteItem>,
    pub side_coverage: Vec<SideCoverageItem>,
    pub policy_rows: Vec<FeedPolicyRow>,
    pub unfed_internal_branches: Vec<String>,
    pub status: String,
    pub inspector: InspectorFields,
}

/// Missing feed / violation summary surfaced on a collapsed port group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MissingFeedItem {
    pub instance: String,
    pub port: String,
    pub site_key: String,
    pub detail: String,
    pub selection_key: SelectionIdentity,
}

/// Ordered port group matching the schematic inspector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InterfacePortGroupItem {
    pub name: String,
    pub port_indices: Vec<usize>,
    pub port_names: Vec<String>,
    pub selection_key: SelectionIdentity,
    pub has_warning: bool,
    pub missing_feeds: Vec<MissingFeedItem>,
}

/// Published guarantee entry with check status, witnesses, and inspector text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InterfaceGuaranteeItem {
    pub key: String,
    pub kind: String,
    pub label: String,
    pub status: String,
    pub selection_key: SelectionIdentity,
    pub witnesses: Vec<MeasuredWitnessItem>,
    pub diagnostics: Vec<InterfaceDiagnosticItem>,
    pub inspector: InspectorFields,
}

/// Internal-net check entry from `InterfaceReport` (e.g. parent internal net
/// `busy` visible in Logical/Proportional and omitted from collapsed public
/// boundary).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InternalNetCheckItem {
    pub key: String,
    pub net: String,
    pub status: String,
    pub attachments: Vec<AttachmentEventItem>,
    pub component_paths: Vec<Vec<String>>,
    pub counterexample: Option<CounterexampleItem>,
    pub diagnostics: Vec<InterfaceDiagnosticItem>,
    pub inspector: InspectorFields,
}

/// Complete typed Interface Scene serialized alongside Logical, Proportional,
/// and Mask scenes in `json.rs`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InterfaceScene {
    pub target_label: String,
    pub pdk: String,
    pub top_cell: String,
    pub format_version: u32,
    pub semantics_version: u32,
    pub checked: bool,
    pub passed: Option<bool>,
    pub unchecked: bool,
    pub external_gds_cell: Option<String>,
    /// True when drawing failed and no geometry exists; preserves named
    /// declarations and diagnostics without inventing fake geometry.
    pub declaration_only: bool,
    pub has_geometry: bool,
    /// True when viewing a private subcell interface cut keyed by placed call.
    pub is_private_subcell: bool,
    pub occurrence_path: String,
    pub enclosing_wiring_check: Option<String>,
    pub outline: Option<[f64; 4]>,
    pub abutting_edges: Vec<AbuttingEdgeItem>,
    pub landmarks: Vec<InterfaceLandmarkItem>,
    pub port_groups: Vec<InterfacePortGroupItem>,
    pub ports: Vec<InterfacePortItem>,
    pub guarantees: Vec<InterfaceGuaranteeItem>,
    pub report_summary: String,
    pub diagnostics: Vec<InterfaceDiagnosticItem>,
    pub internal_checks: Vec<InternalNetCheckItem>,
}

/// Inputs to [`build_interface_scene`].
#[derive(Default)]
pub struct InterfaceBuildOptions<'a> {
    pub interface: Option<&'a PhysicalInterface>,
    pub drawing_bindings: Option<&'a DrawingBindings>,
    pub authored_interface: Option<&'a AuthoredInterface>,
    pub report: Option<&'a InterfaceReport>,
    pub occurrence_path: &'a str,
    pub is_private_subcell: bool,
    pub enclosing_wiring_check: Option<&'a str>,
    pub title_fallback: &'a str,
    pub pdk_fallback: &'a str,
}

/// Builds a unified [`InterfaceScene`] from a [`PhysicalInterface`] and
/// optional [`DrawingBindings`] and [`InterfaceReport`].
///
/// Works cleanly from `PhysicalInterface` alone, from `InterfaceReport` alone
/// (failed-drawing declaration-only fallback), or from any combination.
#[must_use]
pub fn build_interface_scene(opts: &InterfaceBuildOptions<'_>) -> InterfaceScene {
    let occ = opts.occurrence_path;
    let report = opts.report;
    let bindings = opts.drawing_bindings;

    let Some(iface) = opts.interface else {
        return build_report_only_scene(opts);
    };

    let identity = iface.identity.as_option();
    let target_label = identity
        .map(|id| id.target_label.clone())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            report
                .and_then(|r| r.identity.as_option())
                .map(|id| id.target_label.clone())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| opts.title_fallback.to_owned());
    let pdk = identity
        .map(|id| id.pdk.clone())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            report
                .and_then(|r| r.identity.as_option())
                .map(|id| id.pdk.clone())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| opts.pdk_fallback.to_owned());
    let top_cell = identity
        .map(|id| id.top_cell.clone())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            report
                .and_then(|r| r.identity.as_option())
                .map(|id| id.top_cell.clone())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_default();
    let owner_label = if !occ.is_empty() {
        occ.to_owned()
    } else if !target_label.is_empty() {
        target_label.clone()
    } else {
        top_cell.clone()
    };

    let unchecked = identity.is_some_and(|id| id.unchecked) || report.is_some_and(|r| !r.checked);
    let checked = report.map_or(!unchecked, |r| r.checked);
    let passed = report.map(|r| r.passed);
    let external_gds_cell = identity
        .and_then(|id| id.external_gds.as_option())
        .map(|eg| eg.gds_cell.clone())
        .filter(|s| !s.is_empty());

    let raw_outline = iface
        .outline
        .as_option()
        .filter(|r| r.x0 < r.x1 && r.y0 < r.y1)
        .map(|r| [r.x0, r.y0, r.x1, r.y1]);
    let any_site_geometry = iface.ports.iter().any(|p| {
        p.sites.iter().any(|s| {
            s.region
                .as_option()
                .is_some_and(|reg| !slabs_to_rects(reg).is_empty())
        })
    });
    let has_geometry = raw_outline.is_some() || any_site_geometry;
    let declaration_only = !has_geometry;
    let outline_f64 = raw_outline.map(rect_i64_to_f64);

    // Index report entries for fast lookup.
    let report_entries: &[InterfaceCheckEntry] = report.map_or(&[], |r| r.entries.as_slice());
    let entry_by_key: BTreeMap<&str, &InterfaceCheckEntry> =
        report_entries.iter().map(|e| (e.key.as_str(), e)).collect();

    // Collect source locations from DrawingBindings source handles.
    let handle_loc: BTreeMap<(&str, &str), String> = bindings
        .map(|db| {
            db.source_handles
                .iter()
                .filter_map(|sh| {
                    let loc = format_source_location(sh.location.as_option());
                    (!loc.is_empty()).then_some(((sh.kind.as_str(), sh.handle.as_str()), loc))
                })
                .collect()
        })
        .unwrap_or_default();

    // Index guarantees by kind.
    let mut published_pos_by_lm: BTreeMap<&str, (usize, Axis, i64)> = BTreeMap::new();
    let mut mating_guarantee_key: BTreeMap<(&str, &str, i32), (usize, bool)> = BTreeMap::new();
    let mut abutting_edges_seen: BTreeSet<String> = BTreeSet::new();
    let mut abutting_edges: Vec<AbuttingEdgeItem> = Vec::new();
    let mut guarantees: Vec<InterfaceGuaranteeItem> = Vec::new();

    for (idx, g) in iface.guarantees.iter().enumerate() {
        match &g.kind {
            Some(guarantee::Kind::Abutment(abut)) => {
                let gkey = format!("guarantee:abutment:{idx}");
                let rep_entry = entry_by_key.get(gkey.as_str()).copied();
                let status = guarantee_status(rep_entry);
                let g_diags = rep_entry.map(convert_diagnostics).unwrap_or_default();
                let g_witnesses = rep_entry.map(convert_witnesses).unwrap_or_default();
                let mut edge_names = Vec::new();
                for e in &abut.edges {
                    let Some(edge) = e.as_known() else { continue };
                    let Some(ename) = edge_name(edge) else {
                        continue;
                    };
                    edge_names.push(ename.to_owned());
                    if abutting_edges_seen.insert(ename.to_owned()) {
                        let line = raw_outline.and_then(|o| outline_edge_line(o, edge));
                        let sel = SelectionIdentity::guarantee(occ, &format!("abut:{ename}"));
                        abutting_edges.push(AbuttingEdgeItem {
                            edge: ename.to_owned(),
                            line,
                            status: status.clone(),
                            selection_key: sel,
                            inspector: InspectorFields {
                                rule: "abutment".to_owned(),
                                source: first_diag_source(&g_diags),
                                owner: owner_label.clone(),
                                units: String::new(),
                                status: status.clone(),
                                detail: format!("Abutting {ename} edge."),
                            },
                        });
                    }
                }
                let label = format!("abut({})", edge_names.join(", "));
                guarantees.push(InterfaceGuaranteeItem {
                    key: gkey.clone(),
                    kind: "abutment".to_owned(),
                    label: label.clone(),
                    status: status.clone(),
                    selection_key: SelectionIdentity::guarantee(occ, &gkey),
                    witnesses: g_witnesses,
                    inspector: InspectorFields {
                        rule: "abutment".to_owned(),
                        source: first_diag_source(&g_diags),
                        owner: owner_label.clone(),
                        units: String::new(),
                        status,
                        detail: first_diag_message(&g_diags).unwrap_or(label),
                    },
                    diagnostics: g_diags,
                });
            }
            Some(guarantee::Kind::PublishedPosition(pos)) => {
                let axis = pos.axis.as_known().unwrap_or(Axis::AXIS_UNSPECIFIED);
                published_pos_by_lm.insert(pos.landmark.as_str(), (idx, axis, pos.coordinate_nm));
                let gkey = format!("guarantee:line_at:{}", pos.landmark);
                let rep_entry = entry_by_key.get(gkey.as_str()).copied();
                let status = guarantee_status(rep_entry);
                let g_diags = rep_entry.map(convert_diagnostics).unwrap_or_default();
                let g_witnesses = rep_entry.map(convert_witnesses).unwrap_or_default();
                let coord_kw = match axis {
                    Axis::AXIS_VERTICAL => "x",
                    Axis::AXIS_HORIZONTAL => "y",
                    Axis::AXIS_UNSPECIFIED => "pos",
                };
                let label = format!(
                    "line_at({}, {coord_kw} = {} nm)",
                    pos.landmark, pos.coordinate_nm
                );
                guarantees.push(InterfaceGuaranteeItem {
                    key: gkey.clone(),
                    kind: "line_at".to_owned(),
                    label: label.clone(),
                    status: status.clone(),
                    selection_key: SelectionIdentity::guarantee(occ, &gkey),
                    witnesses: g_witnesses,
                    inspector: InspectorFields {
                        rule: "line_at".to_owned(),
                        source: first_diag_source(&g_diags).or_else_empty(|| {
                            handle_loc
                                .get(&("landmark", pos.landmark.as_str()))
                                .cloned()
                                .unwrap_or_default()
                        }),
                        owner: owner_label.clone(),
                        units: "nm".to_owned(),
                        status,
                        detail: first_diag_message(&g_diags).unwrap_or(label),
                    },
                    diagnostics: g_diags,
                });
            }
            Some(guarantee::Kind::MatingOffer(offer)) => {
                let Some(edge) = offer.side.as_known() else {
                    continue;
                };
                let Some(ename) = edge_name(edge) else {
                    continue;
                };
                mating_guarantee_key.insert(
                    (offer.port.as_str(), offer.site_key.as_str(), edge as i32),
                    (idx, offer.continuable),
                );
                let gkey = format!(
                    "guarantee:mating_offer:{}:{}:{ename}",
                    offer.port, offer.site_key
                );
                let rep_entry = entry_by_key.get(gkey.as_str()).copied();
                let status = guarantee_status(rep_entry);
                let g_diags = rep_entry.map(convert_diagnostics).unwrap_or_default();
                let g_witnesses = rep_entry.map(convert_witnesses).unwrap_or_default();
                let rule = if offer.continuable {
                    "continuable"
                } else {
                    "reaches"
                };
                let site_display = format_site_display(&offer.port, &offer.site_key);
                let label = format!("{rule}({site_display}, {ename})");
                guarantees.push(InterfaceGuaranteeItem {
                    key: gkey.clone(),
                    kind: rule.to_owned(),
                    label: label.clone(),
                    status: status.clone(),
                    selection_key: SelectionIdentity::guarantee(occ, &gkey),
                    witnesses: g_witnesses,
                    inspector: InspectorFields {
                        rule: rule.to_owned(),
                        source: first_diag_source(&g_diags),
                        owner: owner_label.clone(),
                        units: "nm".to_owned(),
                        status,
                        detail: first_diag_message(&g_diags).unwrap_or(label),
                    },
                    diagnostics: g_diags,
                });
            }
            None => {}
        }
    }

    // Build landmarks in authored order (with line_at ticks and DrawingBindings-only
    // shared-source highlighting).
    let mut landmarks: Vec<InterfaceLandmarkItem> = Vec::with_capacity(iface.landmarks.len());
    for lm in &iface.landmarks {
        let axis = lm.axis.as_known().unwrap_or(Axis::AXIS_UNSPECIFIED);
        let axis_str = axis_name(axis);
        let coord_nm = lm.coordinate_quarter_nm as f64 / 4.0;
        let line =
            raw_outline.and_then(|o| landmark_line_in_outline(o, axis, lm.coordinate_quarter_nm));
        let shared_sources = resolve_landmark_shared_sources(
            &lm.name,
            bindings,
            opts.authored_interface,
            iface,
            occ,
        );
        let lm_source = handle_loc
            .get(&("landmark", lm.name.as_str()))
            .cloned()
            .unwrap_or_default();

        let published_position = published_pos_by_lm.get(lm.name.as_str()).map(
            |&(_, req_axis, requested_nm)| {
                let gkey = format!("guarantee:line_at:{}", lm.name);
                let rep_entry = entry_by_key.get(gkey.as_str()).copied();
                let status = guarantee_status(rep_entry);
                let diags = rep_entry
                    .map(convert_diagnostics)
                    .unwrap_or_default();
                let actual_qnm = rep_entry
                    .and_then(|e| e.witnesses.first().map(|w| w.actual))
                    .unwrap_or(lm.coordinate_quarter_nm);
                let actual_nm = actual_qnm as f64 / 4.0;
                let requested_qnm = requested_nm.saturating_mul(4);
                let tick_point = raw_outline.and_then(|o| {
                    landmark_tick_point(o, req_axis, actual_qnm, [0.0, 0.0])
                });
                let detail = if status == "violated" {
                    format!(
                        "line_at `{}`: actual {} nm ({} quarter-nm) vs requested {} nm ({} quarter-nm) relative to local origin (0, 0).",
                        lm.name, actual_nm, actual_qnm, requested_nm, requested_qnm
                    )
                } else {
                    format!(
                        "line_at `{}`: {} nm (requested {} nm) relative to local origin (0, 0).",
                        lm.name, actual_nm, requested_nm
                    )
                };
                LineAtTickItem {
                    requested_nm,
                    requested_quarter_nm: requested_qnm,
                    actual_quarter_nm: actual_qnm,
                    actual_nm,
                    local_origin_nm: [0.0, 0.0],
                    tick_point,
                    status: status.clone(),
                    selection_key: SelectionIdentity::guarantee(occ, &gkey),
                    inspector: InspectorFields {
                        rule: "line_at".to_owned(),
                        source: first_diag_source(&diags).or_else_empty(|| lm_source.clone()),
                        owner: owner_label.clone(),
                        units: "nm".to_owned(),
                        status,
                        detail,
                    },
                    diagnostics: diags,
                }
            },
        );

        let lm_status = published_position
            .as_ref()
            .map(|t| t.status.clone())
            .unwrap_or_else(|| {
                if checked {
                    "passed".to_owned()
                } else {
                    "unchecked".to_owned()
                }
            });
        let detail = if let Some(ref tick) = published_position {
            tick.inspector.detail.clone()
        } else {
            format!(
                "{axis_str} landmark `{}` at {} nm ({} quarter-nm).",
                lm.name, coord_nm, lm.coordinate_quarter_nm
            )
        };
        landmarks.push(InterfaceLandmarkItem {
            name: lm.name.clone(),
            axis: axis_str.to_owned(),
            coordinate_quarter_nm: lm.coordinate_quarter_nm,
            coordinate_nm: coord_nm,
            line,
            selection_key: SelectionIdentity::landmark(occ, &lm.name),
            published_position,
            shared_sources,
            inspector: InspectorFields {
                rule: "landmark".to_owned(),
                source: lm_source,
                owner: owner_label.clone(),
                units: "quarter_nm".to_owned(),
                status: lm_status,
                detail,
            },
        });
    }

    // Group requirements by port name (preserving authored order).
    let mut reqs_by_port: BTreeMap<&str, Vec<&Requirement>> = BTreeMap::new();
    for req in &iface.requirements {
        reqs_by_port.entry(req.port.as_str()).or_default().push(req);
    }

    // Build ports in exact schematic order.
    let mut port_index_by_name: BTreeMap<&str, usize> = BTreeMap::new();
    let mut ports: Vec<InterfacePortItem> = Vec::with_capacity(iface.ports.len());
    let mut port_missing_feeds: BTreeMap<&str, Vec<MissingFeedItem>> = BTreeMap::new();

    for (pidx, p) in iface.ports.iter().enumerate() {
        port_index_by_name.insert(p.name.as_str(), pidx);
        let port_reqs = reqs_by_port
            .get(p.name.as_str())
            .map(Vec::as_slice)
            .unwrap_or(&[]);

        // Extract `can_leave_open` witness detail if present.
        let can_leave_open_key = format!("external_wiring:can_leave_open:{}", p.name);
        let can_leave_open_detail = entry_by_key
            .get(can_leave_open_key.as_str())
            .and_then(|e| e.witnesses.first())
            .map(|w| w.detail.clone())
            .unwrap_or_default();

        // Collect all report entries referencing this port (excluding internal-net
        // checks, which belong solely in `internal_checks`, and child-local
        // occurrence entries like `open_pin` or `via_landing` whose `port` names
        // the child's own port rather than an enclosing parent port).
        let port_entries: Vec<&InterfaceCheckEntry> = report_entries
            .iter()
            .filter(|e| {
                let is_child_local = e.occurrence_path != occ
                    && (e.key.starts_with("external_wiring:open_pin:")
                        || e.key.starts_with("external_wiring:via_landing:"));
                e.port == p.name
                    && !e.key.starts_with("external_wiring:internal:")
                    && !e.key.starts_with("external_wiring:internal_choice:")
                    && !is_child_local
                    && (occ.is_empty() || e.occurrence_path.is_empty() || e.occurrence_path == occ)
            })
            .collect();

        // Build sites in authored order.
        let mut sites: Vec<InterfaceSiteItem> = Vec::with_capacity(p.sites.len());
        let mut offered_sides_by_site: BTreeMap<&str, BTreeSet<i32>> = BTreeMap::new();

        for s in &p.sites {
            let rects = s.region.as_option().map(slabs_to_rects).unwrap_or_default();
            let loops = if declaration_only || rects.is_empty() {
                Vec::new()
            } else {
                region_loops_f64(&rects)
            };
            let hit_rects: Vec<[f64; 4]> = if declaration_only {
                Vec::new()
            } else {
                rects.iter().copied().map(rect_i64_to_f64).collect()
            };
            let bounds = if declaration_only {
                None
            } else {
                rects_bounds_i64(&rects).map(rect_i64_to_f64)
            };
            let anchor = if declaration_only {
                None
            } else {
                interior_anchor(&rects)
            };

            // Designated conductor strip & mating/continuable ends.
            let mut offered_set: BTreeSet<i32> = BTreeSet::new();
            let designated = s.designated.as_option().and_then(|d| {
                if declaration_only || d.x0 >= d.x1 || d.y0 >= d.y1 {
                    return None;
                }
                let orient = d.orientation.as_known().unwrap_or(Axis::AXIS_UNSPECIFIED);
                let width_nm = match orient {
                    Axis::AXIS_HORIZONTAL => d.y1 - d.y0,
                    Axis::AXIS_VERTICAL => d.x1 - d.x0,
                    Axis::AXIS_UNSPECIFIED => (d.x1 - d.x0).min(d.y1 - d.y0),
                };
                let mut mating_ends = Vec::with_capacity(d.mating_ends.len());
                for end in &d.mating_ends {
                    let Some(edge) = end.side.as_known() else {
                        continue;
                    };
                    let Some(ename) = edge_name(edge) else {
                        continue;
                    };
                    offered_set.insert(edge as i32);
                    let gkey = format!("guarantee:mating_offer:{}:{}:{ename}", p.name, s.key);
                    let rep_entry = entry_by_key.get(gkey.as_str()).copied();
                    let m_status = guarantee_status(rep_entry);
                    let rule = if end.continuable {
                        "continuable"
                    } else {
                        "reaches"
                    };
                    let end_segment = strip_end_segment([d.x0, d.y0, d.x1, d.y1], edge);
                    mating_ends.push(MatingEndMarkItem {
                        side: ename.to_owned(),
                        continuable: end.continuable,
                        outward_direction: edge_outward_dir(edge),
                        end_segment,
                        width_nm,
                        used_by_parent: false,
                        status: m_status.clone(),
                        selection_key: SelectionIdentity::guarantee(occ, &gkey),
                        inspector: InspectorFields {
                            rule: rule.to_owned(),
                            source: rep_entry
                                .map(|e| first_diag_source(&convert_diagnostics(e)))
                                .unwrap_or_default(),
                            owner: owner_label.clone(),
                            units: "nm".to_owned(),
                            status: m_status,
                            detail: format!(
                                "Offered {rule} end on {ename} edge ({} width {width_nm} nm).",
                                s.layer
                            ),
                        },
                    });
                }
                Some(DesignatedStripItem {
                    orientation: axis_name(orient).to_owned(),
                    layer: s.layer.clone(),
                    rect: [d.x0 as f64, d.y0 as f64, d.x1 as f64, d.y1 as f64],
                    width_nm,
                    mating_ends,
                })
            });

            // Also include mating offers declared in `iface.guarantees` even if
            // `designated` was omitted or declaration-only.
            for edge in ALL_EDGES {
                if mating_guarantee_key.contains_key(&(
                    p.name.as_str(),
                    s.key.as_str(),
                    edge as i32,
                )) {
                    offered_set.insert(edge as i32);
                }
            }
            offered_sides_by_site.insert(s.key.as_str(), offered_set.clone());

            // Incidental edge metal: outline edges touched by site metal without
            // an offered mating end on that edge.
            let incidental_edge_sides = if let Some(outline) = raw_outline {
                incidental_edges_for_rects(&rects, outline, &offered_set)
            } else {
                Vec::new()
            };

            let origins: Vec<SiteOriginItem> = s
                .origins
                .iter()
                .map(|o| SiteOriginItem {
                    instance: o.instance.clone(),
                    port: o.port.clone(),
                    site_key: o.site_key.clone(),
                    selection_key: SelectionIdentity::site(&o.instance, &o.port, &o.site_key),
                })
                .collect();

            // Collect actual attachment events that belong to this exported site
            // by direct occurrence identity or explicit `SiteOrigin` ownership
            // (never matching unrelated child instances by port+site spelling).
            let mut site_attachments: Vec<AttachmentEventItem> = Vec::new();
            for e in &port_entries {
                for ev in &e.attachment_events {
                    if attachment_matches_site(ev, occ, p, s, &rects) {
                        let item = convert_attachment(ev);
                        if !site_attachments.contains(&item) {
                            site_attachments.push(item);
                        }
                    }
                }
            }

            let site_violated = port_entries.iter().any(|e| {
                e.occurrence_path == occ
                    && e.site_key == s.key
                    && e.status.as_known()
                        == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
            });
            let site_status = if site_violated {
                "violated".to_owned()
            } else if checked {
                "passed".to_owned()
            } else {
                "unchecked".to_owned()
            };

            let display_name = format_site_display(&p.name, &s.key);
            let access_role = if s.optional_site {
                "extra_access".to_owned()
            } else {
                "required_access".to_owned()
            };
            let site_rule = if s.optional_site {
                "optional_site"
            } else {
                "site"
            };
            let mut detail_parts = vec![format!(
                "Site `{display_name}` on `{}` ({})",
                s.layer,
                if s.optional_site {
                    "extra access"
                } else {
                    "access site"
                }
            )];
            if !origins.is_empty() {
                let origin_list: Vec<String> = origins
                    .iter()
                    .map(|o| format_origin_label(&o.instance, &o.port, &o.site_key))
                    .collect();
                detail_parts.push(format!("origins: {}", origin_list.join(", ")));
            }
            if !incidental_edge_sides.is_empty() {
                detail_parts.push(format!(
                    "incidental edge metal on {}",
                    incidental_edge_sides.join(", ")
                ));
            }
            let site_sel = SelectionIdentity::site(occ, &p.name, &s.key);
            sites.push(InterfaceSiteItem {
                key: s.key.clone(),
                display_name,
                layer: s.layer.clone(),
                optional_site: s.optional_site,
                access_role,
                straight_orientation: axis_name(
                    s.straight_orientation
                        .as_known()
                        .unwrap_or(Axis::AXIS_UNSPECIFIED),
                )
                .to_owned(),
                selection_key: site_sel,
                loops,
                hit_rects,
                bounds,
                anchor,
                designated,
                incidental_edge_sides,
                origins,
                attachments: site_attachments,
                status: site_status.clone(),
                inspector: InspectorFields {
                    rule: site_rule.to_owned(),
                    source: handle_loc
                        .get(&("site", site_source_handle(&p.name, &s.key).as_str()))
                        .cloned()
                        .unwrap_or_default(),
                    owner: owner_label.clone(),
                    units: "nm".to_owned(),
                    status: site_status,
                    detail: detail_parts.join("; "),
                },
            });
        }

        // Derived side coverage for this port (excluding optional sites from all
        // feed choices).
        let side_coverage = if opts.is_private_subcell {
            derive_side_coverage_private(p, &offered_sides_by_site)
        } else {
            derive_side_coverage(p, port_reqs, &offered_sides_by_site)
        };

        // Feed policy rows (omitted for private subcells per proposal: private
        // subcells show access and landmarks, omit block obligations, and link
        // to the enclosing block's wiring check).
        let policy_rows = if opts.is_private_subcell {
            Vec::new()
        } else {
            build_feed_policy_rows(
                p,
                port_reqs,
                &port_entries,
                occ,
                &owner_label,
                checked,
                unchecked,
                report,
            )
        };

        // Unfed internal branches & collapsed missing-feed summaries.
        let mut unfed_internal_branches: Vec<String> = Vec::new();
        for row in &policy_rows {
            if let Some(ref ce) = row.counterexample {
                for b in &ce.unfed_branches {
                    if !unfed_internal_branches.contains(b) {
                        unfed_internal_branches.push(b.clone());
                    }
                }
            }
            if row.status == "violated" {
                let first_site = row.site_keys.first().cloned().unwrap_or_default();
                port_missing_feeds
                    .entry(p.name.as_str())
                    .or_default()
                    .push(MissingFeedItem {
                        instance: occ.to_owned(),
                        port: p.name.clone(),
                        site_key: first_site,
                        detail: row.inspector.detail.clone(),
                        selection_key: row.selection_key.clone(),
                    });
            }
        }
        for e in &port_entries {
            if e.status.as_known() == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED) {
                if let Some(ce) = e.counterexample.as_option() {
                    for b in &ce.unfed_branches {
                        if !unfed_internal_branches.contains(b) {
                            unfed_internal_branches.push(b.clone());
                        }
                    }
                }
                if policy_rows.iter().all(|r| r.status != "violated") {
                    let msg = e
                        .diagnostics
                        .first()
                        .map(|d| d.message.clone())
                        .unwrap_or_else(|| format!("violated check {}", e.key));
                    port_missing_feeds
                        .entry(p.name.as_str())
                        .or_default()
                        .push(MissingFeedItem {
                            instance: if e.occurrence_path.is_empty() {
                                occ.to_owned()
                            } else {
                                e.occurrence_path.clone()
                            },
                            port: p.name.clone(),
                            site_key: e.site_key.clone(),
                            detail: msg,
                            selection_key: SelectionIdentity::site(
                                if e.occurrence_path.is_empty() {
                                    occ
                                } else {
                                    &e.occurrence_path
                                },
                                &p.name,
                                &e.site_key,
                            ),
                        });
                }
            }
        }

        let port_status = aggregate_port_status(&policy_rows, &port_entries, checked, unchecked);
        let port_detail = if opts.is_private_subcell {
            format!(
                "Private subcell cut port `{}` ({} site(s)); block obligations checked on enclosing block.",
                p.name,
                p.sites.len()
            )
        } else if !p.can_leave_open && !can_leave_open_detail.is_empty() {
            format!(
                "Port `{}` ({} site(s), cannot leave open: {}).",
                p.name,
                p.sites.len(),
                can_leave_open_detail
            )
        } else {
            format!(
                "Port `{}` ({} site(s), can_leave_open={}).",
                p.name,
                p.sites.len(),
                p.can_leave_open
            )
        };
        ports.push(InterfacePortItem {
            name: p.name.clone(),
            group: p.group.clone(),
            can_leave_open: !opts.is_private_subcell && p.can_leave_open,
            can_leave_open_detail,
            single_unnamed_site: p.single_unnamed_site,
            selection_key: SelectionIdentity::port(occ, &p.name),
            sites,
            side_coverage,
            policy_rows,
            unfed_internal_branches,
            status: port_status.clone(),
            inspector: InspectorFields {
                rule: if opts.is_private_subcell {
                    "private_cut_port".to_owned()
                } else {
                    "port".to_owned()
                },
                source: handle_loc
                    .get(&("port", p.name.as_str()))
                    .or_else(|| handle_loc.get(&("forward", p.name.as_str())))
                    .cloned()
                    .unwrap_or_default(),
                owner: owner_label.clone(),
                units: String::new(),
                status: port_status,
                detail: port_detail,
            },
        });
    }

    // Build ordered port groups matching the schematic inspector, bubbling up
    // any missing feeds so collapsed groups stay truthful.
    let mut port_groups: Vec<InterfacePortGroupItem> = Vec::with_capacity(iface.port_groups.len());
    for pg in &iface.port_groups {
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
            || indices
                .iter()
                .any(|&i| ports.get(i).is_some_and(|p| p.status == "violated"));
        port_groups.push(InterfacePortGroupItem {
            name: pg.name.clone(),
            port_indices: indices,
            port_names: pg.ports.clone(),
            selection_key: SelectionIdentity::port_group(occ, &pg.name),
            has_warning,
            missing_feeds,
        });
    }

    // Collect report diagnostics & internal-net checks.
    let (diagnostics, internal_checks) =
        collect_report_diagnostics_and_internal_checks(report_entries, &owner_label);

    let enclosing_wiring_check = if opts.is_private_subcell {
        Some(
            opts.enclosing_wiring_check
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    if target_label.is_empty() {
                        "enclosing:external_wiring".to_owned()
                    } else {
                        format!("{target_label}:external_wiring")
                    }
                }),
        )
    } else {
        None
    };

    InterfaceScene {
        target_label,
        pdk,
        top_cell,
        format_version: iface.format_version,
        semantics_version: iface.semantics_version,
        checked,
        passed,
        unchecked,
        external_gds_cell,
        declaration_only,
        has_geometry,
        is_private_subcell: opts.is_private_subcell,
        occurrence_path: occ.to_owned(),
        enclosing_wiring_check,
        outline: outline_f64,
        abutting_edges,
        landmarks,
        port_groups,
        ports,
        guarantees,
        report_summary: report.map(|r| r.summary.clone()).unwrap_or_default(),
        diagnostics,
        internal_checks,
    }
}

/// Fallback when no [`PhysicalInterface`] is available and only an
/// [`InterfaceReport`] was supplied: preserves contract status, guarantees,
/// internal-net checks, and diagnostics without fabricating public port or site
/// declarations or fake geometry.
fn build_report_only_scene(opts: &InterfaceBuildOptions<'_>) -> InterfaceScene {
    let occ = opts.occurrence_path;
    let Some(report) = opts.report else {
        return InterfaceScene {
            target_label: opts.title_fallback.to_owned(),
            pdk: opts.pdk_fallback.to_owned(),
            declaration_only: true,
            has_geometry: false,
            is_private_subcell: opts.is_private_subcell,
            occurrence_path: occ.to_owned(),
            enclosing_wiring_check: opts.enclosing_wiring_check.map(str::to_owned),
            ..Default::default()
        };
    };
    let identity = report.identity.as_option();
    let target_label = identity
        .map(|id| id.target_label.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| opts.title_fallback.to_owned());
    let pdk = identity
        .map(|id| id.pdk.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| opts.pdk_fallback.to_owned());
    let top_cell = identity.map(|id| id.top_cell.clone()).unwrap_or_default();
    let owner_label = if !occ.is_empty() {
        occ.to_owned()
    } else if !target_label.is_empty() {
        target_label.clone()
    } else {
        top_cell.clone()
    };

    let (diagnostics, internal_checks) =
        collect_report_diagnostics_and_internal_checks(&report.entries, &owner_label);
    let mut guarantees = Vec::new();

    for entry in &report.entries {
        let same_scope = if occ.is_empty() {
            entry.occurrence_path.is_empty()
        } else {
            entry.occurrence_path.is_empty() || entry.occurrence_path == occ
        };
        if same_scope
            && entry.kind.as_known()
                == Some(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_GUARANTEE)
        {
            let diags = convert_diagnostics(entry);
            let status = status_name(entry.status.as_known());
            guarantees.push(InterfaceGuaranteeItem {
                key: entry.key.clone(),
                kind: "guarantee".to_owned(),
                label: entry.key.clone(),
                status: status.clone(),
                selection_key: SelectionIdentity::guarantee(occ, &entry.key),
                witnesses: convert_witnesses(entry),
                inspector: InspectorFields {
                    rule: diags
                        .first()
                        .map(|d| d.rule.clone())
                        .unwrap_or_else(|| "guarantee".to_owned()),
                    source: first_diag_source(&diags),
                    owner: owner_label.clone(),
                    units: entry
                        .witnesses
                        .first()
                        .map(|w| w.unit.clone())
                        .unwrap_or_default(),
                    status,
                    detail: first_diag_message(&diags).unwrap_or_else(|| entry.key.clone()),
                },
                diagnostics: diags,
            });
        }
    }

    InterfaceScene {
        target_label,
        pdk,
        top_cell,
        format_version: report.format_version,
        semantics_version: report.semantics_version,
        checked: report.checked,
        passed: Some(report.passed),
        unchecked: !report.checked,
        external_gds_cell: identity
            .and_then(|id| id.external_gds.as_option())
            .map(|eg| eg.gds_cell.clone())
            .filter(|s| !s.is_empty()),
        declaration_only: true,
        has_geometry: false,
        is_private_subcell: opts.is_private_subcell,
        occurrence_path: occ.to_owned(),
        enclosing_wiring_check: opts.enclosing_wiring_check.map(str::to_owned),
        outline: None,
        abutting_edges: Vec::new(),
        landmarks: Vec::new(),
        port_groups: Vec::new(),
        ports: Vec::new(),
        guarantees,
        report_summary: report.summary.clone(),
        diagnostics,
        internal_checks,
    }
}

/// Collects formatted diagnostics and internal-net wiring checks from report
/// entries without fabricating public ports or sites.
fn collect_report_diagnostics_and_internal_checks(
    entries: &[InterfaceCheckEntry],
    owner_label: &str,
) -> (Vec<InterfaceDiagnosticItem>, Vec<InternalNetCheckItem>) {
    let mut diagnostics: Vec<InterfaceDiagnosticItem> = Vec::new();
    let mut internal_checks: Vec<InternalNetCheckItem> = Vec::new();
    for e in entries {
        let diags = convert_diagnostics(e);
        diagnostics.extend(diags.iter().cloned());
        if e.key.starts_with("external_wiring:internal:") {
            let status = status_name(e.status.as_known());
            let detail = first_diag_message(&diags)
                .unwrap_or_else(|| format!("Internal net `{}` wiring check: {status}.", e.port));
            internal_checks.push(InternalNetCheckItem {
                key: e.key.clone(),
                net: e.port.clone(),
                status: status.clone(),
                attachments: e.attachment_events.iter().map(convert_attachment).collect(),
                component_paths: e
                    .component_paths
                    .iter()
                    .map(|cp| cp.nodes.clone())
                    .collect(),
                counterexample: e.counterexample.as_option().map(convert_counterexample),
                inspector: InspectorFields {
                    rule: "internal_net_connectivity".to_owned(),
                    source: first_diag_source(&diags),
                    owner: owner_label.to_owned(),
                    units: String::new(),
                    status,
                    detail,
                },
                diagnostics: diags,
            });
        }
    }
    (diagnostics, internal_checks)
}

/// Returns `true` when `ev` belongs to the exported site `(occ, port, site)`:
/// either directly on occurrence `occ`, or (for a root site where `occ` is
/// empty) on a direct child site recorded in `site.origins` whose layer and
/// geometry match the exported site's region.
fn attachment_matches_site(
    ev: &AttachmentEvent,
    occ: &str,
    port: &InterfacePort,
    site: &Site,
    site_rects: &[[i64; 4]],
) -> bool {
    if !site.layer.is_empty() && !ev.layer.is_empty() && ev.layer != site.layer {
        return false;
    }
    if occ.is_empty() && !ev.parent_net.is_empty() && ev.parent_net != port.name {
        return false;
    }

    let direct_match = ev.instance == occ && ev.port == port.name && ev.site_key == site.key;
    let origin_match = occ.is_empty()
        && site.origins.iter().any(|origin| {
            !origin.instance.is_empty()
                && ev.instance == origin.instance
                && ev.port == origin.port
                && ev.site_key == origin.site_key
        });
    if !direct_match && !origin_match {
        return false;
    }

    // For root sites in parent coordinates, verify non-empty attachment geometry
    // (including 1D direct mating seams) actually touches or overlaps the
    // exported site's slabs so clipped sites never display external pads.
    if occ.is_empty()
        && !site_rects.is_empty()
        && let Some(r) = ev.rect.as_option()
        && r.x0 <= r.x1
        && r.y0 <= r.y1
        && (r.x0 < r.x1 || r.y0 < r.y1)
    {
        let ev_rect = [r.x0, r.y0, r.x1, r.y1];
        if !site_rects
            .iter()
            .any(|&sr| rects_touch_or_overlap_i64(sr, ev_rect))
        {
            return false;
        }
    }

    true
}

/// Closed axis-aligned box/segment touch-or-overlap test (supports 1D seams).
#[must_use]
fn rects_touch_or_overlap_i64(a: [i64; 4], b: [i64; 4]) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

// =============================================================================
// Exact Region Geometry, Transforms, and Polygon Hit-Testing
// =============================================================================

pub(crate) const ALL_EDGES: [port::Edge; 4] = [
    port::Edge::LEFT,
    port::Edge::RIGHT,
    port::Edge::TOP,
    port::Edge::BOTTOM,
];

/// Expands a [`CanonicalRegion`]'s slabs into disjoint axis-aligned integer-nm
/// rectangles `[x0, y0, x1, y1]`, skipping any empty or degenerate slabs.
#[must_use]
pub fn slabs_to_rects(region: &CanonicalRegion) -> Vec<[i64; 4]> {
    let mut rects = Vec::new();
    for slab in &region.slabs {
        if slab.x0 >= slab.x1 {
            continue;
        }
        for iv in &slab.y_intervals {
            if iv.y0 < iv.y1 {
                rects.push([slab.x0, iv.y0, slab.x1, iv.y1]);
            }
        }
    }
    rects
}

/// Transforms a [`CanonicalRegion`]'s slab rectangles through `xf`.
#[must_use]
pub(crate) fn transform_region_rects(region: &CanonicalRegion, xf: CellTransform) -> Vec<[i64; 4]> {
    slabs_to_rects(region)
        .into_iter()
        .map(|r| xf.rect_i64(r))
        .collect()
}

/// Computes exact orthogonal union boundary loops in `f64` nm from integer-nm
/// rectangles, preserving holes and notches while suppressing internal seams.
#[must_use]
pub fn region_loops_f64(rects: &[[i64; 4]]) -> Vec<Vec<(f64, f64)>> {
    union::union_rects(rects)
        .into_iter()
        .map(|ring| {
            ring.into_iter()
                .map(|(x, y)| (x as f64, y as f64))
                .collect()
        })
        .collect()
}

/// Exact closed point-in-polygon hit test on orthogonal union loops (CCW outer
/// boundaries, CW holes) using the nonzero winding number rule, matching
/// Canvas 2D's `nonzero` fill semantics.
///
/// Points on any boundary edge count as inside; points inside a hole or notch
/// (such as the empty centre of an inverted-U site) return `false`.
#[must_use]
pub fn hit_test_loops(loops: &[Vec<(f64, f64)>], px: f64, py: f64) -> bool {
    const EPS: f64 = 1e-6;
    let mut winding: i32 = 0;
    for ring in loops {
        let n = ring.len();
        if n < 3 {
            continue;
        }
        for i in 0..n {
            let (x0, y0) = ring[i];
            let (x1, y1) = ring[(i + 1) % n];
            // Check boundary membership first.
            if (x0 - x1).abs() <= EPS
                && (px - x0).abs() <= EPS
                && py >= y0.min(y1) - EPS
                && py <= y0.max(y1) + EPS
            {
                return true;
            }
            if (y0 - y1).abs() <= EPS
                && (py - y0).abs() <= EPS
                && px >= x0.min(x1) - EPS
                && px <= x0.max(x1) + EPS
            {
                return true;
            }
            // Standard Dan Sunday nonzero winding rule.
            if y0 <= py {
                if y1 > py && cross_z(x0, y0, x1, y1, px, py) > 0.0 {
                    winding += 1;
                }
            } else if y1 <= py && cross_z(x0, y0, x1, y1, px, py) < 0.0 {
                winding -= 1;
            }
        }
    }
    winding != 0
}

fn cross_z(x0: f64, y0: f64, x1: f64, y1: f64, px: f64, py: f64) -> f64 {
    (x1 - x0) * (py - y0) - (px - x0) * (y1 - y0)
}

/// Convenience helper: hit-tests `(px, py)` against a site's exact union loops.
#[must_use]
pub fn hit_test_site(site: &InterfaceSiteItem, px: f64, py: f64) -> bool {
    hit_test_loops(&site.loops, px, py)
}

/// Computes the tight bounding box of non-empty integer-nm rectangles.
#[must_use]
pub(crate) fn rects_bounds_i64(rects: &[[i64; 4]]) -> Option<[i64; 4]> {
    let mut it = rects.iter().copied();
    let mut b = it.next()?;
    for r in it {
        b[0] = b[0].min(r[0]);
        b[1] = b[1].min(r[1]);
        b[2] = b[2].max(r[2]);
        b[3] = b[3].max(r[3]);
    }
    Some(b)
}

/// Returns an interior point guaranteed to lie inside one of the canonical
/// slab rectangles (never in an empty notch or hole), selecting the midpoint of
/// the largest-area rectangle with deterministic coordinate tie-breaking.
#[must_use]
pub(crate) fn interior_anchor(rects: &[[i64; 4]]) -> Option<[f64; 2]> {
    let mut best: Option<(u128, [i64; 4])> = None;
    for &r in rects {
        if r[0] >= r[2] || r[1] >= r[3] {
            continue;
        }
        let w = (i128::from(r[2]) - i128::from(r[0])) as u128;
        let h = (i128::from(r[3]) - i128::from(r[1])) as u128;
        let area = w.saturating_mul(h);
        let replace = match best {
            None => true,
            Some((best_area, best_r)) => area > best_area || (area == best_area && r < best_r),
        };
        if replace {
            best = Some((area, r));
        }
    }
    let (_, r) = best?;
    Some([(r[0] + r[2]) as f64 * 0.5, (r[1] + r[3]) as f64 * 0.5])
}

#[must_use]
pub(crate) fn rect_i64_to_f64(r: [i64; 4]) -> [f64; 4] {
    [r[0] as f64, r[1] as f64, r[2] as f64, r[3] as f64]
}

/// Transforms an orthogonal [`Axis`] under CCW `rotation` (`0 | 90 | 180 | 270`).
#[must_use]
pub(crate) fn transform_axis(axis: Axis, rotation: i32) -> Axis {
    match (axis, rotation.rem_euclid(360)) {
        (Axis::AXIS_HORIZONTAL, 90 | 270) => Axis::AXIS_VERTICAL,
        (Axis::AXIS_VERTICAL, 90 | 270) => Axis::AXIS_HORIZONTAL,
        _ => axis,
    }
}

/// Transforms a [`port::Edge`] by X-axis mirror followed by CCW `rotation`.
#[must_use]
pub(crate) fn transform_edge(edge: port::Edge, rotation: i32, mirror: bool) -> port::Edge {
    let mirrored = if mirror {
        match edge {
            port::Edge::TOP => port::Edge::BOTTOM,
            port::Edge::BOTTOM => port::Edge::TOP,
            other => other,
        }
    } else {
        edge
    };
    match rotation.rem_euclid(360) {
        90 => match mirrored {
            port::Edge::RIGHT => port::Edge::TOP,
            port::Edge::TOP => port::Edge::LEFT,
            port::Edge::LEFT => port::Edge::BOTTOM,
            port::Edge::BOTTOM => port::Edge::RIGHT,
            other => other,
        },
        180 => match mirrored {
            port::Edge::RIGHT => port::Edge::LEFT,
            port::Edge::LEFT => port::Edge::RIGHT,
            port::Edge::TOP => port::Edge::BOTTOM,
            port::Edge::BOTTOM => port::Edge::TOP,
            other => other,
        },
        270 => match mirrored {
            port::Edge::RIGHT => port::Edge::BOTTOM,
            port::Edge::BOTTOM => port::Edge::LEFT,
            port::Edge::LEFT => port::Edge::TOP,
            port::Edge::TOP => port::Edge::RIGHT,
            other => other,
        },
        _ => mirrored,
    }
}

/// Transforms an exact signed quarter-nm line landmark through `xf`.
#[must_use]
pub(crate) fn transform_landmark_qnm(axis: Axis, coord_qnm: i64, xf: CellTransform) -> (Axis, i64) {
    let rot = xf.rotation.rem_euclid(360);
    let (new_axis, rotated_qnm) = match axis {
        Axis::AXIS_VERTICAL => match rot {
            90 => (Axis::AXIS_HORIZONTAL, coord_qnm),
            180 => (Axis::AXIS_VERTICAL, -coord_qnm),
            270 => (Axis::AXIS_HORIZONTAL, -coord_qnm),
            _ => (Axis::AXIS_VERTICAL, coord_qnm),
        },
        Axis::AXIS_HORIZONTAL => {
            let y_qnm = if xf.mirror { -coord_qnm } else { coord_qnm };
            match rot {
                90 => (Axis::AXIS_VERTICAL, -y_qnm),
                180 => (Axis::AXIS_HORIZONTAL, -y_qnm),
                270 => (Axis::AXIS_VERTICAL, y_qnm),
                _ => (Axis::AXIS_HORIZONTAL, y_qnm),
            }
        }
        Axis::AXIS_UNSPECIFIED => return (Axis::AXIS_UNSPECIFIED, coord_qnm),
    };
    let shift = match new_axis {
        Axis::AXIS_VERTICAL => xf.x.saturating_mul(4),
        Axis::AXIS_HORIZONTAL => xf.y.saturating_mul(4),
        Axis::AXIS_UNSPECIFIED => 0,
    };
    (new_axis, rotated_qnm.saturating_add(shift))
}

#[must_use]
pub(crate) fn edge_name(edge: port::Edge) -> Option<&'static str> {
    match edge {
        port::Edge::LEFT => Some("left"),
        port::Edge::RIGHT => Some("right"),
        port::Edge::TOP => Some("top"),
        port::Edge::BOTTOM => Some("bottom"),
        port::Edge::EDGE_UNSPECIFIED => None,
    }
}

#[must_use]
pub(crate) fn edge_outward_dir(edge: port::Edge) -> [i8; 2] {
    match edge {
        port::Edge::LEFT => [-1, 0],
        port::Edge::RIGHT => [1, 0],
        port::Edge::BOTTOM => [0, -1],
        port::Edge::TOP => [0, 1],
        port::Edge::EDGE_UNSPECIFIED => [0, 0],
    }
}

#[must_use]
pub(crate) fn axis_name(axis: Axis) -> &'static str {
    match axis {
        Axis::AXIS_HORIZONTAL => "horizontal",
        Axis::AXIS_VERTICAL => "vertical",
        Axis::AXIS_UNSPECIFIED => "",
    }
}

#[must_use]
pub(crate) fn outline_edge_line(outline: [i64; 4], edge: port::Edge) -> Option<[f64; 4]> {
    let [x0, y0, x1, y1] = rect_i64_to_f64(outline);
    match edge {
        port::Edge::LEFT => Some([x0, y0, x0, y1]),
        port::Edge::RIGHT => Some([x1, y0, x1, y1]),
        port::Edge::BOTTOM => Some([x0, y0, x1, y0]),
        port::Edge::TOP => Some([x0, y1, x1, y1]),
        port::Edge::EDGE_UNSPECIFIED => None,
    }
}

#[must_use]
pub(crate) fn strip_end_segment(strip: [i64; 4], edge: port::Edge) -> [f64; 4] {
    let [x0, y0, x1, y1] = rect_i64_to_f64(strip);
    match edge {
        port::Edge::LEFT => [x0, y0, x0, y1],
        port::Edge::RIGHT => [x1, y0, x1, y1],
        port::Edge::BOTTOM => [x0, y0, x1, y0],
        port::Edge::TOP => [x0, y1, x1, y1],
        port::Edge::EDGE_UNSPECIFIED => [x0, y0, x1, y1],
    }
}

#[must_use]
pub(crate) fn landmark_line_in_outline(
    outline: [i64; 4],
    axis: Axis,
    coord_qnm: i64,
) -> Option<[f64; 4]> {
    let [x0, y0, x1, y1] = rect_i64_to_f64(outline);
    let c = coord_qnm as f64 / 4.0;
    match axis {
        Axis::AXIS_VERTICAL => Some([c, y0, c, y1]),
        Axis::AXIS_HORIZONTAL => Some([x0, c, x1, c]),
        Axis::AXIS_UNSPECIFIED => None,
    }
}

#[must_use]
pub(crate) fn landmark_tick_point(
    outline: [i64; 4],
    axis: Axis,
    coord_qnm: i64,
    local_origin: [f64; 2],
) -> Option<[f64; 2]> {
    let [x0, y0, x1, y1] = rect_i64_to_f64(outline);
    let c = coord_qnm as f64 / 4.0;
    match axis {
        Axis::AXIS_VERTICAL => {
            let y = local_origin[1].clamp(y0, y1);
            Some([c, y])
        }
        Axis::AXIS_HORIZONTAL => {
            let x = local_origin[0].clamp(x0, x1);
            Some([x, c])
        }
        Axis::AXIS_UNSPECIFIED => None,
    }
}

/// Returns outline sides that `rects` touch geometrically without an offered
/// mating end on that side.
#[must_use]
pub(crate) fn incidental_edges_for_rects(
    rects: &[[i64; 4]],
    outline: [i64; 4],
    offered: &BTreeSet<i32>,
) -> Vec<String> {
    let mut out = Vec::new();
    for edge in ALL_EDGES {
        if offered.contains(&(edge as i32)) {
            continue;
        }
        let touches = rects.iter().any(|&[x0, y0, x1, y1]| match edge {
            port::Edge::LEFT => x0 == outline[0] && y0 < y1,
            port::Edge::RIGHT => x1 == outline[2] && y0 < y1,
            port::Edge::BOTTOM => y0 == outline[1] && x0 < x1,
            port::Edge::TOP => y1 == outline[3] && x0 < x1,
            port::Edge::EDGE_UNSPECIFIED => false,
        });
        if touches && let Some(name) = edge_name(edge) {
            out.push(name.to_owned());
        }
    }
    out
}

// =============================================================================
// Shared-Source Provenance (Strictly from DrawingBindings)
// =============================================================================

/// Resolves which `(port, site_key)` sites share a drawing source with landmark
/// `landmark_name` strictly from [`DrawingBindings`] (joined with authored
/// landmark line sources when available).
///
/// NEVER infers a link from matching landmark and port names or geometry alone.
fn resolve_landmark_shared_sources(
    landmark_name: &str,
    bindings: Option<&DrawingBindings>,
    authored_interface: Option<&AuthoredInterface>,
    iface: &PhysicalInterface,
    occurrence_path: &str,
) -> Vec<SharedSourceLink> {
    let Some(db) = bindings else {
        return Vec::new();
    };

    let valid_sites: BTreeSet<(&str, &str)> = iface
        .ports
        .iter()
        .flat_map(|p| {
            p.sites
                .iter()
                .map(move |s| (p.name.as_str(), s.key.as_str()))
        })
        .collect();

    let mut contrib_ids: BTreeMap<String, String> = BTreeMap::new();
    let mut shape_indices: BTreeMap<u32, String> = BTreeMap::new();
    let mut direct_site_handles: BTreeMap<(String, String), String> = BTreeMap::new();

    // 1. Explicit `SourceHandle` landmark/axis entries carrying `along_handle`.
    let mut lm_along: BTreeSet<&str> = BTreeSet::new();
    for sh in &db.source_handles {
        let is_landmark_handle =
            sh.kind == "landmark" || sh.kind == "axis" || sh.kind.starts_with("landmark:");
        if is_landmark_handle && sh.handle == landmark_name && !sh.along_handle.is_empty() {
            lm_along.insert(sh.along_handle.as_str());
        }
    }
    if !lm_along.is_empty() {
        for rc in &db.run_contributions {
            let run_prefix = rc.run_id.split('/').next().unwrap_or(rc.run_id.as_str());
            let matched = lm_along
                .get(rc.run_id.as_str())
                .or_else(|| lm_along.get(run_prefix))
                .or_else(|| lm_along.get(rc.contribution_id.as_str()))
                .or_else(|| {
                    rc.segment_handles
                        .iter()
                        .find_map(|seg| lm_along.get(seg.as_str()))
                });
            if let Some(&handle) = matched {
                if !rc.contribution_id.is_empty() {
                    contrib_ids
                        .entry(rc.contribution_id.clone())
                        .or_insert_with(|| handle.to_owned());
                }
                shape_indices
                    .entry(rc.shape_index)
                    .or_insert_with(|| handle.to_owned());
            }
        }
        for lo in &db.layer_ownership {
            if !lo.is_via_cut
                && !lo.is_via_pad
                && let Some(&handle) = lm_along.get(lo.owner_id.as_str())
            {
                shape_indices
                    .entry(lo.shape_index)
                    .or_insert_with(|| handle.to_owned());
            }
        }
    }

    // 2. Real Ledare provenance: join the landmark's `AuthoredLine` sources
    //    against `DrawingBindings` (`run_contributions`, `layer_ownership`,
    //    `forwarded_copies`) and then match against `site_backings`.
    if let Some(ai) = authored_interface {
        let mut visited: BTreeSet<&str> = BTreeSet::new();
        collect_authored_landmark_bindings(
            landmark_name,
            ai,
            db,
            &valid_sites,
            &mut visited,
            &mut contrib_ids,
            &mut shape_indices,
            &mut direct_site_handles,
        );
    }

    let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
    let mut links: Vec<SharedSourceLink> = Vec::new();

    // Match SiteBackings via contribution_ids or shape_indices.
    for sb in &db.site_backings {
        if !valid_sites.contains(&(sb.port.as_str(), sb.site_key.as_str())) {
            continue;
        }
        let handle = sb
            .contribution_ids
            .iter()
            .find_map(|cid| contrib_ids.get(cid.as_str()).cloned())
            .or_else(|| {
                sb.shape_indices
                    .iter()
                    .find_map(|si| shape_indices.get(si).cloned())
            });
        if let Some(handle) = handle
            && seen.insert((sb.port.clone(), sb.site_key.clone()))
        {
            links.push(SharedSourceLink {
                port: sb.port.clone(),
                site_key: sb.site_key.clone(),
                handle,
                selection_key: SelectionIdentity::site(occurrence_path, &sb.port, &sb.site_key),
            });
        }
    }

    for ((port, site_key), handle) in direct_site_handles {
        if valid_sites.contains(&(port.as_str(), site_key.as_str()))
            && seen.insert((port.clone(), site_key.clone()))
        {
            links.push(SharedSourceLink {
                port: port.clone(),
                site_key: site_key.clone(),
                handle,
                selection_key: SelectionIdentity::site(occurrence_path, &port, &site_key),
            });
        }
    }

    // Also match explicit site/port SourceHandles sharing the exact same `along_handle`.
    for sh in &db.source_handles {
        if (sh.kind == "site" || sh.kind == "port")
            && !sh.along_handle.is_empty()
            && lm_along.contains(sh.along_handle.as_str())
        {
            let pair = if let Some((p, sk)) = sh.handle.split_once(':') {
                (p, sk)
            } else {
                (sh.handle.as_str(), "")
            };
            if valid_sites.contains(&pair) && seen.insert((pair.0.to_owned(), pair.1.to_owned())) {
                links.push(SharedSourceLink {
                    port: pair.0.to_owned(),
                    site_key: pair.1.to_owned(),
                    handle: sh.along_handle.clone(),
                    selection_key: SelectionIdentity::site(occurrence_path, pair.0, pair.1),
                });
            }
        }
    }

    links
}

fn clean_authored_source_handle(label: &str) -> String {
    let trimmed = label.trim();
    let without_rail = trimmed.strip_prefix("rail ").unwrap_or(trimmed).trim();
    without_rail.trim_matches('`').trim().to_owned()
}

#[allow(clippy::too_many_arguments)]
fn collect_authored_landmark_bindings<'a>(
    landmark_name: &'a str,
    ai: &'a AuthoredInterface,
    db: &DrawingBindings,
    valid_sites: &BTreeSet<(&str, &str)>,
    visited: &mut BTreeSet<&'a str>,
    contrib_ids: &mut BTreeMap<String, String>,
    shape_indices: &mut BTreeMap<u32, String>,
    direct_site_handles: &mut BTreeMap<(String, String), String>,
) {
    if !visited.insert(landmark_name) {
        return;
    }
    let Some(lm) = ai.landmarks.iter().find(|l| l.name == landmark_name) else {
        return;
    };
    let Some(line) = lm.line.as_option() else {
        return;
    };
    collect_authored_line_bindings(
        line,
        ai,
        db,
        valid_sites,
        visited,
        contrib_ids,
        shape_indices,
        direct_site_handles,
    );
}

#[allow(clippy::too_many_arguments)]
fn collect_authored_line_bindings<'a>(
    line: &'a AuthoredLine,
    ai: &'a AuthoredInterface,
    db: &DrawingBindings,
    valid_sites: &BTreeSet<(&str, &str)>,
    visited: &mut BTreeSet<&'a str>,
    contrib_ids: &mut BTreeMap<String, String>,
    shape_indices: &mut BTreeMap<u32, String>,
    direct_site_handles: &mut BTreeMap<(String, String), String>,
) {
    match &line.kind {
        Some(authored_line::Kind::LocalLandmark(other)) => {
            collect_authored_landmark_bindings(
                other.as_str(),
                ai,
                db,
                valid_sites,
                visited,
                contrib_ids,
                shape_indices,
                direct_site_handles,
            );
        }
        Some(authored_line::Kind::Single(src)) => {
            collect_authored_source_bindings(
                src,
                db,
                valid_sites,
                contrib_ids,
                shape_indices,
                direct_site_handles,
            );
        }
        Some(authored_line::Kind::Midpoint(mid)) => {
            if let Some(first) = mid.first.as_option() {
                collect_authored_source_bindings(
                    first,
                    db,
                    valid_sites,
                    contrib_ids,
                    shape_indices,
                    direct_site_handles,
                );
            }
            if let Some(second) = mid.second.as_option() {
                collect_authored_source_bindings(
                    second,
                    db,
                    valid_sites,
                    contrib_ids,
                    shape_indices,
                    direct_site_handles,
                );
            }
        }
        Some(authored_line::Kind::Mirror(_)) | None => {}
    }
}

fn collect_authored_source_bindings(
    src: &AuthoredLineSource,
    db: &DrawingBindings,
    valid_sites: &BTreeSet<(&str, &str)>,
    contrib_ids: &mut BTreeMap<String, String>,
    shape_indices: &mut BTreeMap<u32, String>,
    direct_site_handles: &mut BTreeMap<(String, String), String>,
) {
    let label_handle = clean_authored_source_handle(&src.label);
    match &src.kind {
        Some(authored_line_source::Kind::Segments(segs)) => {
            let seg_set: BTreeSet<&str> = segs.segments.iter().map(String::as_str).collect();
            if seg_set.is_empty() {
                return;
            }
            for rc in &db.run_contributions {
                let matches = seg_set.contains(rc.run_id.as_str())
                    || rc
                        .segment_handles
                        .iter()
                        .any(|sh| seg_set.contains(sh.as_str()));
                if !matches {
                    continue;
                }
                let handle = if !label_handle.is_empty() {
                    label_handle.clone()
                } else {
                    rc.run_id
                        .split('/')
                        .next()
                        .filter(|s| !s.is_empty())
                        .unwrap_or(rc.run_id.as_str())
                        .to_owned()
                };
                if !rc.contribution_id.is_empty() {
                    contrib_ids
                        .entry(rc.contribution_id.clone())
                        .or_insert_with(|| handle.clone());
                }
                shape_indices.entry(rc.shape_index).or_insert(handle);
            }
        }
        Some(authored_line_source::Kind::RailRow(row_name)) => {
            let handle = if !label_handle.is_empty() {
                label_handle
            } else {
                row_name.clone()
            };
            for rc in &db.run_contributions {
                if rc.run_id == *row_name
                    && matches!(
                        rc.kind.as_known(),
                        Some(
                            ContributionKind::CONTRIBUTION_WIRE
                                | ContributionKind::CONTRIBUTION_TERMINAL
                                | ContributionKind::CONTRIBUTION_KIND_UNSPECIFIED
                        ) | None
                    )
                {
                    if !rc.contribution_id.is_empty() {
                        contrib_ids
                            .entry(rc.contribution_id.clone())
                            .or_insert_with(|| handle.clone());
                    }
                    shape_indices
                        .entry(rc.shape_index)
                        .or_insert_with(|| handle.clone());
                }
            }
            for lo in &db.layer_ownership {
                if lo.owner_id == *row_name && !lo.is_via_cut && !lo.is_via_pad {
                    shape_indices
                        .entry(lo.shape_index)
                        .or_insert_with(|| handle.clone());
                }
            }
        }
        Some(authored_line_source::Kind::ChildSite(cs)) => {
            let handle = if !label_handle.is_empty() {
                label_handle
            } else if cs.child_site_key.is_empty() {
                format!("{}.{}", cs.instance, cs.child_port)
            } else {
                format!("{}.{}:{}", cs.instance, cs.child_port, cs.child_site_key)
            };
            for fc in &db.forwarded_copies {
                if fc.instance == cs.instance
                    && fc.child_port == cs.child_port
                    && fc.child_site_key == cs.child_site_key
                    && valid_sites.contains(&(fc.parent_port.as_str(), fc.parent_site_key.as_str()))
                {
                    direct_site_handles
                        .entry((fc.parent_port.clone(), fc.parent_site_key.clone()))
                        .or_insert_with(|| handle.clone());
                }
            }
        }
        Some(authored_line_source::Kind::ChildLandmark(_)) | None => {}
    }
}

// =============================================================================
// Derived Side Coverage & Feed Policy Rows
// =============================================================================

/// Expands a port's feed requirements into required choices (`Vec<(label, sites)>`),
/// excluding optional sites from every choice.
fn required_feed_choices(
    port: &InterfacePort,
    reqs: &[&Requirement],
) -> Vec<(String, Vec<String>)> {
    let optional_set: BTreeSet<&str> = port
        .sites
        .iter()
        .filter(|s| s.optional_site)
        .map(|s| s.key.as_str())
        .collect();
    let required_sites: Vec<String> = port
        .sites
        .iter()
        .filter(|s| !s.optional_site)
        .map(|s| s.key.clone())
        .collect();

    let mut choices: Vec<(String, Vec<String>)> = Vec::new();
    let mut has_explicit = false;
    for req in reqs {
        match &req.kind {
            Some(requirement::Kind::Connect(c)) => {
                has_explicit = true;
                let active: Vec<String> = c
                    .site_keys
                    .iter()
                    .filter(|k| !optional_set.contains(k.as_str()))
                    .cloned()
                    .collect();
                match c.form.as_known() {
                    Some(ConnectForm::CONNECT_FORM_ALL_OF) => {
                        for k in active {
                            choices.push((format_site_display(&port.name, &k), vec![k]));
                        }
                    }
                    Some(ConnectForm::CONNECT_FORM_ANY_OF) if !active.is_empty() => {
                        let label = format!("one of {}", active.join(", "));
                        choices.push((label, active));
                    }
                    _ => {}
                }
            }
            Some(requirement::Kind::WholeForward(wf)) => {
                has_explicit = true;
                let active: Vec<String> = if wf.site_keys.is_empty() {
                    required_sites.clone()
                } else {
                    wf.site_keys
                        .iter()
                        .filter(|k| !optional_set.contains(k.as_str()))
                        .cloned()
                        .collect()
                };
                for k in active {
                    choices.push((format_site_display(&port.name, &k), vec![k]));
                }
            }
            None => {}
        }
    }

    if !has_explicit {
        // Implicit sole site (or every non-optional site for legacy/unchecked multi-site ports).
        for k in required_sites {
            let label = if k.is_empty() {
                port.name.clone()
            } else {
                format_site_display(&port.name, &k)
            };
            choices.push((label, vec![k]));
        }
    }
    choices
}

/// Derives per-side feed coverage for a block port:
/// expands `all_of` / `all_sites` to singleton choices, keeps `any_of` as one
/// choice, includes implicit sole site, and excludes optional sites.
fn derive_side_coverage(
    port: &InterfacePort,
    reqs: &[&Requirement],
    offered_by_site: &BTreeMap<&str, BTreeSet<i32>>,
) -> Vec<SideCoverageItem> {
    let choices = required_feed_choices(port, reqs);
    let optional_set: BTreeSet<&str> = port
        .sites
        .iter()
        .filter(|s| s.optional_site)
        .map(|s| s.key.as_str())
        .collect();
    let mut out = Vec::with_capacity(4);
    for edge in ALL_EDGES {
        let Some(ename) = edge_name(edge) else {
            continue;
        };
        let offered_sites: Vec<String> = port
            .sites
            .iter()
            .filter(|s| {
                !optional_set.contains(s.key.as_str())
                    && offered_by_site
                        .get(s.key.as_str())
                        .is_some_and(|set| set.contains(&(edge as i32)))
            })
            .map(|s| s.key.clone())
            .collect();
        let mut choice_results = Vec::with_capacity(choices.len());
        let mut missing_choices = Vec::new();
        for (label, req_keys) in &choices {
            let on_side: Vec<String> = req_keys
                .iter()
                .filter(|k| {
                    offered_by_site
                        .get(k.as_str())
                        .is_some_and(|set| set.contains(&(edge as i32)))
                })
                .cloned()
                .collect();
            let covered = !on_side.is_empty();
            if !covered {
                missing_choices.push(label.clone());
            }
            choice_results.push(SideChoiceCoverage {
                choice_label: label.clone(),
                required_sites: req_keys.clone(),
                offered_sites: on_side,
                covered,
            });
        }
        let covers_all = !choices.is_empty() && missing_choices.is_empty();
        out.push(SideCoverageItem {
            side: ename.to_owned(),
            covers_all,
            offered_sites,
            choices: choice_results,
            missing_choices,
        });
    }
    out
}

/// For a private subcell cut (which has no block obligations), reports which
/// non-optional cut sites are offered on each side without inventing policy.
fn derive_side_coverage_private(
    port: &InterfacePort,
    offered_by_site: &BTreeMap<&str, BTreeSet<i32>>,
) -> Vec<SideCoverageItem> {
    let mut out = Vec::with_capacity(4);
    for edge in ALL_EDGES {
        let Some(ename) = edge_name(edge) else {
            continue;
        };
        let offered_sites: Vec<String> = port
            .sites
            .iter()
            .filter(|s| {
                !s.optional_site
                    && offered_by_site
                        .get(s.key.as_str())
                        .is_some_and(|set| set.contains(&(edge as i32)))
            })
            .map(|s| s.key.clone())
            .collect();
        out.push(SideCoverageItem {
            side: ename.to_owned(),
            covers_all: !offered_sites.is_empty(),
            offered_sites,
            choices: Vec::new(),
            missing_choices: Vec::new(),
        });
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn build_feed_policy_rows(
    port: &InterfacePort,
    reqs: &[&Requirement],
    port_entries: &[&InterfaceCheckEntry],
    occ: &str,
    owner_label: &str,
    checked: bool,
    unchecked: bool,
    report: Option<&InterfaceReport>,
) -> Vec<FeedPolicyRow> {
    let required_site_keys: BTreeSet<&str> = port
        .sites
        .iter()
        .filter(|s| !s.optional_site)
        .map(|s| s.key.as_str())
        .collect();
    let mut rows = Vec::new();

    if reqs.is_empty() {
        // Implicit sole site (if port has exactly one non-optional site).
        let active_sites: Vec<&Site> = port.sites.iter().filter(|s| !s.optional_site).collect();
        if active_sites.len() == 1 {
            let s = active_sites[0];
            let site_keys = vec![s.key.clone()];
            let sel =
                SelectionIdentity::requirement(occ, &port.name, "implicit_sole", &site_keys, None);
            let matched_entries = match_entries_for_row(port, &sel, &site_keys, port_entries);
            let (status, open_to_parent, covering, paths, attachments, ce, diags) =
                summarize_row_entries(
                    &matched_entries,
                    port.can_leave_open,
                    checked,
                    unchecked,
                    report,
                );
            let label = if s.key.is_empty() {
                "sole site".to_owned()
            } else {
                format!("sole site {}", s.key)
            };
            let detail = first_diag_message(&diags).unwrap_or_else(|| {
                format!(
                    "Implicit sole-site authored physical requirement on `{}` ({status}).",
                    port.name
                )
            });
            rows.push(FeedPolicyRow {
                selection_key: sel,
                form: "implicit_sole".to_owned(),
                label,
                requirement_kind_note: "authored physical requirement".to_owned(),
                site_keys,
                origin_kind: "own".to_owned(),
                origin_instance: String::new(),
                origin_port: String::new(),
                status: status.clone(),
                open_to_parent,
                covering_requirements: covering,
                component_paths: paths,
                attachments,
                counterexample: ce,
                inspector: InspectorFields {
                    rule: "connect".to_owned(),
                    source: first_diag_source(&diags),
                    owner: owner_label.to_owned(),
                    units: String::new(),
                    status,
                    detail,
                },
            });
        }
        return rows;
    }

    for req in reqs {
        let (origin_kind, origin_instance, origin_port) =
            match req.origin.as_option().and_then(|o| o.source.as_ref()) {
                Some(requirement_origin::Source::Child(ch)) => (
                    "child".to_owned(),
                    ch.instance.clone(),
                    ch.child_port.clone(),
                ),
                _ => ("own".to_owned(), String::new(), String::new()),
            };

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
                        let is_all_sites =
                            !required_site_keys.is_empty() && key_set == required_site_keys;
                        if is_all_sites {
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
                let sel = SelectionIdentity::requirement(
                    occ,
                    &port.name,
                    canonical_form,
                    &authored_keys,
                    None,
                );
                let matched_entries =
                    match_entries_for_row(port, &sel, &authored_keys, port_entries);
                let (status, open_to_parent, covering, paths, attachments, ce, diags) =
                    summarize_row_entries(
                        &matched_entries,
                        port.can_leave_open,
                        checked,
                        unchecked,
                        report,
                    );
                let detail = first_diag_message(&diags).unwrap_or_else(|| {
                    format!(
                        "Authored physical requirement `{label}` on `{}` ({status}).",
                        port.name
                    )
                });
                rows.push(FeedPolicyRow {
                    selection_key: sel,
                    form: display_form.to_owned(),
                    label,
                    requirement_kind_note: "authored physical requirement".to_owned(),
                    site_keys: authored_keys,
                    origin_kind,
                    origin_instance,
                    origin_port,
                    status: status.clone(),
                    open_to_parent,
                    covering_requirements: covering,
                    component_paths: paths,
                    attachments,
                    counterexample: ce,
                    inspector: InspectorFields {
                        rule: "connect".to_owned(),
                        source: first_diag_source(&diags),
                        owner: owner_label.to_owned(),
                        units: String::new(),
                        status,
                        detail,
                    },
                });
            }
            Some(requirement::Kind::WholeForward(wf)) => {
                let authored_keys = wf.site_keys.clone();
                let sel = SelectionIdentity::requirement(
                    occ,
                    &port.name,
                    "whole_forward",
                    &authored_keys,
                    Some((&wf.instance, &wf.child_port)),
                );
                let matched_entries =
                    match_entries_for_row(port, &sel, &authored_keys, port_entries);
                let (status, open_to_parent, covering, paths, attachments, ce, diags) =
                    summarize_row_entries(
                        &matched_entries,
                        port.can_leave_open,
                        checked,
                        unchecked,
                        report,
                    );
                let label = format!("whole forward from {}.{}", wf.instance, wf.child_port);
                let detail = first_diag_message(&diags).unwrap_or_else(|| {
                    format!(
                        "Authored whole-forward physical requirement from `{}.{}` on `{}` ({status}).",
                        wf.instance, wf.child_port, port.name
                    )
                });
                rows.push(FeedPolicyRow {
                    selection_key: sel,
                    form: "whole_forward".to_owned(),
                    label,
                    requirement_kind_note: "authored physical requirement".to_owned(),
                    site_keys: authored_keys,
                    origin_kind: "child".to_owned(),
                    origin_instance: wf.instance.clone(),
                    origin_port: wf.child_port.clone(),
                    status: status.clone(),
                    open_to_parent,
                    covering_requirements: covering,
                    component_paths: paths,
                    attachments,
                    counterexample: ce,
                    inspector: InspectorFields {
                        rule: "whole_forward".to_owned(),
                        source: first_diag_source(&diags),
                        owner: owner_label.to_owned(),
                        units: String::new(),
                        status,
                        detail,
                    },
                });
            }
            None => {}
        }
    }

    rows
}

/// Matches report entries that apply specifically to one [`FeedPolicyRow`]
/// (supporting independent statuses for repeated `connect` rows under one port
/// and preserving coverage failure linkage when child site keys differ from
/// the parent's public site keys), falling back to port-wide entries when no
/// row-specific entries exist.
fn match_entries_for_row<'a>(
    port: &InterfacePort,
    sel: &SelectionIdentity,
    site_keys: &[String],
    port_entries: &[&'a InterfaceCheckEntry],
) -> Vec<&'a InterfaceCheckEntry> {
    let key_set: BTreeSet<&str> = site_keys.iter().map(String::as_str).collect();
    let formatted_public_sites: BTreeSet<String> = site_keys
        .iter()
        .map(|k| {
            if k.is_empty() {
                port.name.clone()
            } else {
                format!("{}:{k}", port.name)
            }
        })
        .collect();
    let row_origins: BTreeSet<(&str, &str)> = port
        .sites
        .iter()
        .filter(|s| key_set.contains(s.key.as_str()))
        .flat_map(|s| s.origins.iter())
        .filter(|o| !o.instance.is_empty())
        .map(|o| (o.instance.as_str(), o.site_key.as_str()))
        .collect();

    let exact: Vec<&'a InterfaceCheckEntry> = port_entries
        .iter()
        .copied()
        .filter(|e| e.key == sel.public_key || e.key.ends_with(&sel.public_key))
        .collect();
    if !exact.is_empty() {
        return exact;
    }

    // Site-specific entries (e.g., `external_wiring:coverage:<port>:<idx>`):
    // match parent-level site keys, counterexample `connected_sites` naming one
    // of this row's public sites (even when `e.site_key` carries a child site
    // key under `e.occurrence_path`), parent-level `unfed_branches`, or child
    // origin `(occurrence_path, site_key)` backing one of this row's sites.
    let site_specific: Vec<&'a InterfaceCheckEntry> = port_entries
        .iter()
        .copied()
        .filter(|e| {
            if e.kind.as_known() != Some(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT)
            {
                return false;
            }
            let ce = e.counterexample.as_option();
            let parent_site_match = e.occurrence_path.is_empty()
                && !e.site_key.is_empty()
                && key_set.contains(e.site_key.as_str());
            let connected_site_match = ce.is_some_and(|c| {
                c.connected_sites
                    .iter()
                    .any(|cs| formatted_public_sites.contains(cs))
            });
            let parent_unfed_match = e.occurrence_path.is_empty()
                && ce.is_some_and(|c| {
                    c.unfed_branches.iter().any(|b| {
                        formatted_public_sites.contains(b)
                            || key_set.iter().any(|k| !k.is_empty() && b == *k)
                    })
                });
            let origin_match = !e.occurrence_path.is_empty()
                && ce.is_none_or(|c| c.connected_sites.is_empty())
                && row_origins.contains(&(e.occurrence_path.as_str(), e.site_key.as_str()));
            parent_site_match || connected_site_match || parent_unfed_match || origin_match
        })
        .collect();
    if !site_specific.is_empty() {
        return site_specific;
    }

    // Check if there are row-specific entries targeting OTHER rows of this port;
    // if so, avoid attributing another row's violation to this row.
    let has_other_row_specific = port_entries.iter().any(|e| {
        if e.kind.as_known() != Some(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT) {
            return false;
        }
        let other_parent_site = e.occurrence_path.is_empty()
            && !e.site_key.is_empty()
            && !key_set.contains(e.site_key.as_str());
        let other_connected_sites = e.counterexample.as_option().is_some_and(|c| {
            !c.connected_sites.is_empty()
                && !c
                    .connected_sites
                    .iter()
                    .any(|cs| formatted_public_sites.contains(cs))
        });
        other_parent_site || other_connected_sites
    });

    port_entries
        .iter()
        .copied()
        .filter(|e| {
            if e.kind.as_known() != Some(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT)
            {
                return false;
            }
            let ce = e.counterexample.as_option();
            let targets_other_connected = ce.is_some_and(|c| {
                !c.connected_sites.is_empty()
                    && !c
                        .connected_sites
                        .iter()
                        .any(|cs| formatted_public_sites.contains(cs))
            });
            if targets_other_connected {
                return false;
            }
            let port_level_or_child_coverage = e.site_key.is_empty()
                || (!e.occurrence_path.is_empty()
                    && ce.is_none_or(|c| c.connected_sites.is_empty()));
            port_level_or_child_coverage
                && !(has_other_row_specific
                    && e.status.as_known()
                        == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED))
        })
        .collect()
}

type RowSummary = (
    String,
    bool,
    Vec<String>,
    Vec<Vec<String>>,
    Vec<AttachmentEventItem>,
    Option<CounterexampleItem>,
    Vec<InterfaceDiagnosticItem>,
);

fn summarize_row_entries(
    entries: &[&InterfaceCheckEntry],
    can_leave_open: bool,
    checked: bool,
    unchecked: bool,
    report: Option<&InterfaceReport>,
) -> RowSummary {
    let mut covering = Vec::new();
    let mut paths = Vec::new();
    let mut attachments = Vec::new();
    let mut counterexample = None;
    let mut diagnostics = Vec::new();

    for e in entries {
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
            let item = convert_attachment(ev);
            if !attachments.contains(&item) {
                attachments.push(item);
            }
        }
        if let Some(ce) = e.counterexample.as_option() {
            merge_counterexamples(&mut counterexample, ce);
        }
        diagnostics.extend(convert_diagnostics(e));
    }

    let open_to_parent = !can_leave_open;
    let status = if let Some(viol) = entries.iter().find(|e| {
        e.status.as_known() == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
    }) {
        status_name(viol.status.as_known())
    } else if let Some(first) = entries.first() {
        match first.status.as_known() {
            Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_PASSED) if open_to_parent => {
                "open_obligation".to_owned()
            }
            other => status_name(other),
        }
    } else if unchecked || report.is_some_and(|r| !r.checked) {
        "unchecked".to_owned()
    } else if checked && open_to_parent {
        "open_obligation".to_owned()
    } else if checked {
        "passed".to_owned()
    } else {
        "unchecked".to_owned()
    };

    (
        status,
        open_to_parent,
        covering,
        paths,
        attachments,
        counterexample,
        diagnostics,
    )
}

fn aggregate_port_status(
    rows: &[FeedPolicyRow],
    entries: &[&InterfaceCheckEntry],
    checked: bool,
    unchecked: bool,
) -> String {
    if rows.iter().any(|r| r.status == "violated")
        || entries.iter().any(|e| {
            e.status.as_known() == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
        })
    {
        return "violated".to_owned();
    }
    if rows
        .iter()
        .any(|r| r.status == "covered_by_public_requirement")
    {
        return "covered_by_public_requirement".to_owned();
    }
    if rows.iter().any(|r| r.status == "satisfied_locally") {
        return "satisfied_locally".to_owned();
    }
    if rows.iter().any(|r| r.status == "deliberately_unused") {
        return "deliberately_unused".to_owned();
    }
    if rows.iter().any(|r| r.status == "open_obligation") {
        return "open_obligation".to_owned();
    }
    if unchecked || !checked {
        "unchecked".to_owned()
    } else {
        "passed".to_owned()
    }
}

pub(crate) fn guarantee_status(entry: Option<&InterfaceCheckEntry>) -> String {
    match entry {
        Some(e) => status_name(e.status.as_known()),
        None => "unchecked".to_owned(),
    }
}

#[must_use]
pub(crate) fn status_name(status: Option<InterfaceCheckStatus>) -> String {
    match status {
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY) => {
            "satisfied_locally".to_owned()
        }
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT) => {
            "covered_by_public_requirement".to_owned()
        }
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_DELIBERATELY_UNUSED) => {
            "deliberately_unused".to_owned()
        }
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED) => "violated".to_owned(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_PASSED) => "passed".to_owned(),
        Some(
            InterfaceCheckStatus::INTERFACE_CHECK_STATUS_UNCHECKED
            | InterfaceCheckStatus::INTERFACE_CHECK_STATUS_UNSPECIFIED,
        )
        | None => "unchecked".to_owned(),
    }
}

#[must_use]
pub(crate) fn convert_attachment(ev: &AttachmentEvent) -> AttachmentEventItem {
    let rect = ev
        .rect
        .as_option()
        .map(|r| [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64])
        .unwrap_or([0.0; 4]);
    AttachmentEventItem {
        instance: ev.instance.clone(),
        port: ev.port.clone(),
        site_key: ev.site_key.clone(),
        layer: ev.layer.clone(),
        rect,
        cut_count: ev.cut_count,
        parent_net: ev.parent_net.clone(),
        pad_rects: Vec::new(),
        cut_rects: Vec::new(),
        cut_layers: Vec::new(),
    }
}

#[must_use]
pub(crate) fn convert_counterexample(ce: &Counterexample) -> CounterexampleItem {
    CounterexampleItem {
        description: ce.description.clone(),
        connected_sites: ce.connected_sites.clone(),
        unfed_branches: ce.unfed_branches.clone(),
    }
}

pub(crate) fn merge_counterexamples(
    target: &mut Option<CounterexampleItem>,
    next: &Counterexample,
) {
    match target {
        None => *target = Some(convert_counterexample(next)),
        Some(existing) => {
            if !next.description.is_empty()
                && !existing
                    .description
                    .split('\n')
                    .any(|line| line == next.description)
            {
                if !existing.description.is_empty() {
                    existing.description.push('\n');
                }
                existing.description.push_str(&next.description);
            }
            for site in &next.connected_sites {
                if !existing.connected_sites.contains(site) {
                    existing.connected_sites.push(site.clone());
                }
            }
            for branch in &next.unfed_branches {
                if !existing.unfed_branches.contains(branch) {
                    existing.unfed_branches.push(branch.clone());
                }
            }
        }
    }
}

#[must_use]
pub(crate) fn convert_witnesses(entry: &InterfaceCheckEntry) -> Vec<MeasuredWitnessItem> {
    entry
        .witnesses
        .iter()
        .map(|w| MeasuredWitnessItem {
            label: w.label.clone(),
            unit: w.unit.clone(),
            actual: w.actual,
            requested: w.requested,
            detail: w.detail.clone(),
        })
        .collect()
}

#[must_use]
pub(crate) fn convert_diagnostics(entry: &InterfaceCheckEntry) -> Vec<InterfaceDiagnosticItem> {
    let status = status_name(entry.status.as_known());
    entry
        .diagnostics
        .iter()
        .map(|d: &InterfaceDiagnostic| InterfaceDiagnosticItem {
            key: entry.key.clone(),
            rule: d.rule.clone(),
            status: status.clone(),
            message: d.message.clone(),
            declaring_location: format_source_location(d.declaring_location.as_option()),
            using_location: format_source_location(d.using_location.as_option()),
            occurrence_path: entry.occurrence_path.clone(),
            port: entry.port.clone(),
            site_key: entry.site_key.clone(),
        })
        .collect()
}

#[must_use]
pub(crate) fn format_source_location(loc: Option<&SourceLocation>) -> String {
    let Some(loc) = loc else {
        return String::new();
    };
    if loc.file.is_empty() {
        return String::new();
    }
    if loc.line == 0 {
        loc.file.clone()
    } else if loc.column == 0 {
        format!("{}:{}", loc.file, loc.line)
    } else {
        format!("{}:{}:{}", loc.file, loc.line, loc.column)
    }
}

#[must_use]
pub(crate) fn format_site_display(port: &str, site_key: &str) -> String {
    if site_key.is_empty() {
        port.to_owned()
    } else {
        format!("{port}.{site_key}")
    }
}

/// The handle under which `DrawingBindings` records a site's authored span:
/// `port:site`, or the bare port for its single unnamed site.
fn site_source_handle(port: &str, site_key: &str) -> String {
    if site_key.is_empty() {
        port.to_owned()
    } else {
        format!("{port}:{site_key}")
    }
}

#[must_use]
pub(crate) fn format_origin_label(instance: &str, port: &str, site_key: &str) -> String {
    if site_key.is_empty() {
        format!("{instance}.{port}")
    } else {
        format!("{instance}.{port}.{site_key}")
    }
}

fn first_diag_source(diags: &[InterfaceDiagnosticItem]) -> String {
    diags
        .iter()
        .find_map(|d| {
            if !d.declaring_location.is_empty() {
                Some(d.declaring_location.clone())
            } else if !d.using_location.is_empty() {
                Some(d.using_location.clone())
            } else {
                None
            }
        })
        .unwrap_or_default()
}

fn first_diag_message(diags: &[InterfaceDiagnosticItem]) -> Option<String> {
    diags
        .iter()
        .find(|d| !d.message.is_empty())
        .map(|d| d.message.clone())
}

trait StrFallback {
    fn or_else_empty(self, f: impl FnOnce() -> String) -> String;
}

impl StrFallback for String {
    fn or_else_empty(self, f: impl FnOnce() -> String) -> String {
        if self.is_empty() { f() } else { self }
    }
}
