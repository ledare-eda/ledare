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
    AbutmentGuarantee, AttachmentEvent, Axis, CanonicalRegion, ConnectForm, ConnectRequirement,
    ContributionKind, Counterexample, DrawingBindings, InterfaceCheckEntry,
    InterfaceCheckEntryKind, InterfaceCheckStatus, InterfaceDiagnostic, InterfaceIdentity,
    InterfacePort, InterfaceReport, Landmark, MatingOfferGuarantee, PhysicalInterface,
    PublishedPositionGuarantee, Requirement, Site, SourceLocation, guarantee, requirement,
    requirement_origin,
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

/// What each part of a block's Interface scene is read from.
struct InterfaceContext<'a> {
    opts: &'a InterfaceBuildOptions<'a>,
    iface: &'a PhysicalInterface,
    /// The occurrence whose interface it is, empty for the block itself.
    occ: &'a str,
    owner_label: String,
    /// The outline in nm, or none where the interface has none.
    outline: Option<[i64; 4]>,
    /// No geometry: the drawing failed, and only the declarations are shown.
    declaration_only: bool,
    checked: bool,
    unchecked: bool,
    report_entries: &'a [InterfaceCheckEntry],
    entry_by_key: BTreeMap<&'a str, &'a InterfaceCheckEntry>,
    /// Where each source handle of `DrawingBindings` is authored, by its kind
    /// and its handle.
    handle_loc: BTreeMap<(&'a str, &'a str), String>,
}

impl<'a> InterfaceContext<'a> {
    fn new(
        opts: &'a InterfaceBuildOptions<'a>,
        iface: &'a PhysicalInterface,
        owner_label: String,
    ) -> Self {
        let report_entries = opts.report.map_or(&[][..], |r| r.entries.as_slice());
        let unchecked = iface.identity.as_option().is_some_and(|id| id.unchecked)
            || opts.report.is_some_and(|r| !r.checked);
        let outline = iface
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
        Self {
            opts,
            iface,
            occ: opts.occurrence_path,
            owner_label,
            outline,
            declaration_only: outline.is_none() && !any_site_geometry,
            checked: opts.report.map_or(!unchecked, |r| r.checked),
            unchecked,
            report_entries,
            entry_by_key: report_entries.iter().map(|e| (e.key.as_str(), e)).collect(),
            handle_loc: opts
                .drawing_bindings
                .map(source_handle_locations)
                .unwrap_or_default(),
        }
    }

    fn entry(&self, key: &str) -> Option<&'a InterfaceCheckEntry> {
        self.entry_by_key.get(key).copied()
    }

    /// Where a source handle is authored, or empty where that is not known.
    fn handle_source(&self, kind: &str, handle: &str) -> String {
        self.handle_loc
            .get(&(kind, handle))
            .cloned()
            .unwrap_or_default()
    }

    /// The status of a resource that the report says nothing against.
    fn unreported_status(&self) -> String {
        if self.checked {
            "passed".to_owned()
        } else {
            "unchecked".to_owned()
        }
    }
}

/// Source locations from `DrawingBindings` source handles, by kind and handle.
fn source_handle_locations(db: &DrawingBindings) -> BTreeMap<(&str, &str), String> {
    db.source_handles
        .iter()
        .filter_map(|sh| {
            let loc = format_source_location(sh.location.as_option());
            (!loc.is_empty()).then_some(((sh.kind.as_str(), sh.handle.as_str()), loc))
        })
        .collect()
}

/// What owns an interface's resources, as the inspector names it: the
/// occurrence, else the target, else the top cell.
fn interface_owner_label(occ: &str, target_label: &str, top_cell: &str) -> String {
    [occ, target_label]
        .into_iter()
        .find(|label| !label.is_empty())
        .unwrap_or(top_cell)
        .to_owned()
}

