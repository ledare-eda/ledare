// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Post-lowering assembly, verification, and emission of authored physical
//! interfaces (`Expanded.authored_interface`).
//!
//! Both Stick diagrams and procedural layout scripts populate the same
//! `AuthoredInterface` message in `Expanded`. After routing lowering and
//! finishing checks succeed, this module:
//! 1. Evaluates every local landmark and `line_at` constraint (both local and
//!    guaranteed) against finalized cell geometry in exact signed quarter-nm
//!    arithmetic (zero rounding).
//! 2. Assembles each authored port site's exact `CanonicalRegion` from
//!    finished cell-0 metal (routed segments/runs, rails + continuations,
//!    copied child sites, pin nodes, and flattened unions), enforcing single
//!    layer, declared net, non-empty geometry, edge-connected single component,
//!    and same-layer interior disjointness across sites of a port.
//! 3. Preserves straight-conductor orientation (`Axis`) for directed straight
//!    conductors (including square proportions and placement transforms).
//! 4. Emits a deterministic `PhysicalInterface` protobuf message ready for
//!    `physical_interface_tool emit` + `validate`.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::Rect as ProtoRect;
use circuit_rust_proto::ledare::{Module, port};
use draw_inputs::Inputs;
use draw_rows::Drawing;
use expansion_rust_proto::ledare::stick::{
    AuthoredInterface, AuthoredLine, Expanded, authored_connect,
};
use geometry::Rect;
use graph_rust_proto::ledare::routing::{Graph, Segment, segment::Direction};
use lowering_rust_proto::ledare::lowering::Drawn;
use part_rust_proto::ledare::stick::Part;
use physical_interface::{
    FORMAT_VERSION, Region, SEMANTICS_VERSION, format_quarter_nm, proto_rect,
};
use physical_interface_rust_proto::ledare::{
    AbutmentGuarantee, Axis, ChildRequirementOrigin, ConnectForm, ConnectRequirement,
    DesignatedConductor, Guarantee, InterfacePort, Landmark, MatingEnd, MatingOfferGuarantee,
    PhysicalInterface, PortGroup, PublishedPositionGuarantee, Requirement, RequirementOrigin, Site,
    WholeForwardRequirement, guarantee, requirement, requirement_origin,
};
use placed_rust_proto::ledare::rows::Rows;

#[path = "authored_interface/abutment.rs"]
mod abutment;
#[path = "authored_interface/context.rs"]
mod context;
#[path = "authored_interface/continuations.rs"]
mod continuations;
#[path = "authored_interface/lines.rs"]
mod lines;
#[path = "authored_interface/offers.rs"]
mod offers;
#[path = "authored_interface/sites.rs"]
mod sites;

pub use abutment::{checked_abutment_policy, checked_abutment_policy_inner};
use context::EvalContext;
pub use continuations::{verify_drawn_continuations, verify_drawn_continuations_inner};
use lines::{LineEvalError, format_eighth_nm};
use sites::SiteAssembly;

/// PDK grid and minimum-width rules required to validate `continuable` offers
/// against router support limits at the child's boundary.
#[derive(Clone, Debug, Default)]
pub struct OfferRules {
    pub grid_nm: i64,
    pub min_widths: BTreeMap<String, i64>,
}

impl OfferRules {
    /// Extracts manufacturing grid and metal minimum widths from `tech`.
    pub fn from_tech(tech: &tech::Tech) -> Self {
        let mut min_widths = BTreeMap::new();
        for metal in &tech.pdk().layout.metals {
            if let Ok(width) = tech.width(metal) {
                min_widths.insert(metal.clone(), width);
            }
        }
        Self {
            grid_nm: tech.grid(),
            min_widths,
        }
    }
}

fn is_horizontal(seg: &Segment) -> bool {
    matches!(
        seg.direction.as_known(),
        Some(Direction::LEFT | Direction::RIGHT)
    )
}

fn rect_of(r: Option<&ProtoRect>) -> Option<Rect> {
    let r = r?;
    Rect::checked(r.x0, r.y0, r.x1, r.y1).ok()
}

fn parse_edge(word: &str) -> Result<port::Edge, String> {
    match word {
        "top" => Ok(port::Edge::TOP),
        "bottom" => Ok(port::Edge::BOTTOM),
        "left" => Ok(port::Edge::LEFT),
        "right" => Ok(port::Edge::RIGHT),
        other => Err(format!("unknown edge {other:?}")),
    }
}

fn edge_word(edge: port::Edge) -> &'static str {
    match edge {
        port::Edge::LEFT => "left",
        port::Edge::RIGHT => "right",
        port::Edge::TOP => "top",
        port::Edge::BOTTOM => "bottom",
        port::Edge::EDGE_UNSPECIFIED => "unspecified",
    }
}

