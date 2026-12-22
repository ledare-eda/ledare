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

use std::collections::{BTreeMap, HashMap};

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::Rect as ProtoRect;
use circuit_rust_proto::ledare::{Module, port};
use draw_inputs::Inputs;
use draw_rows::Drawing;
use expansion_rust_proto::ledare::stick::{AuthoredInterface, Expanded, authored_connect};
use geometry::Rect;
use graph_rust_proto::ledare::routing::{Graph, Segment, segment::Direction};
use lowering_rust_proto::ledare::lowering::Drawn;
use part_rust_proto::ledare::stick::Part;
use physical_interface::{FORMAT_VERSION, SEMANTICS_VERSION, proto_rect};
use physical_interface_rust_proto::ledare::{
    AbutmentGuarantee, Axis, ChildRequirementOrigin, ConnectForm, ConnectRequirement, Guarantee,
    InterfacePort, PhysicalInterface, PortGroup, PublishedPositionGuarantee, Requirement,
    RequirementOrigin, WholeForwardRequirement, guarantee, requirement, requirement_origin,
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
use lines::{Landmarks, verify_line_positions};
use offers::{designate, read_offers};
use sites::{PortSites, Ports, WholeForward, assemble_ports};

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
    let (mut landmarks, emitted_landmarks) = Landmarks::evaluated(&ctx, authored)?;
    let frame_desc = match part {
        Some(p) => format!("subcell `{}` frame", p.name),
        None => format!("block `{}` frame", top_module.name),
    };
    verify_line_positions(&ctx, authored, &mut landmarks, rules, &frame_desc)?;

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

    let Ports {
        mut sites,
        forwards,
    } = assemble_ports(&ctx, authored)?;
    let offers = read_offers(&ctx, authored, &sites, outline, rules)?;
    let mating_guarantees = designate(offers, &mut sites);
    let ports = emit_ports(top_module, part, sites)?;
    let guarantees = emit_guarantees(authored, &landmarks, mating_guarantees)?;
    let requirements = emit_requirements(authored, &forwards, &ports)?;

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
        ports,
        guarantees,
        requirements,
        ..Default::default()
    }))
}

/// The ports in exact cut order (`part.ports` for private subcells,
/// `top_module.ports` for blocks), each of which must be assembled, and no
/// other.
fn emit_ports(
    top_module: &Module,
    part: Option<&Part>,
    mut assembled: BTreeMap<String, PortSites>,
) -> Result<Vec<InterfacePort>, String> {
    let declared: Vec<(&str, &str)> = match part {
        Some(part) => part.ports.iter().map(|p| (p.as_str(), "")).collect(),
        None => top_module
            .ports
            .iter()
            .map(|p| (p.name.as_str(), p.group.as_str()))
            .collect(),
    };
    let mut emitted: Vec<InterfacePort> = Vec::with_capacity(declared.len());
    for (name, group) in declared {
        let Some(port) = assembled.remove(name) else {
            return Err(match part {
                Some(part) => format!(
                    "authored interface is missing crossing net {name:?} of private subcell {:?}",
                    part.name
                ),
                None => format!(
                    "authored interface is missing port {name:?} declared by module {:?}",
                    top_module.name
                ),
            });
        };
        emitted.push(InterfacePort {
            name: name.to_string(),
            group: group.to_string(),
            can_leave_open: false,
            single_unnamed_site: port.single_unnamed_site,
            sites: port.sites.into_iter().map(|a| a.site).collect(),
            ..Default::default()
        });
    }
    if let Some((extra, _)) = assembled.into_iter().next() {
        return Err(match part {
            Some(part) => format!(
                "authored interface declares net {extra:?} that does not cross private subcell \
                 {:?}",
                part.name
            ),
            None => format!(
                "authored interface declares unknown port {extra:?} not present on module {:?}",
                top_module.name
            ),
        });
    }
    Ok(emitted)
}

/// The guarantees: the edges that abut (`Abutment`), the guaranteed
/// `line_at`s (`PublishedPosition`), then the offers' (`MatingOffer`).
fn emit_guarantees(
    authored: &AuthoredInterface,
    landmarks: &Landmarks<'_>,
    mating_guarantees: Vec<Guarantee>,
) -> Result<Vec<Guarantee>, String> {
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
        let axis = landmarks
            .axis_of(&la.guaranteed_landmark)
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
    Ok(guarantees)
}

/// The requirements of a parent: the authored `ConnectRequirement`s, each of
/// a port that isn't whole-forwarded, then the `WholeForwardRequirement`s in
/// the ports' order.
fn emit_requirements(
    authored: &AuthoredInterface,
    forwards: &HashMap<String, WholeForward>,
    ports: &[InterfacePort],
) -> Result<Vec<Requirement>, String> {
    let mut requirements: Vec<Requirement> =
        Vec::with_capacity(authored.connects.len() + forwards.len());
    for ac in &authored.connects {
        if let Some(forward) = forwards.get(&ac.port) {
            return Err(format!(
                "cannot attach local `connect(...)` requirement to whole-forwarded port {:?} \
                 (forwarded from `{}.{}`): whole-forwarded ports inherit child requirements \
                 unchanged",
                ac.port, forward.instance, forward.child_port
            ));
        }
        let (form, site_keys) = match &ac.kind {
            Some(authored_connect::Kind::AllOf(keys)) => {
                (ConnectForm::CONNECT_FORM_ALL_OF, keys.keys.clone())
            }
            Some(authored_connect::Kind::AnyOf(keys)) => {
                (ConnectForm::CONNECT_FORM_ANY_OF, keys.keys.clone())
            }
            Some(authored_connect::Kind::AllSites(true)) => (
                ConnectForm::CONNECT_FORM_ALL_OF,
                ports
                    .iter()
                    .filter(|p| p.name == ac.port)
                    .flat_map(|p| &p.sites)
                    .filter(|s| !s.optional_site)
                    .map(|s| s.key.clone())
                    .collect(),
            ),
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
    for ep in ports {
        if let Some(forward) = forwards.get(&ep.name) {
            requirements.push(Requirement {
                port: ep.name.clone(),
                origin: MessageField::some(RequirementOrigin {
                    source: Some(requirement_origin::Source::Child(Box::new(
                        ChildRequirementOrigin {
                            instance: forward.instance.clone(),
                            child_port: forward.child_port.clone(),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                }),
                kind: Some(requirement::Kind::WholeForward(Box::new(
                    WholeForwardRequirement {
                        instance: forward.instance.clone(),
                        child_port: forward.child_port.clone(),
                        site_keys: forward.site_keys.clone(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            });
        }
    }
    Ok(requirements)
}