/// Builds a unified [`InterfaceScene`] from a [`PhysicalInterface`] and
/// optional [`DrawingBindings`] and [`InterfaceReport`].
///
/// Works cleanly from `PhysicalInterface` alone, from `InterfaceReport` alone
/// (failed-drawing declaration-only fallback), or from any combination.
#[must_use]
pub fn build_interface_scene(opts: &InterfaceBuildOptions<'_>) -> InterfaceScene {
    let Some(iface) = opts.interface else {
        return build_report_only_scene(opts);
    };

    let identity = iface.identity.as_option();
    let report_identity = opts.report.and_then(|r| r.identity.as_option());
    // The interface's own, else the report's.
    let identity_text = |field: fn(&InterfaceIdentity) -> &String| {
        [identity, report_identity]
            .into_iter()
            .flatten()
            .map(field)
            .find(|s| !s.is_empty())
            .cloned()
    };
    let target_label =
        identity_text(|id| &id.target_label).unwrap_or_else(|| opts.title_fallback.to_owned());
    let pdk = identity_text(|id| &id.pdk).unwrap_or_else(|| opts.pdk_fallback.to_owned());
    let top_cell = identity_text(|id| &id.top_cell).unwrap_or_default();
    let external_gds_cell = identity
        .and_then(|id| id.external_gds.as_option())
        .map(|eg| eg.gds_cell.clone())
        .filter(|s| !s.is_empty());

    let ctx = InterfaceContext::new(
        opts,
        iface,
        interface_owner_label(opts.occurrence_path, &target_label, &top_cell),
    );
    let guarantees = GuaranteeIndex::build(&ctx);
    // Landmarks in authored order (with line_at ticks and DrawingBindings-only
    // shared-source highlighting).
    let landmarks = iface
        .landmarks
        .iter()
        .map(|lm| build_landmark(&ctx, &guarantees, lm))
        .collect();
    let (ports, port_missing_feeds) = build_ports(&ctx, &guarantees);
    let port_groups = build_port_groups(iface, ctx.occ, &port_missing_feeds, |i| {
        ports[i].status == "violated"
    });
    let (diagnostics, internal_checks) =
        collect_report_diagnostics_and_internal_checks(ctx.report_entries, &ctx.owner_label);

    let enclosing_wiring_check = opts.is_private_subcell.then(|| {
        opts.enclosing_wiring_check
            .map(str::to_owned)
            .unwrap_or_else(|| {
                if target_label.is_empty() {
                    "enclosing:external_wiring".to_owned()
                } else {
                    format!("{target_label}:external_wiring")
                }
            })
    });

    InterfaceScene {
        target_label,
        pdk,
        top_cell,
        format_version: iface.format_version,
        semantics_version: iface.semantics_version,
        checked: ctx.checked,
        passed: opts.report.map(|r| r.passed),
        unchecked: ctx.unchecked,
        external_gds_cell,
        declaration_only: ctx.declaration_only,
        has_geometry: !ctx.declaration_only,
        is_private_subcell: opts.is_private_subcell,
        occurrence_path: ctx.occ.to_owned(),
        enclosing_wiring_check,
        outline: ctx.outline.map(rect_i64_to_f64),
        abutting_edges: guarantees.abutting_edges,
        landmarks,
        port_groups,
        ports,
        guarantees: guarantees.items,
        report_summary: opts.report.map(|r| r.summary.clone()).unwrap_or_default(),
        diagnostics,
        internal_checks,
    }
}

/// A block's guarantees, and what its edges, landmarks and sites take of them.
#[derive(Default)]
struct GuaranteeIndex<'a> {
    items: Vec<InterfaceGuaranteeItem>,
    abutting_edges: Vec<AbuttingEdgeItem>,
    /// The axis and the coordinate in nm of each landmark's `line_at`.
    line_at_by_landmark: BTreeMap<&'a str, (Axis, i64)>,
    /// The port, site key and side of each mating offer.
    mating_offers: BTreeSet<(&'a str, &'a str, i32)>,
}

impl<'a> GuaranteeIndex<'a> {
    fn build(ctx: &InterfaceContext<'a>) -> Self {
        let mut index = Self::default();
        for (idx, g) in ctx.iface.guarantees.iter().enumerate() {
            match &g.kind {
                Some(guarantee::Kind::Abutment(abut)) => index.add_abutment(ctx, idx, abut),
                Some(guarantee::Kind::PublishedPosition(pos)) => index.add_line_at(ctx, pos),
                Some(guarantee::Kind::MatingOffer(offer)) => index.add_mating_offer(ctx, offer),
                None => {}
            }
        }
        index
    }

    /// Adds an abutment, and those of its edges that no earlier one names.
    fn add_abutment(&mut self, ctx: &InterfaceContext<'a>, idx: usize, abut: &AbutmentGuarantee) {
        let edges: Vec<(port::Edge, &str)> = abut
            .edges
            .iter()
            .filter_map(|e| {
                let edge = e.as_known()?;
                Some((edge, edge_name(edge)?))
            })
            .collect();
        let names: Vec<&str> = edges.iter().map(|&(_, name)| name).collect();
        let item = guarantee_item(
            ctx,
            format!("guarantee:abutment:{idx}"),
            "abutment",
            "",
            format!("abut({})", names.join(", ")),
            String::new,
        );
        for (edge, ename) in edges {
            if self.abutting_edges.iter().any(|seen| seen.edge == ename) {
                continue;
            }
            self.abutting_edges.push(AbuttingEdgeItem {
                edge: ename.to_owned(),
                line: ctx.outline.and_then(|o| outline_edge_line(o, edge)),
                status: item.status.clone(),
                selection_key: SelectionIdentity::guarantee(ctx.occ, &format!("abut:{ename}")),
                inspector: InspectorFields {
                    rule: "abutment".to_owned(),
                    source: item.inspector.source.clone(),
                    owner: ctx.owner_label.clone(),
                    units: String::new(),
                    status: item.status.clone(),
                    detail: format!("Abutting {ename} edge."),
                },
            });
        }
        self.items.push(item);
    }

    fn add_line_at(&mut self, ctx: &InterfaceContext<'a>, pos: &'a PublishedPositionGuarantee) {
        let axis = pos.axis.as_known().unwrap_or(Axis::AXIS_UNSPECIFIED);
        self.line_at_by_landmark
            .insert(pos.landmark.as_str(), (axis, pos.coordinate_nm));
        let coord_kw = match axis {
            Axis::AXIS_VERTICAL => "x",
            Axis::AXIS_HORIZONTAL => "y",
            Axis::AXIS_UNSPECIFIED => "pos",
        };
        self.items.push(guarantee_item(
            ctx,
            line_at_key(&pos.landmark),
            "line_at",
            "nm",
            format!(
                "line_at({}, {coord_kw} = {} nm)",
                pos.landmark, pos.coordinate_nm
            ),
            || ctx.handle_source("landmark", &pos.landmark),
        ));
    }