fn edge_axis(edge: port::Edge) -> Axis {
    match edge {
        port::Edge::LEFT | port::Edge::RIGHT => Axis::AXIS_HORIZONTAL,
        port::Edge::TOP | port::Edge::BOTTOM => Axis::AXIS_VERTICAL,
        port::Edge::EDGE_UNSPECIFIED => Axis::AXIS_UNSPECIFIED,
    }
}

fn build_port_groups(top_module: &Module) -> Vec<PortGroup> {
    let mut groups: Vec<PortGroup> = Vec::new();
    let mut active: Option<&str> = None;
    for p in &top_module.ports {
        if p.group.is_empty() {
            active = None;
        } else if active != Some(p.group.as_str()) {
            active = Some(p.group.as_str());
            groups.push(PortGroup {
                name: p.group.clone(),
                ports: vec![p.name.clone()],
                ..Default::default()
            });
        } else if let Some(last) = groups.last_mut() {
            last.ports.push(p.name.clone());
        }
    }
    groups
}

/// Verifies all authored landmarks, `line_at` constraints, and site regions
/// against the finished drawing, returning `Ok(Some(PhysicalInterface))` when
/// an explicit `interface(...)` was authored, `Ok(None)` when no explicit
/// interface was authored (e.g. legacy layout or standalone local `line_at`
/// checks only), or `Err(message)` on any violation.
pub fn check_and_emit(
    drawing: &Drawing,
    inputs: &Inputs,
    expanded: &Expanded,
    lowered_drawn: &Drawn,
    outline: Rect,
) -> Result<Option<PhysicalInterface>, String> {
    let Some(authored) = expanded.authored_interface.as_option() else {
        return Ok(None);
    };
    let top_module = inputs
        .package
        .modules
        .iter()
        .find(|m| m.name == inputs.package.top)
        .ok_or_else(|| format!("circuit package has no top module {:?}", inputs.package.top))?;
    let empty_graph = Graph::default();
    let graph = expanded.graph.as_option().unwrap_or(&empty_graph);
    let placed_res = drawing
        .rows
        .native
        .as_ref()
        .and_then(|native| native.placed())
        .transpose()
        .map_err(|e| format!("failed to decode finalized placed rows: {e}"))?
        .unwrap_or_default();
    let empty_rows = Rows::default();
    let rows = placed_res.rows.as_option().unwrap_or(&empty_rows);

    let rules = OfferRules::from_tech(&inputs.tech);
    check_and_emit_with_rules(
        authored,
        top_module,
        inputs.part.as_ref(),
        graph,
        lowered_drawn,
        rows,
        outline,
        Some(&rules),
    )
}

/// Pure core of [`check_and_emit`] taking decoded protos directly for a block
/// boundary (also used by unit tests).
pub fn check_and_emit_inner(
    authored: &AuthoredInterface,
    top_module: &Module,
    graph: &Graph,
    lowered_drawn: &Drawn,
    rows: &Rows,
    outline: Rect,
) -> Result<Option<PhysicalInterface>, String> {
    check_and_emit_with_rules(
        authored,
        top_module,
        None,
        graph,
        lowered_drawn,
        rows,
        outline,
        None,
    )
}

/// Pure core of [`check_and_emit`] supporting both block (`part == None`) and
/// private subcell (`part == Some(part)`) boundaries.
pub fn check_and_emit_with_part(
    authored: &AuthoredInterface,
    top_module: &Module,
    part: Option<&Part>,
    graph: &Graph,
    lowered_drawn: &Drawn,
    rows: &Rows,
    outline: Rect,
) -> Result<Option<PhysicalInterface>, String> {
    check_and_emit_with_rules(
        authored,
        top_module,
        part,
        graph,
        lowered_drawn,
        rows,
        outline,
        None,
    )
}