    fn add_mating_offer(&mut self, ctx: &InterfaceContext<'a>, offer: &'a MatingOfferGuarantee) {
        let Some(edge) = offer.side.as_known() else {
            return;
        };
        let Some(ename) = edge_name(edge) else {
            return;
        };
        self.mating_offers
            .insert((offer.port.as_str(), offer.site_key.as_str(), edge as i32));
        let rule = mating_rule(offer.continuable);
        let site_display = format_site_display(&offer.port, &offer.site_key);
        self.items.push(guarantee_item(
            ctx,
            mating_offer_key(&offer.port, &offer.site_key, ename),
            rule,
            "nm",
            format!("{rule}({site_display}, {ename})"),
            String::new,
        ));
    }
}

/// One guarantee with what the report's entry under `key` says of it. Its
/// source is its first diagnostic's, else `source_fallback`'s.
fn guarantee_item(
    ctx: &InterfaceContext<'_>,
    key: String,
    rule: &str,
    units: &str,
    label: String,
    source_fallback: impl FnOnce() -> String,
) -> InterfaceGuaranteeItem {
    let entry = ctx.entry(&key);
    let status = guarantee_status(entry);
    let diagnostics = entry.map(convert_diagnostics).unwrap_or_default();
    InterfaceGuaranteeItem {
        kind: rule.to_owned(),
        status: status.clone(),
        selection_key: SelectionIdentity::guarantee(ctx.occ, &key),
        witnesses: entry.map(convert_witnesses).unwrap_or_default(),
        inspector: InspectorFields {
            rule: rule.to_owned(),
            source: first_diag_source(&diagnostics).or_else_empty(source_fallback),
            owner: ctx.owner_label.clone(),
            units: units.to_owned(),
            status,
            detail: first_diag_message(&diagnostics).unwrap_or_else(|| label.clone()),
        },
        diagnostics,
        key,
        label,
    }
}

/// The report's key of a landmark's `line_at`.
pub(super) fn line_at_key(landmark: &str) -> String {
    format!("guarantee:line_at:{landmark}")
}

/// The report's key of a site's mating offer on its side `side`.
pub(super) fn mating_offer_key(port: &str, site_key: &str, side: &str) -> String {
    format!("guarantee:mating_offer:{port}:{site_key}:{side}")
}

/// The rule that a mating end is offered by.
pub(super) fn mating_rule(continuable: bool) -> &'static str {
    if continuable {
        "continuable"
    } else {
        "reaches"
    }
}

fn build_landmark(
    ctx: &InterfaceContext<'_>,
    guarantees: &GuaranteeIndex<'_>,
    lm: &Landmark,
) -> InterfaceLandmarkItem {
    let axis = lm.axis.as_known().unwrap_or(Axis::AXIS_UNSPECIFIED);
    let axis_str = axis_name(axis);
    let coord_nm = lm.coordinate_quarter_nm as f64 / 4.0;
    let source = ctx.handle_source("landmark", &lm.name);
    let published_position = guarantees
        .line_at_by_landmark
        .get(lm.name.as_str())
        .map(|&(axis, requested_nm)| build_line_at_tick(ctx, lm, axis, requested_nm, &source));

    let status = published_position
        .as_ref()
        .map_or_else(|| ctx.unreported_status(), |t| t.status.clone());
    let detail = published_position.as_ref().map_or_else(
        || {
            format!(
                "{axis_str} landmark `{}` at {} nm ({} quarter-nm).",
                lm.name, coord_nm, lm.coordinate_quarter_nm
            )
        },
        |t| t.inspector.detail.clone(),
    );
    InterfaceLandmarkItem {
        name: lm.name.clone(),
        axis: axis_str.to_owned(),
        coordinate_quarter_nm: lm.coordinate_quarter_nm,
        coordinate_nm: coord_nm,
        line: ctx
            .outline
            .and_then(|o| landmark_line_in_outline(o, axis, lm.coordinate_quarter_nm)),
        selection_key: SelectionIdentity::landmark(ctx.occ, &lm.name),
        published_position,
        shared_sources: resolve_landmark_shared_sources(
            &lm.name,
            ctx.opts.drawing_bindings,
            ctx.opts.authored_interface,
            ctx.iface,
            ctx.occ,
        ),
        inspector: InspectorFields {
            rule: "landmark".to_owned(),
            source,
            owner: ctx.owner_label.clone(),
            units: "quarter_nm".to_owned(),
            status,
            detail,
        },
    }
}

/// The tick of a landmark whose `line_at` asks for `requested_nm` on `axis`,
/// where the report measured it, else where the interface publishes it.
fn build_line_at_tick(
    ctx: &InterfaceContext<'_>,
    lm: &Landmark,
    axis: Axis,
    requested_nm: i64,
    landmark_source: &str,
) -> LineAtTickItem {
    let key = line_at_key(&lm.name);
    let entry = ctx.entry(&key);
    let status = guarantee_status(entry);
    let diagnostics = entry.map(convert_diagnostics).unwrap_or_default();
    let actual_qnm = entry
        .and_then(|e| e.witnesses.first().map(|w| w.actual))
        .unwrap_or(lm.coordinate_quarter_nm);
    let actual_nm = actual_qnm as f64 / 4.0;
    let requested_qnm = requested_nm.saturating_mul(4);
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
        tick_point: ctx
            .outline
            .and_then(|o| landmark_tick_point(o, axis, actual_qnm, [0.0, 0.0])),
        status: status.clone(),
        selection_key: SelectionIdentity::guarantee(ctx.occ, &key),
        inspector: InspectorFields {
            rule: "line_at".to_owned(),
            source: first_diag_source(&diagnostics).or_else_empty(|| landmark_source.to_owned()),
            owner: ctx.owner_label.clone(),
            units: "nm".to_owned(),
            status,
            detail,
        },
        diagnostics,
    }
}

/// The feeds that each port misses, by the port's name.
pub(super) type MissingFeedsByPort<'a> = BTreeMap<&'a str, Vec<MissingFeedItem>>;

/// The ports in exact schematic order, and the feeds that they miss.
fn build_ports<'a>(
    ctx: &InterfaceContext<'a>,
    guarantees: &GuaranteeIndex<'_>,
) -> (Vec<InterfacePortItem>, MissingFeedsByPort<'a>) {
    let reqs_by_port = requirements_by_port(ctx.iface);
    let mut ports = Vec::with_capacity(ctx.iface.ports.len());
    let mut missing_feeds = MissingFeedsByPort::new();
    for p in &ctx.iface.ports {
        let port_reqs = reqs_by_port
            .get(p.name.as_str())
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let (item, missing) = build_port(ctx, guarantees, p, port_reqs);
        ports.push(item);
        missing_feeds
            .entry(p.name.as_str())
            .or_default()
            .extend(missing);
    }
    (ports, missing_feeds)
}

/// An interface's requirements by their port's name, in authored order.
pub(super) fn requirements_by_port(iface: &PhysicalInterface) -> BTreeMap<&str, Vec<&Requirement>> {
    let mut by_port: BTreeMap<&str, Vec<&Requirement>> = BTreeMap::new();
    for req in &iface.requirements {
        by_port.entry(req.port.as_str()).or_default().push(req);
    }
    by_port
}

fn build_port(
    ctx: &InterfaceContext<'_>,
    guarantees: &GuaranteeIndex<'_>,
    p: &InterfacePort,
    port_reqs: &[&Requirement],
) -> (InterfacePortItem, Vec<MissingFeedItem>) {
    let is_private_subcell = ctx.opts.is_private_subcell;
    let port_entries = port_report_entries(ctx, p);

    // Build sites in authored order.
    let mut sites: Vec<InterfaceSiteItem> = Vec::with_capacity(p.sites.len());
    let mut offered_sides_by_site: BTreeMap<&str, BTreeSet<i32>> = BTreeMap::new();
    for s in &p.sites {
        let (site, offered) = build_site(ctx, guarantees, p, s, &port_entries);
        sites.push(site);
        offered_sides_by_site.insert(s.key.as_str(), offered);
    }

    // Derived side coverage for this port (excluding optional sites from all
    // feed choices).
    let side_coverage = if is_private_subcell {
        derive_side_coverage_private(p, &offered_sides_by_site)
    } else {
        derive_side_coverage(p, port_reqs, &offered_sides_by_site)
    };

    // Feed policy rows (omitted for private subcells per proposal: private
    // subcells show access and landmarks, omit block obligations, and link
    // to the enclosing block's wiring check).
    let policy_rows = if is_private_subcell {
        Vec::new()
    } else {
        build_feed_policy_rows(ctx, p, port_reqs, &port_entries)
    };

    let status = aggregate_port_status(&policy_rows, &port_entries, ctx.checked, ctx.unchecked);
    let missing_feeds = port_missing_feeds(ctx, p, &policy_rows, &port_entries);

    // Extract `can_leave_open` witness detail if present.
    let can_leave_open_detail = ctx
        .entry(&format!("external_wiring:can_leave_open:{}", p.name))
        .and_then(|e| e.witnesses.first())
        .map(|w| w.detail.clone())
        .unwrap_or_default();
    let detail = if is_private_subcell {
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
    let item = InterfacePortItem {
        name: p.name.clone(),
        group: p.group.clone(),
        can_leave_open: !is_private_subcell && p.can_leave_open,
        can_leave_open_detail,
        single_unnamed_site: p.single_unnamed_site,
        selection_key: SelectionIdentity::port(ctx.occ, &p.name),
        sites,
        side_coverage,
        unfed_internal_branches: unfed_internal_branches(&policy_rows, &port_entries),
        policy_rows,
        status: status.clone(),
        inspector: InspectorFields {
            rule: if is_private_subcell {
                "private_cut_port".to_owned()
            } else {
                "port".to_owned()
            },
            source: ctx
                .handle_source("port", &p.name)
                .or_else_empty(|| ctx.handle_source("forward", &p.name)),
            owner: ctx.owner_label.clone(),
            units: String::new(),
            status,
            detail,
        },
    };
    (item, missing_feeds)
}

/// All report entries referencing port `p` (excluding internal-net checks,
/// which belong solely in `internal_checks`, and child-local occurrence
/// entries like `open_pin` or `via_landing` whose `port` names the child's own
/// port rather than an enclosing parent port).
fn port_report_entries<'a>(
    ctx: &InterfaceContext<'a>,
    p: &InterfacePort,
) -> Vec<&'a InterfaceCheckEntry> {
    let occ = ctx.occ;
    ctx.report_entries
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
        .collect()
}

fn entry_is_violated(e: &InterfaceCheckEntry) -> bool {
    e.status.as_known() == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
}