/// Pure core of [`check_and_emit`] supporting explicit PDK `OfferRules` for
/// validating `continuable` offers (grid parity, legal width, and depth).
#[allow(clippy::too_many_arguments)]
pub fn check_and_emit_with_rules(
    authored: &AuthoredInterface,
    top_module: &Module,
    part: Option<&Part>,
    graph: &Graph,
    lowered_drawn: &Drawn,
    rows: &Rows,
    outline: Rect,
    rules: Option<&OfferRules>,
) -> Result<Option<PhysicalInterface>, String> {
    let ctx = EvalContext::new(graph, lowered_drawn, rows);

    // 1. Evaluate all local landmarks in exact signed quarter-nm.
    let mut landmark_defs: HashMap<&str, &AuthoredLine> = HashMap::new();
    for lm in &authored.landmarks {
        if let Some(line) = lm.line.as_option() {
            landmark_defs.insert(lm.name.as_str(), line);
        }
    }
    let mut resolved_landmarks: HashMap<String, (Axis, i128)> = HashMap::new();
    let mut visiting: BTreeSet<String> = BTreeSet::new();
    let mut emitted_landmarks: Vec<Landmark> = Vec::with_capacity(authored.landmarks.len());
    for lm in &authored.landmarks {
        let line = lm
            .line
            .as_option()
            .ok_or_else(|| format!("landmark {:?} has no line definition", lm.name))?;
        let (axis, q) =
            ctx.eval_line(line, &landmark_defs, &mut resolved_landmarks, &mut visiting)?;
        let q_i64 = i64::try_from(q).map_err(|_| {
            format!(
                "landmark {:?} quarter-nm coordinate {q} exceeds 64-bit range",
                lm.name
            )
        })?;
        resolved_landmarks.insert(lm.name.clone(), (axis, q));
        emitted_landmarks.push(Landmark {
            name: lm.name.clone(),
            axis: EnumValue::from(axis),
            coordinate_quarter_nm: q_i64,
            ..Default::default()
        });
    }

    // 2. Verify every `line_at` (both local and guaranteed) in exact quarter-nm.
    let frame_desc = match part {
        Some(p) => format!("subcell `{}` frame", p.name),
        None => format!("block `{}` frame", top_module.name),
    };
    for la in &authored.line_positions {
        let line = la.line.as_option().ok_or_else(|| {
            format!(
                "`line_at` on {} in {frame_desc} failed (missing support): no line definition",
                la.label
            )
        })?;
        let want_axis = la.axis.as_known().unwrap_or(Axis::AXIS_UNSPECIFIED);
        if let Some(r) = rules
            && r.grid_nm > 0
            && la.at_nm % r.grid_nm != 0
        {
            let coord = if want_axis == Axis::AXIS_VERTICAL {
                "x"
            } else {
                "y"
            };
            return Err(format!(
                "`line_at` on {} in {frame_desc} failed: requested {coord} = {} nm is off the {} \
                 nm manufacturing grid",
                la.label, la.at_nm, r.grid_nm
            ));
        }
        let (actual_axis, actual_q) = match ctx.eval_line_checked(
            line,
            &landmark_defs,
            &mut resolved_landmarks,
            &mut visiting,
        ) {
            Ok(v) => v,
            Err(LineEvalError::MissingSupport(detail)) => {
                return Err(format!(
                    "`line_at` on {} in {frame_desc} failed (missing support): {detail}",
                    la.label
                ));
            }
            Err(LineEvalError::NonQuarterMidpoint {
                axis, eighth_nm, ..
            }) => {
                if want_axis != Axis::AXIS_UNSPECIFIED && axis != want_axis {
                    return Err(format!(
                        "`line_at` on {} in {frame_desc}: orientation mismatch (expected \
                         {want_axis:?}, got {axis:?})",
                        la.label
                    ));
                }
                let coord = if axis == Axis::AXIS_VERTICAL {
                    "x"
                } else {
                    "y"
                };
                return Err(format!(
                    "`line_at` on {} in {frame_desc} failed (wrong coordinate): requested \
                     {coord} = {} nm, measured {coord} = {}",
                    la.label,
                    la.at_nm,
                    format_eighth_nm(eighth_nm)
                ));
            }
        };
        if want_axis != Axis::AXIS_UNSPECIFIED && actual_axis != want_axis {
            return Err(format!(
                "`line_at` on {} in {frame_desc}: orientation mismatch (expected {want_axis:?}, \
                 got {actual_axis:?})",
                la.label
            ));
        }
        let target_q = i128::from(la.at_nm) * 4;
        if actual_q != target_q {
            let coord = if actual_axis == Axis::AXIS_VERTICAL {
                "x"
            } else {
                "y"
            };
            return Err(format!(
                "`line_at` on {} in {frame_desc} failed (wrong coordinate): requested {coord} = \
                 {} nm, measured {coord} = {}",
                la.label,
                la.at_nm,
                format_quarter_nm(actual_q)
            ));
        }
    }

    if !authored.explicit_interface {
        return Ok(None);
    }

    if part.is_some() && !authored.connects.is_empty() {
        return Err(
            "private subcell interface cannot declare `requires_from_parent`: only blocks author \
             parent wiring requirements"
                .to_string(),
        );
    }

    // 3. Assemble every port and verify region invariants + same-layer interior
    //    disjointness across all sites (within one port and across ports).
    let mut assemblies_by_port: BTreeMap<String, (bool, Vec<SiteAssembly>)> = BTreeMap::new();
    let mut whole_forwards_by_port: HashMap<String, (String, String, Vec<String>)> = HashMap::new();
    let mut sites_by_layer: HashMap<String, Vec<(String, String, Region)>> = HashMap::new();
    for ap in &authored.ports {
        let mut assemblies: Vec<SiteAssembly> = Vec::with_capacity(ap.sites.len());
        for asite in &ap.sites {
            let assembly = ctx.assemble_site(&ap.name, asite)?;
            let same_layer = sites_by_layer
                .entry(assembly.site.layer.clone())
                .or_default();
            for (prev_port, prev_key, prev_reg) in same_layer.iter() {
                if prev_reg.overlaps_interior(&assembly.region) {
                    if *prev_port == ap.name {
                        return Err(format!(
                            "port `{}`: sites {:?} and {:?} have intersecting interiors on layer \
                             {:?}",
                            ap.name, prev_key, assembly.site.key, assembly.site.layer
                        ));
                    }
                    return Err(format!(
                        "port `{prev_port}` site {prev_key:?} and port `{}` site {:?} have \
                         intersecting interiors on layer {:?}",
                        ap.name, assembly.site.key, assembly.site.layer
                    ));
                }
            }
            same_layer.push((
                ap.name.clone(),
                assembly.site.key.clone(),
                assembly.region.clone(),
            ));
            assemblies.push(assembly);
        }
        let single_unnamed_site =
            !ap.named_sites && assemblies.len() == 1 && assemblies[0].site.key.is_empty();
        if let Some(wf) = ap.whole_forward.as_option() {
            let all_keys: Vec<String> = assemblies.iter().map(|a| a.site.key.clone()).collect();
            whole_forwards_by_port.insert(
                ap.name.clone(),
                (wf.instance.clone(), wf.child_port.clone(), all_keys),
            );
        }
        assemblies_by_port.insert(ap.name.clone(), (single_unnamed_site, assemblies));
    }

    // 3b. Resolve and reconcile all active `continuable(...)` and `reaches(...)`
    //     offers per `(port, site)`: designate the single straight strip,
    //     compute its maximal continuous full-width interval, verify edge
    //     coverage (and router-support rules for `continuable` only), enforce
    //     single-designation agreement across declarations on the same site,
    //     reject duplicate explicit `reaches` offers on the same `(port, site,
    //     side)`, and populate `Site.designated` + `MatingOfferGuarantee`.
    struct SiteOfferState {
        strip: (Axis, Rect),
        first_label: String,
        merged_ends: BTreeMap<i32, (port::Edge, bool)>,
        explicit_reaches: BTreeMap<i32, String>,
    }
    let mut offer_states: BTreeMap<(String, String), SiteOfferState> = BTreeMap::new();
    let mut seen_continuables: BTreeSet<(String, String)> = BTreeSet::new();

    let format_axis = |axis: Axis| match axis {
        Axis::AXIS_HORIZONTAL => "horizontal",
        Axis::AXIS_VERTICAL => "vertical",
        Axis::AXIS_UNSPECIFIED => "unspecified",
    };

    for ac in &authored.continuables {
        let site_desc = if ac.site_key.is_empty() {
            format!("port {:?}", ac.port)
        } else {
            format!("port {:?} site {:?}", ac.port, ac.site_key)
        };
        let decl_label = if ac.label.is_empty() {
            format!("`continuable` on {site_desc}")
        } else {
            format!("`{}`", ac.label)
        };
        if !seen_continuables.insert((ac.port.clone(), ac.site_key.clone())) {
            return Err(format!(
                "duplicate active `continuable` guarantee on {site_desc}: one site offers at most \
                 one continuable conductor"
            ));
        }
        let Some((_, port_assemblies)) = assemblies_by_port.get(&ac.port) else {
            return Err(format!(
                "`continuable` references unknown port {:?}",
                ac.port
            ));
        };
        let Some(assembly) = port_assemblies.iter().find(|a| a.site.key == ac.site_key) else {
            return Err(format!(
                "`continuable` on port {:?} references unknown site {:?}",
                ac.port, ac.site_key
            ));
        };
        let to_edges: Vec<port::Edge> = if ac.to_edge.is_empty() {
            Vec::new()
        } else {
            vec![parse_edge(&ac.to_edge)?]
        };
        let (axis, seed_rect) = ctx.resolve_offer_seed(
            "`continuable`",
            &ac.port,
            &ac.site_key,
            ac.along.as_option(),
            assembly,
            &to_edges,
            outline,
        )?;
        let strip = assembly
            .region
            .maximal_strip(axis, &seed_rect)
            .ok_or_else(|| {
                format!(
                    "`continuable` on {site_desc} (layer {:?}): selected strip ({}, {})-({}, {}) \
                     nm is not contained in the site's metal region",
                    assembly.site.layer, seed_rect.x0, seed_rect.y0, seed_rect.x1, seed_rect.y1
                )
            })?;
        if strip.x0 >= strip.x1 || strip.y0 >= strip.y1 {
            return Err(format!(
                "`continuable` on {site_desc} (layer {:?}): designated strip has zero area",
                assembly.site.layer
            ));
        }
        let (across, depth, promised_edges) = match axis {
            Axis::AXIS_HORIZONTAL => (
                strip.y1 - strip.y0,
                strip.x1 - strip.x0,
                if to_edges.is_empty() {
                    vec![port::Edge::LEFT, port::Edge::RIGHT]
                } else {
                    to_edges.clone()
                },
            ),
            Axis::AXIS_VERTICAL => (
                strip.x1 - strip.x0,
                strip.y1 - strip.y0,
                if to_edges.is_empty() {
                    vec![port::Edge::BOTTOM, port::Edge::TOP]
                } else {
                    to_edges.clone()
                },
            ),
            Axis::AXIS_UNSPECIFIED => {
                return Err(format!(
                    "`continuable` on {site_desc}: designated strip has unspecified orientation"
                ));
            }
        };
        for &edge in &promised_edges {
            let (actual, expected) = match edge {
                port::Edge::LEFT => (strip.x0, outline.x0),
                port::Edge::RIGHT => (strip.x1, outline.x1),
                port::Edge::BOTTOM => (strip.y0, outline.y0),
                port::Edge::TOP => (strip.y1, outline.y1),
                port::Edge::EDGE_UNSPECIFIED => continue,
            };
            if actual != expected {
                return Err(format!(
                    "`continuable` on {site_desc} (layer {:?}): strip ({}, {})-({}, {}) nm does \
                     not reach promised {:?} outline edge (strip ends at {actual} nm, outline \
                     edge is {expected} nm)",
                    assembly.site.layer,
                    strip.x0,
                    strip.y0,
                    strip.x1,
                    strip.y1,
                    edge_word(edge)
                ));
            }
        }
        // Router-support checks apply only to `continuable`: legal grid, legal
        // width, even grid steps across the strip (centre on grid), and
        // half-width depth (d >= w/2).
        if let Some(offer_rules) = rules {
            let g = offer_rules.grid_nm;
            if g > 0 {
                for (coord_name, val) in [
                    ("x0", strip.x0),
                    ("y0", strip.y0),
                    ("x1", strip.x1),
                    ("y1", strip.y1),
                ] {
                    if val % g != 0 {
                        return Err(format!(
                            "`continuable` on {site_desc} (layer {:?}): strip {coord_name} = \
                             {val} nm is not on the {g} nm manufacturing grid (strip ({}, {})-\
                             ({}, {}) nm)",
                            assembly.site.layer, strip.x0, strip.y0, strip.x1, strip.y1
                        ));
                    }
                }
                if let Some(&min_w) = offer_rules.min_widths.get(&assembly.site.layer)
                    && across < min_w
                {
                    return Err(format!(
                        "`continuable` on {site_desc} (layer {:?}): strip width {across} nm is \
                         narrower than minimum width {min_w} nm (strip ({}, {})-({}, {}) nm)",
                        assembly.site.layer, strip.x0, strip.y0, strip.x1, strip.y1
                    ));
                }
                if across % (2 * g) != 0 {
                    return Err(format!(
                        "`continuable` on {site_desc} (layer {:?}): strip width {across} nm is \
                         not an even multiple of the {g} nm manufacturing grid (strip ({}, {})-\
                         ({}, {}) nm); continuation routing requires the strip centreline to lie \
                         on a grid point",
                        assembly.site.layer, strip.x0, strip.y0, strip.x1, strip.y1
                    ));
                }
            }
        }
        if 2 * i128::from(depth) < i128::from(across) {
            return Err(format!(
                "`continuable` on {site_desc} (layer {:?}): strip depth {depth} nm is less than \
                 half its width {across} nm (needs at least {} nm; strip ({}, {})-({}, {}) nm); \
                 continuation anchoring requires depth >= width / 2",
                assembly.site.layer,
                (across + 1) / 2,
                strip.x0,
                strip.y0,
                strip.x1,
                strip.y1
            ));
        }

        let key = (ac.port.clone(), ac.site_key.clone());
        let state = offer_states.entry(key).or_insert_with(|| SiteOfferState {
            strip: (axis, strip),
            first_label: decl_label.clone(),
            merged_ends: BTreeMap::new(),
            explicit_reaches: BTreeMap::new(),
        });
        for &side in &promised_edges {
            state
                .merged_ends
                .insert(EnumValue::from(side).to_i32(), (side, true));
        }
    }

    for ar in &authored.reaches {
        let site_desc = if ar.site_key.is_empty() {
            format!("port {:?}", ar.port)
        } else {
            format!("port {:?} site {:?}", ar.port, ar.site_key)
        };
        let decl_label = if !ar.label.is_empty() {
            format!("`{}`", ar.label)
        } else if !ar.from_group.is_empty() {
            format!(
                "`reaches_group({:?})` (member {:?})",
                ar.from_group, ar.port
            )
        } else {
            format!("`reaches` on {site_desc}")
        };
        let Some((_, port_assemblies)) = assemblies_by_port.get(&ar.port) else {
            return Err(format!(
                "{decl_label} references unknown port {:?}",
                ar.port
            ));
        };
        let Some(assembly) = port_assemblies.iter().find(|a| a.site.key == ar.site_key) else {
            return Err(format!(
                "{decl_label} references unknown site {:?}",
                ar.site_key
            ));
        };
        if ar.to_edges.is_empty() {
            return Err(format!(
                "{decl_label} on {site_desc}: `to` must name at least one outline edge"
            ));
        }
        let mut to_edges = Vec::with_capacity(ar.to_edges.len());
        for word in &ar.to_edges {
            let e = parse_edge(word)?;
            if to_edges.contains(&e) {
                return Err(format!(
                    "{decl_label} on {site_desc}: `to` names edge {word:?} more than once"
                ));
            }
            to_edges.push(e);
        }
        let (axis, seed_rect) = ctx.resolve_offer_seed(
            &decl_label,
            &ar.port,
            &ar.site_key,
            ar.along.as_option(),
            assembly,
            &to_edges,
            outline,
        )?;
        let strip = assembly
            .region
            .maximal_strip(axis, &seed_rect)
            .ok_or_else(|| {
                format!(
                    "{decl_label} on {site_desc} (layer {:?}): selected strip ({}, {})-({}, {}) \
                     nm is not contained in the site's metal region",
                    assembly.site.layer, seed_rect.x0, seed_rect.y0, seed_rect.x1, seed_rect.y1
                )
            })?;
        if strip.x0 >= strip.x1 || strip.y0 >= strip.y1 {
            return Err(format!(
                "{decl_label} on {site_desc} (layer {:?}): designated strip has zero area",
                assembly.site.layer
            ));
        }
        // Geometric mating check: full-width coverage by the site up to and
        // including every offered local outline edge, with positive depth.
        // Router-support depth/grid checks do NOT apply to plain `reaches`.
        for &edge in &to_edges {
            let (actual, expected) = match edge {
                port::Edge::LEFT => (strip.x0, outline.x0),
                port::Edge::RIGHT => (strip.x1, outline.x1),
                port::Edge::BOTTOM => (strip.y0, outline.y0),
                port::Edge::TOP => (strip.y1, outline.y1),
                port::Edge::EDGE_UNSPECIFIED => continue,
            };
            if actual != expected {
                return Err(format!(
                    "{decl_label} on {site_desc} (layer {:?}): strip ({}, {})-({}, {}) nm does \
                     not reach offered {:?} outline edge (strip ends at {actual} nm, outline edge \
                     is {expected} nm)",
                    assembly.site.layer,
                    strip.x0,
                    strip.y0,
                    strip.x1,
                    strip.y1,
                    edge_word(edge)
                ));
            }
        }

        let key = (ar.port.clone(), ar.site_key.clone());
        match offer_states.get_mut(&key) {
            Some(state) => {
                // Reject duplicate explicit `reaches` offers on the same `(port, site, side)`.
                for &edge in &to_edges {
                    let code = EnumValue::from(edge).to_i32();
                    if let Some(prev_label) = state.explicit_reaches.get(&code) {
                        return Err(format!(
                            "duplicate explicit mating offer on {site_desc} side {:?}: \
                             {decl_label} conflicts with earlier {prev_label}",
                            edge_word(edge)
                        ));
                    }
                }
                // Enforce single straight strip designation per site across all
                // active `continuable` and `reaches` declarations.
                if state.strip != (axis, strip) {
                    let (prev_axis, prev_strip) = state.strip;
                    return Err(format!(
                        "conflicting strip designations on {site_desc} (layer {:?}): {} \
                         designates {} strip ({}, {})-({}, {}) nm, whereas {decl_label} \
                         designates {} strip ({}, {})-({}, {}) nm: one site can designate at most \
                         one straight strip",
                        assembly.site.layer,
                        state.first_label,
                        format_axis(prev_axis),
                        prev_strip.x0,
                        prev_strip.y0,
                        prev_strip.x1,
                        prev_strip.y1,
                        format_axis(axis),
                        strip.x0,
                        strip.y0,
                        strip.x1,
                        strip.y1
                    ));
                }
                for &edge in &to_edges {
                    let code = EnumValue::from(edge).to_i32();
                    state.explicit_reaches.insert(code, decl_label.clone());
                    state.merged_ends.entry(code).or_insert((edge, false));
                }
            }
            None => {
                let mut merged_ends = BTreeMap::new();
                let mut explicit_reaches = BTreeMap::new();
                for &edge in &to_edges {
                    let code = EnumValue::from(edge).to_i32();
                    merged_ends.insert(code, (edge, false));
                    explicit_reaches.insert(code, decl_label.clone());
                }
                offer_states.insert(
                    key,
                    SiteOfferState {
                        strip: (axis, strip),
                        first_label: decl_label,
                        merged_ends,
                        explicit_reaches,
                    },
                );
            }
        }
    }

    let mut mating_guarantees: Vec<Guarantee> = Vec::new();
    for ((port_name, site_key), state) in offer_states {
        let Some((_, port_assemblies)) = assemblies_by_port.get_mut(&port_name) else {
            continue;
        };
        let Some(assembly) = port_assemblies.iter_mut().find(|a| a.site.key == site_key) else {
            continue;
        };
        let (axis, strip) = state.strip;
        let mating_ends: Vec<MatingEnd> = state
            .merged_ends
            .values()
            .map(|&(side, continuable)| MatingEnd {
                side: EnumValue::from(side),
                continuable,
                ..Default::default()
            })
            .collect();
        assembly.site.designated = MessageField::some(DesignatedConductor {
            x0: strip.x0,
            y0: strip.y0,
            x1: strip.x1,
            y1: strip.y1,
            orientation: EnumValue::from(axis),
            mating_ends,
            ..Default::default()
        });
        for &(side, continuable) in state.merged_ends.values() {
            mating_guarantees.push(Guarantee {
                kind: Some(guarantee::Kind::MatingOffer(Box::new(
                    MatingOfferGuarantee {
                        port: port_name.clone(),
                        site_key: site_key.clone(),
                        side: EnumValue::from(side),
                        continuable,
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            });
        }
    }

    let mut assembled_by_port: BTreeMap<String, (bool, Vec<Site>)> = assemblies_by_port
        .into_iter()
        .map(|(k, (single, list))| (k, (single, list.into_iter().map(|a| a.site).collect())))
        .collect();

    // Emit ports in exact cut order (`part.ports` for private subcells,
    // `top_module.ports` for blocks).
    let mut emitted_ports: Vec<InterfacePort> = Vec::new();
    let mut active_site_keys_by_port: HashMap<String, Vec<String>> = HashMap::new();
    if let Some(sub_part) = part {
        emitted_ports.reserve(sub_part.ports.len());
        for cut_port in &sub_part.ports {
            let Some((single_unnamed_site, sites)) = assembled_by_port.remove(cut_port) else {
                return Err(format!(
                    "authored interface is missing crossing net {cut_port:?} of private subcell \
                     {:?}",
                    sub_part.name
                ));
            };
            let active_keys: Vec<String> = sites
                .iter()
                .filter(|s| !s.optional_site)
                .map(|s| s.key.clone())
                .collect();
            active_site_keys_by_port.insert(cut_port.clone(), active_keys);
            emitted_ports.push(InterfacePort {
                name: cut_port.clone(),
                group: String::new(),
                can_leave_open: false,
                single_unnamed_site,
                sites,
                ..Default::default()
            });
        }
        if let Some((extra, _)) = assembled_by_port.into_iter().next() {
            return Err(format!(
                "authored interface declares net {extra:?} that does not cross private subcell \
                 {:?}",
                sub_part.name
            ));
        }
    } else {
        emitted_ports.reserve(top_module.ports.len());
        for mod_port in &top_module.ports {
            let Some((single_unnamed_site, sites)) = assembled_by_port.remove(&mod_port.name)
            else {
                return Err(format!(
                    "authored interface is missing port {:?} declared by module {:?}",
                    mod_port.name, top_module.name
                ));
            };
            let active_keys: Vec<String> = sites
                .iter()
                .filter(|s| !s.optional_site)
                .map(|s| s.key.clone())
                .collect();
            active_site_keys_by_port.insert(mod_port.name.clone(), active_keys);
            emitted_ports.push(InterfacePort {
                name: mod_port.name.clone(),
                group: mod_port.group.clone(),
                can_leave_open: false,
                single_unnamed_site,
                sites,
                ..Default::default()
            });
        }
        if let Some((extra, _)) = assembled_by_port.into_iter().next() {
            return Err(format!(
                "authored interface declares unknown port {extra:?} not present on module {:?}",
                top_module.name
            ));
        }
    }

    // 4. Emit guarantees (`Abutment` + `PublishedPosition` + `MatingOffer`).
    let mut guarantees: Vec<Guarantee> = Vec::new();
    if !authored.abut_edges.is_empty() {
        let mut edges = Vec::with_capacity(authored.abut_edges.len());
        for word in &authored.abut_edges {
            edges.push(EnumValue::from(parse_edge(word)?));
        }
        guarantees.push(Guarantee {
            kind: Some(guarantee::Kind::Abutment(Box::new(AbutmentGuarantee {
                edges,
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    for la in &authored.line_positions {
        if !la.guaranteed {
            continue;
        }
        let axis = resolved_landmarks
            .get(&la.guaranteed_landmark)
            .map(|(a, _)| *a)
            .unwrap_or_else(|| la.axis.as_known().unwrap_or(Axis::AXIS_UNSPECIFIED));
        guarantees.push(Guarantee {
            kind: Some(guarantee::Kind::PublishedPosition(Box::new(
                PublishedPositionGuarantee {
                    landmark: la.guaranteed_landmark.clone(),
                    axis: EnumValue::from(axis),
                    coordinate_nm: la.at_nm,
                    ..Default::default()
                },
            ))),
            ..Default::default()
        });
    }
    guarantees.extend(mating_guarantees);

    // 5. Emit `ConnectRequirement`s and `WholeForwardRequirement`s.
    let mut requirements: Vec<Requirement> =
        Vec::with_capacity(authored.connects.len() + whole_forwards_by_port.len());
    for ac in &authored.connects {
        if let Some((inst, child_port, _)) = whole_forwards_by_port.get(&ac.port) {
            return Err(format!(
                "cannot attach local `connect(...)` requirement to whole-forwarded port {:?} \
                 (forwarded from `{inst}.{child_port}`): whole-forwarded ports inherit child \
                 requirements unchanged",
                ac.port
            ));
        }
        let (form, site_keys) = match &ac.kind {
            Some(authored_connect::Kind::AllOf(keys)) => {
                (ConnectForm::CONNECT_FORM_ALL_OF, keys.keys.clone())
            }
            Some(authored_connect::Kind::AnyOf(keys)) => {
                (ConnectForm::CONNECT_FORM_ANY_OF, keys.keys.clone())
            }
            Some(authored_connect::Kind::AllSites(true)) => {
                let keys = active_site_keys_by_port
                    .get(&ac.port)
                    .cloned()
                    .unwrap_or_default();
                (ConnectForm::CONNECT_FORM_ALL_OF, keys)
            }
            _ => continue,
        };
        requirements.push(Requirement {
            port: ac.port.clone(),
            origin: MessageField::some(RequirementOrigin {
                source: Some(requirement_origin::Source::Own(Box::default())),
                ..Default::default()
            }),
            kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
                form: EnumValue::from(form),
                site_keys,
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    for ep in &emitted_ports {
        if let Some((instance, child_port, site_keys)) = whole_forwards_by_port.get(&ep.name) {
            requirements.push(Requirement {
                port: ep.name.clone(),
                origin: MessageField::some(RequirementOrigin {
                    source: Some(requirement_origin::Source::Child(Box::new(
                        ChildRequirementOrigin {
                            instance: instance.clone(),
                            child_port: child_port.clone(),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                }),
                kind: Some(requirement::Kind::WholeForward(Box::new(
                    WholeForwardRequirement {
                        instance: instance.clone(),
                        child_port: child_port.clone(),
                        site_keys: site_keys.clone(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            });
        }
    }

    Ok(Some(PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        identity: MessageField::none(),
        outline: MessageField::some(proto_rect(outline)),
        port_groups: if part.is_some() {
            Vec::new()
        } else {
            build_port_groups(top_module)
        },
        landmarks: emitted_landmarks,
        ports: emitted_ports,
        guarantees,
        requirements,
        ..Default::default()
    }))
}