/// The branches inside a block that a port's counterexamples leave unfed: its
/// policy rows', then its violated entries', each branch once.
fn unfed_internal_branches(
    policy_rows: &[FeedPolicyRow],
    port_entries: &[&InterfaceCheckEntry],
) -> Vec<String> {
    let of_rows = policy_rows
        .iter()
        .filter_map(|row| row.counterexample.as_ref())
        .flat_map(|ce| &ce.unfed_branches);
    let of_entries = port_entries
        .iter()
        .filter(|e| entry_is_violated(e))
        .filter_map(|e| e.counterexample.as_option())
        .flat_map(|ce| &ce.unfed_branches);
    let mut branches: Vec<String> = Vec::new();
    for b in of_rows.chain(of_entries) {
        if !branches.contains(b) {
            branches.push(b.clone());
        }
    }
    branches
}

/// The feeds that port `p` misses, which its collapsed group shows: its
/// violated policy rows', or where none is, its violated entries'.
fn port_missing_feeds(
    ctx: &InterfaceContext<'_>,
    p: &InterfacePort,
    policy_rows: &[FeedPolicyRow],
    port_entries: &[&InterfaceCheckEntry],
) -> Vec<MissingFeedItem> {
    let of_rows: Vec<MissingFeedItem> = policy_rows
        .iter()
        .filter(|row| row.status == "violated")
        .map(|row| MissingFeedItem {
            instance: ctx.occ.to_owned(),
            port: p.name.clone(),
            site_key: row.site_keys.first().cloned().unwrap_or_default(),
            detail: row.inspector.detail.clone(),
            selection_key: row.selection_key.clone(),
        })
        .collect();
    if !of_rows.is_empty() {
        return of_rows;
    }
    port_entries
        .iter()
        .filter(|e| entry_is_violated(e))
        .map(|e| {
            let instance = if e.occurrence_path.is_empty() {
                ctx.occ
            } else {
                e.occurrence_path.as_str()
            };
            MissingFeedItem {
                instance: instance.to_owned(),
                port: p.name.clone(),
                site_key: e.site_key.clone(),
                detail: e
                    .diagnostics
                    .first()
                    .map(|d| d.message.clone())
                    .unwrap_or_else(|| format!("violated check {}", e.key)),
                selection_key: SelectionIdentity::site(instance, &p.name, &e.site_key),
            }
        })
        .collect()
}

/// Builds one site of port `p`, and the sides that it offers a mating end on.
fn build_site(
    ctx: &InterfaceContext<'_>,
    guarantees: &GuaranteeIndex<'_>,
    p: &InterfacePort,
    s: &Site,
    port_entries: &[&InterfaceCheckEntry],
) -> (InterfaceSiteItem, BTreeSet<i32>) {
    let rects = s.region.as_option().map(slabs_to_rects).unwrap_or_default();
    // The metal that is drawn: none where only the declarations are shown.
    let shown_rects: &[[i64; 4]] = if ctx.declaration_only { &[] } else { &rects };

    let designated = build_designated_strip(ctx, p, s);
    let mut offered: BTreeSet<i32> = s
        .designated
        .as_option()
        .filter(|_| designated.is_some())
        .map(|d| {
            d.mating_ends
                .iter()
                .filter_map(|end| end.side.as_known())
                .filter(|&edge| edge_name(edge).is_some())
                .map(|edge| edge as i32)
                .collect()
        })
        .unwrap_or_default();
    // Also include mating offers declared in `iface.guarantees` even if
    // `designated` was omitted or declaration-only.
    offered.extend(
        ALL_EDGES
            .into_iter()
            .map(|edge| edge as i32)
            .filter(|&edge| {
                guarantees
                    .mating_offers
                    .contains(&(p.name.as_str(), s.key.as_str(), edge))
            }),
    );

    // Incidental edge metal: outline edges touched by site metal without
    // an offered mating end on that edge.
    let incidental_edge_sides = ctx
        .outline
        .map(|outline| incidental_edges_for_rects(&rects, outline, &offered))
        .unwrap_or_default();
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

    let violated = port_entries
        .iter()
        .any(|e| e.occurrence_path == ctx.occ && e.site_key == s.key && entry_is_violated(e));
    let status = if violated {
        "violated".to_owned()
    } else {
        ctx.unreported_status()
    };
    let detail = site_detail(p, s, &origins, &incidental_edge_sides);

    let item = InterfaceSiteItem {
        key: s.key.clone(),
        display_name: format_site_display(&p.name, &s.key),
        layer: s.layer.clone(),
        optional_site: s.optional_site,
        access_role: site_access_role(s).to_owned(),
        straight_orientation: axis_name(
            s.straight_orientation
                .as_known()
                .unwrap_or(Axis::AXIS_UNSPECIFIED),
        )
        .to_owned(),
        selection_key: SelectionIdentity::site(ctx.occ, &p.name, &s.key),
        loops: region_loops_f64(shown_rects),
        hit_rects: shown_rects.iter().copied().map(rect_i64_to_f64).collect(),
        bounds: rects_bounds_i64(shown_rects).map(rect_i64_to_f64),
        anchor: interior_anchor(shown_rects),
        designated,
        incidental_edge_sides,
        origins,
        attachments: site_attachments(ctx, p, s, &rects, port_entries),
        status: status.clone(),
        inspector: InspectorFields {
            rule: site_rule(s).to_owned(),
            source: ctx.handle_source("site", &site_source_handle(&p.name, &s.key)),
            owner: ctx.owner_label.clone(),
            units: "nm".to_owned(),
            status,
            detail,
        },
    };
    (item, offered)
}

/// Whether a site is one that the parent must reach or an extra one.
pub(super) fn site_access_role(s: &Site) -> &'static str {
    if s.optional_site {
        "extra_access"
    } else {
        "required_access"
    }
}

/// The rule that the inspector names for a site.
pub(super) fn site_rule(s: &Site) -> &'static str {
    if s.optional_site {
        "optional_site"
    } else {
        "site"
    }
}

fn site_detail(
    p: &InterfacePort,
    s: &Site,
    origins: &[SiteOriginItem],
    incidental_edge_sides: &[String],
) -> String {
    let mut parts = vec![format!(
        "Site `{}` on `{}` ({})",
        format_site_display(&p.name, &s.key),
        s.layer,
        if s.optional_site {
            "extra access"
        } else {
            "access site"
        }
    )];
    if !origins.is_empty() {
        parts.push(format_origins(origins));
    }
    if !incidental_edge_sides.is_empty() {
        parts.push(format!(
            "incidental edge metal on {}",
            incidental_edge_sides.join(", ")
        ));
    }
    parts.join("; ")
}

/// The child sites that a site is of, as the inspector lists them.
pub(super) fn format_origins(origins: &[SiteOriginItem]) -> String {
    let labels: Vec<String> = origins
        .iter()
        .map(|o| format_origin_label(&o.instance, &o.port, &o.site_key))
        .collect();
    format!("origins: {}", labels.join(", "))
}

/// The attachment events that belong to an exported site, each once: by direct
/// occurrence identity or explicit `SiteOrigin` ownership (never matching
/// unrelated child instances by port+site spelling).
fn site_attachments(
    ctx: &InterfaceContext<'_>,
    p: &InterfacePort,
    s: &Site,
    rects: &[[i64; 4]],
    port_entries: &[&InterfaceCheckEntry],
) -> Vec<AttachmentEventItem> {
    let mut attachments: Vec<AttachmentEventItem> = Vec::new();
    for ev in port_entries.iter().flat_map(|e| &e.attachment_events) {
        if attachment_matches_site(ev, ctx.occ, p, s, rects) {
            let item = convert_attachment(ev);
            if !attachments.contains(&item) {
                attachments.push(item);
            }
        }
    }
    attachments
}

/// The width in nm of a designated strip that lies along `orientation`.
pub(super) fn strip_width_nm(strip: [i64; 4], orientation: Axis) -> i64 {
    let [x0, y0, x1, y1] = strip;
    match orientation {
        Axis::AXIS_HORIZONTAL => y1 - y0,
        Axis::AXIS_VERTICAL => x1 - x0,
        Axis::AXIS_UNSPECIFIED => (x1 - x0).min(y1 - y0),
    }
}

/// A site's designated conductor strip and its mating and continuable ends,
/// or none where it has no strip or no geometry is shown.
fn build_designated_strip(
    ctx: &InterfaceContext<'_>,
    p: &InterfacePort,
    s: &Site,
) -> Option<DesignatedStripItem> {
    let d = s.designated.as_option()?;
    if ctx.declaration_only || d.x0 >= d.x1 || d.y0 >= d.y1 {
        return None;
    }
    let strip = [d.x0, d.y0, d.x1, d.y1];
    let orient = d.orientation.as_known().unwrap_or(Axis::AXIS_UNSPECIFIED);
    let width_nm = strip_width_nm(strip, orient);
    let mating_ends = d
        .mating_ends
        .iter()
        .filter_map(|end| {
            let edge = end.side.as_known()?;
            let ename = edge_name(edge)?;
            let key = mating_offer_key(&p.name, &s.key, ename);
            let entry = ctx.entry(&key);
            let status = guarantee_status(entry);
            let rule = mating_rule(end.continuable);
            Some(MatingEndMarkItem {
                side: ename.to_owned(),
                continuable: end.continuable,
                outward_direction: edge_outward_dir(edge),
                end_segment: strip_end_segment(strip, edge),
                width_nm,
                used_by_parent: false,
                status: status.clone(),
                selection_key: SelectionIdentity::guarantee(ctx.occ, &key),
                inspector: InspectorFields {
                    rule: rule.to_owned(),
                    source: entry
                        .map(|e| first_diag_source(&convert_diagnostics(e)))
                        .unwrap_or_default(),
                    owner: ctx.owner_label.clone(),
                    units: "nm".to_owned(),
                    status,
                    detail: format!(
                        "Offered {rule} end on {ename} edge ({} width {width_nm} nm).",
                        s.layer
                    ),
                },
            })
        })
        .collect();
    Some(DesignatedStripItem {
        orientation: axis_name(orient).to_owned(),
        layer: s.layer.clone(),
        rect: rect_i64_to_f64(strip),
        width_nm,
        mating_ends,
    })
}

/// The ordered port groups of an interface at `occ`, matching the schematic
/// inspector, bubbling up any missing feeds so collapsed groups stay truthful.
/// A placed child's keep its order however it is reflected or turned.
/// `is_violated` says whether the port at a place in the interface's list is.
pub(super) fn build_port_groups(
    iface: &PhysicalInterface,
    occ: &str,
    missing_feeds: &MissingFeedsByPort<'_>,
    is_violated: impl Fn(usize) -> bool,
) -> Vec<InterfacePortGroupItem> {
    let port_index_by_name: BTreeMap<&str, usize> = iface
        .ports
        .iter()
        .enumerate()
        .map(|(i, p)| (p.name.as_str(), i))
        .collect();
    iface
        .port_groups
        .iter()
        .map(|pg| {
            let port_indices: Vec<usize> = pg
                .ports
                .iter()
                .filter_map(|name| port_index_by_name.get(name.as_str()).copied())
                .collect();
            let missing_feeds: Vec<MissingFeedItem> = pg
                .ports
                .iter()
                .filter_map(|name| missing_feeds.get(name.as_str()))
                .flatten()
                .cloned()
                .collect();
            InterfacePortGroupItem {
                name: pg.name.clone(),
                has_warning: !missing_feeds.is_empty()
                    || port_indices.iter().any(|&i| is_violated(i)),
                port_indices,
                port_names: pg.ports.clone(),
                selection_key: SelectionIdentity::port_group(occ, &pg.name),
                missing_feeds,
            }
        })
        .collect()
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
    let owner_label = interface_owner_label(occ, &target_label, &top_cell);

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

/// Where a feed policy row's requirement is authored: on the port itself
/// (`"own"`), or on a child's port (`"child"`).
pub(super) struct RowOrigin {
    pub(super) kind: &'static str,
    pub(super) instance: String,
    pub(super) port: String,
}

impl RowOrigin {
    pub(super) fn child(instance: &str, port: &str) -> Self {
        Self {
            kind: "child",
            instance: instance.to_owned(),
            port: port.to_owned(),
        }
    }
}

/// A feed policy row as it is authored, before what the report says of it.
pub(super) struct AuthoredPolicyRow {
    pub(super) selection_key: SelectionIdentity,
    pub(super) form: &'static str,
    pub(super) label: String,
    /// In authored order.
    pub(super) site_keys: Vec<String>,
    pub(super) origin: RowOrigin,
}

/// What the report's entries say of one feed policy row.
#[derive(Default)]
pub(super) struct RowSummary {
    pub(super) status: String,
    pub(super) open_to_parent: bool,
    pub(super) covering_requirements: Vec<String>,
    pub(super) component_paths: Vec<Vec<String>>,
    pub(super) attachments: Vec<AttachmentEventItem>,
    pub(super) counterexample: Option<CounterexampleItem>,
    pub(super) diagnostics: Vec<InterfaceDiagnosticItem>,
}

impl RowSummary {
    /// Adds what `entry` says that no earlier one did, and all its
    /// diagnostics, repeated ones too, with those of its attachment events
    /// that `is_of_row` accepts. Leaves the status.
    pub(super) fn add_entry(
        &mut self,
        entry: &InterfaceCheckEntry,
        is_of_row: impl Fn(&AttachmentEvent) -> bool,
    ) {
        for c in &entry.covering_requirements {
            if !self.covering_requirements.contains(c) {
                self.covering_requirements.push(c.clone());
            }
        }
        for cp in &entry.component_paths {
            if !self.component_paths.contains(&cp.nodes) {
                self.component_paths.push(cp.nodes.clone());
            }
        }
        for ev in entry.attachment_events.iter().filter(|ev| is_of_row(ev)) {
            let item = convert_attachment(ev);
            if !self.attachments.contains(&item) {
                self.attachments.push(item);
            }
        }
        if let Some(ce) = entry.counterexample.as_option() {
            merge_counterexamples(&mut self.counterexample, ce);
        }
        self.diagnostics.extend(convert_diagnostics(entry));
    }
}

impl AuthoredPolicyRow {
    /// The row with what the report says of it, and the inspector's owner,
    /// source and detail.
    pub(super) fn reported(
        self,
        summary: RowSummary,
        owner: &str,
        source: String,
        detail: String,
    ) -> FeedPolicyRow {
        FeedPolicyRow {
            selection_key: self.selection_key,
            form: self.form.to_owned(),
            label: self.label,
            requirement_kind_note: "authored physical requirement".to_owned(),
            site_keys: self.site_keys,
            origin_kind: self.origin.kind.to_owned(),
            origin_instance: self.origin.instance,
            origin_port: self.origin.port,
            status: summary.status.clone(),
            open_to_parent: summary.open_to_parent,
            covering_requirements: summary.covering_requirements,
            component_paths: summary.component_paths,
            attachments: summary.attachments,
            counterexample: summary.counterexample,
            inspector: InspectorFields {
                rule: if self.form == "whole_forward" {
                    "whole_forward".to_owned()
                } else {
                    "connect".to_owned()
                },
                source,
                owner: owner.to_owned(),
                units: String::new(),
                status: summary.status,
                detail,
            },
        }
    }
}

/// The feed policy rows that port `port` of the interface at `occ` is authored
/// with: one for each requirement, or without any, one for the port's only
/// non-optional site. `connect_origin` says where a row that is no whole
/// forward is from, given its requirement, if it has one.
pub(super) fn authored_policy_rows(
    occ: &str,
    port: &InterfacePort,
    reqs: &[&Requirement],
    connect_origin: impl Fn(Option<&Requirement>) -> RowOrigin,
) -> Vec<AuthoredPolicyRow> {
    let required_sites: Vec<&Site> = port.sites.iter().filter(|s| !s.optional_site).collect();
    if reqs.is_empty() {
        let &[sole] = required_sites.as_slice() else {
            return Vec::new();
        };
        let site_keys = vec![sole.key.clone()];
        return vec![AuthoredPolicyRow {
            selection_key: SelectionIdentity::requirement(
                occ,
                &port.name,
                "implicit_sole",
                &site_keys,
                None,
            ),
            form: "implicit_sole",
            label: if sole.key.is_empty() {
                "sole site".to_owned()
            } else {
                format!("sole site {}", sole.key)
            },
            site_keys,
            origin: connect_origin(None),
        }];
    }

    let required_site_keys: BTreeSet<&str> =
        required_sites.iter().map(|s| s.key.as_str()).collect();
    reqs.iter()
        .filter_map(|&req| match req.kind.as_ref()? {
            requirement::Kind::Connect(c) => {
                let (canonical_form, form, label) = connect_form(c, &required_site_keys);
                Some(AuthoredPolicyRow {
                    selection_key: SelectionIdentity::requirement(
                        occ,
                        &port.name,
                        canonical_form,
                        &c.site_keys,
                        None,
                    ),
                    form,
                    label,
                    site_keys: c.site_keys.clone(),
                    origin: connect_origin(Some(req)),
                })
            }
            requirement::Kind::WholeForward(wf) => Some(AuthoredPolicyRow {
                selection_key: SelectionIdentity::requirement(
                    occ,
                    &port.name,
                    "whole_forward",
                    &wf.site_keys,
                    Some((&wf.instance, &wf.child_port)),
                ),
                form: "whole_forward",
                label: format!("whole forward from {}.{}", wf.instance, wf.child_port),
                site_keys: wf.site_keys.clone(),
                origin: RowOrigin::child(&wf.instance, &wf.child_port),
            }),
        })
        .collect()
}

/// The form of a `connect` by which a selection names it, the one that is
/// shown, which tells `all_sites` from another `all_of`, and its label.
fn connect_form(
    c: &ConnectRequirement,
    required_site_keys: &BTreeSet<&str>,
) -> (&'static str, &'static str, String) {
    let listed = c.site_keys.join(", ");
    match c.form.as_known() {
        Some(ConnectForm::CONNECT_FORM_ANY_OF) => ("any_of", "any_of", format!("one of {listed}")),
        Some(ConnectForm::CONNECT_FORM_ALL_OF) => {
            let key_set: BTreeSet<&str> = c.site_keys.iter().map(String::as_str).collect();
            if !required_site_keys.is_empty() && key_set == *required_site_keys {
                ("all_of", "all_sites", format!("all sites ({listed})"))
            } else {
                ("all_of", "all_of", format!("all of {listed}"))
            }
        }
        _ => ("unspecified", "unspecified", listed),
    }
}

/// The feed policy rows of one of the block's own ports, each with what the
/// report's entries on it say.
fn build_feed_policy_rows(
    ctx: &InterfaceContext<'_>,
    port: &InterfacePort,
    reqs: &[&Requirement],
    port_entries: &[&InterfaceCheckEntry],
) -> Vec<FeedPolicyRow> {
    let connect_origin =
        |req: Option<&Requirement>| match req.and_then(|r| r.origin.as_option()?.source.as_ref()) {
            Some(requirement_origin::Source::Child(ch)) => {
                RowOrigin::child(&ch.instance, &ch.child_port)
            }
            _ => RowOrigin {
                kind: "own",
                instance: String::new(),
                port: String::new(),
            },
        };
    authored_policy_rows(ctx.occ, port, reqs, connect_origin)
        .into_iter()
        .map(|row| {
            let entries =
                match_entries_for_row(port, &row.selection_key, &row.site_keys, port_entries);
            let summary = summarize_row_entries(ctx, &entries, port.can_leave_open);
            let status = &summary.status;
            let detail = first_diag_message(&summary.diagnostics).unwrap_or_else(|| {
                match row.form {
                    "implicit_sole" => format!(
                        "Implicit sole-site authored physical requirement on `{}` ({status}).",
                        port.name
                    ),
                    "whole_forward" => format!(
                        "Authored whole-forward physical requirement from `{}.{}` on `{}` ({status}).",
                        row.origin.instance, row.origin.port, port.name
                    ),
                    _ => format!(
                        "Authored physical requirement `{}` on `{}` ({status}).",
                        row.label, port.name
                    ),
                }
            });
            let source = first_diag_source(&summary.diagnostics);
            row.reported(summary, &ctx.owner_label, source, detail)
        })
        .collect()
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

/// What the report's `entries` say of one row of a port of the block's own.
fn summarize_row_entries(
    ctx: &InterfaceContext<'_>,
    entries: &[&InterfaceCheckEntry],
    can_leave_open: bool,
) -> RowSummary {
    let mut summary = RowSummary {
        open_to_parent: !can_leave_open,
        ..RowSummary::default()
    };
    for e in entries {
        summary.add_entry(e, |_| true);
    }

    let open_to_parent = summary.open_to_parent;
    summary.status = if let Some(viol) = entries.iter().find(|e| entry_is_violated(e)) {
        status_name(viol.status.as_known())
    } else if let Some(first) = entries.first() {
        match first.status.as_known() {
            Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_PASSED) if open_to_parent => {
                "open_obligation".to_owned()
            }
            other => status_name(other),
        }
    } else if ctx.unchecked || !ctx.checked {
        "unchecked".to_owned()
    } else if open_to_parent {
        "open_obligation".to_owned()
    } else {
        "passed".to_owned()
    };
    summary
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
