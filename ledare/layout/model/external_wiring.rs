// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! External wiring component graph, attachment checks, `connect` policy
//! coverage gate, derived `can_leave_open`, and `no_connect()` enforcement for
//! checked physical block interfaces.
//!
//! Ordinary electrical opens and shorts are checked first during drawing on the
//! full finished layout. This module checks compositional distribution across a
//! block's boundary using a separate external wiring graph built once per net:
//!
//! 1. Direct child interiors, forwarded pin copies, and finishing additions
//!    (G13 widening strips, end-pad extensions, and notch fills) are excluded
//!    from supplying attachments or linking components.
//! 2. Each placed checked child `(occurrence, port, site_key)` is a single
//!    graph node preserving continuity across its own exact canonical region,
//!    with no edge added between distinct sites or distinct pins of the same
//!    child merely because the child connects them internally.
//! 3. Attachments occur only through layer-wise parent via landings wholly
//!    enclosed within one site (never retrying a via pad as a same-layer wire),
//!    same-layer parent wires or terminals sharing a continuous cross-section
//!    at least `min_width_nm` long, or direct mating seams between sites of
//!    different instances sharing a continuous cross-section at least
//!    `min_width_nm` long.
//! 4. Every published parent site (including unions of child sites) must be
//!    wholly covered on its declared layer by one external component without
//!    manufacturing a bridge across disconnected child sites or leaving a gap.
//! 5. Internal nets require one common component across all internal choices
//!    plus a second distinct logical endpoint whenever a connected child pin is
//!    present. Exported nets require every internal choice `I` to contain some
//!    published public choice `P` (`P ⊆ I`), constructing a concrete
//!    counterexample hookup on failure.
//! 6. Every published port derives `can_leave_open` from internal endpoints and
//!    internal choices alone (without public choices and without the
//!    distinct-endpoint test), and any parent `no_connect()` targeting a placed
//!    checked child port with `can_leave_open == false` is rejected.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::{Geometry, cell};
use cell_tree::Tree;
use circuit_rust_proto::ledare::{Module, module};
use geometry::Transform;
use pdk_rust_proto::ledare::Pdk;
use physical_interface::resolve_port_connect_requirements;
use physical_interface_rust_proto::ledare::{
    ComponentPath, ConnectRequirement, ContributionKind, Counterexample, DrawingBindings,
    InterfaceCheckEntry, InterfaceCheckEntryKind, InterfaceCheckStatus, InterfaceDiagnostic,
    InterfacePort, LayerOwnership, MeasuredWitness, PhysicalInterface, Requirement, requirement,
};

use crate::choices::{
    InternalChoice, LogicalEndpoint, PublicChoice, reduce_child_port_choices,
    reduce_parent_port_choices,
};
use crate::exported_net::{build_counterexample, derive_can_leave_open};
use crate::graph_builder::build_net_graph;
use crate::internal_net::{select_main_internal_component, witness_paths_for_internal_choice};
use crate::layer_support::ComponentLayerSupport;
use crate::locations::{LocationLookup, opt_loc};
use crate::net_graph::FinishingShapeInfo;
use crate::private_sites::validate_private_site_support;
use crate::public_sites::resolve_public_site_support;
use crate::rules::pi_rect_checked;

#[path = "external_wiring/choices.rs"]
mod choices;
#[path = "external_wiring/exported_net.rs"]
mod exported_net;
#[path = "external_wiring/graph_builder.rs"]
mod graph_builder;
#[path = "external_wiring/internal_net.rs"]
mod internal_net;
#[path = "external_wiring/layer_support.rs"]
mod layer_support;
#[path = "external_wiring/locations.rs"]
mod locations;
#[path = "external_wiring/net_graph.rs"]
mod net_graph;
#[path = "external_wiring/private_sites.rs"]
mod private_sites;
#[path = "external_wiring/public_sites.rs"]
mod public_sites;
#[path = "external_wiring/rules.rs"]
mod rules;
#[cfg(test)]
#[path = "external_wiring/testing.rs"]
mod testing;
#[path = "external_wiring/via_landings.rs"]
mod via_landings;

pub use choices::{
    PublicChoiceIndex, check_exported_policy_choices, common_component, is_public_choice_redundant,
};
pub use net_graph::CompId;
pub use rules::{
    CutSpec, JoinWitness, WiringRules, rect_enclosed_in_region, same_layer_join_witness,
};

/// One placed direct checked child instance supplied to [`check_external_wiring`].
#[derive(Clone, Copy, Debug)]
pub struct PlacedChildInput<'a> {
    pub instance: &'a str,
    pub transform: Transform,
    pub interface: &'a PhysicalInterface,
}

/// Complete inputs for [`check_external_wiring`].
pub struct ExternalWiringInput<'a> {
    pub candidate: &'a PhysicalInterface,
    pub tree: &'a Tree,
    pub pdk: &'a Pdk,
    pub drawing_bindings: &'a DrawingBindings,
    pub top_module: &'a Module,
    /// Explicitly left-open child pins `(instance, child_port)` declared via
    /// schematic `no_connect()`.
    pub open_pins: &'a BTreeSet<(String, String)>,
    /// Placed direct checked child instances with their cell-0 transforms and
    /// validated `PhysicalInterface` contracts.
    pub placed_children: &'a [PlacedChildInput<'a>],
}

/// Output of [`check_external_wiring`]: pass/fail verdict, derived
/// `can_leave_open` per published port, resolved connect choices for any
/// `WholeForward` port requirements, and deterministic inspection entries.
#[derive(Clone, Debug)]
pub struct ExternalWiringResult {
    pub passed: bool,
    pub derived_can_leave_open: BTreeMap<String, bool>,
    pub resolved_whole_forwards: BTreeMap<String, Vec<ConnectRequirement>>,
    pub entries: Vec<InterfaceCheckEntry>,
}

/// Runs the complete external wiring check, policy coverage gate,
/// `can_leave_open` derivation, and `no_connect()` enforcement on a checked
/// physical interface candidate.
pub fn check_external_wiring(input: &ExternalWiringInput<'_>) -> ExternalWiringResult {
    let rules = WiringRules::from_pdk(input.pdk);
    let cell0_geom: Option<&Geometry> = match &input.tree.message(0).body {
        Some(cell::Body::Geometry(g)) => Some(g),
        _ => None,
    };

    // Map `(instance_name, child_port) -> parent_net` from circuit top module.
    let mut inst_connections: HashMap<(&str, &str), &str> = HashMap::new();
    if let Some(module::Body::Netlist(netlist)) = &input.top_module.body {
        for inst in &netlist.instances {
            for conn in &inst.connections {
                inst_connections
                    .insert((inst.name.as_str(), conn.port.as_str()), conn.net.as_str());
            }
        }
    }

    // Index placed checked children by instance name (sorted deterministically).
    let mut children_by_inst: BTreeMap<&str, PlacedChildInput<'_>> = BTreeMap::new();
    for &child in input.placed_children {
        children_by_inst.insert(child.instance, child);
    }

    // Index published parent ports by port name.
    let mut published_ports_by_name: BTreeMap<&str, &InterfacePort> = BTreeMap::new();
    for port in &input.candidate.ports {
        published_ports_by_name.insert(port.name.as_str(), port);
    }

    // Group candidate requirements by parent port.
    let mut parent_reqs_by_port: HashMap<&str, Vec<&Requirement>> = HashMap::new();
    for req in &input.candidate.requirements {
        parent_reqs_by_port
            .entry(req.port.as_str())
            .or_default()
            .push(req);
    }

    // Collect excluded finishing shape indices once across cell 0.
    let mut excluded_finishing_shapes: HashSet<u32> = HashSet::new();
    let mut finishing_by_net: HashMap<&str, Vec<FinishingShapeInfo>> = HashMap::new();
    for fin in &input.drawing_bindings.finishing_provenance {
        excluded_finishing_shapes.insert(fin.shape_index);
        if let Some(r) = pi_rect_checked(fin.rect.as_option()) {
            finishing_by_net
                .entry(fin.net.as_str())
                .or_default()
                .push(FinishingShapeInfo {
                    layer: fin.layer.clone(),
                    rect: r,
                    origin_shape_index: fin.origin_shape_index,
                });
        }
    }
    if let Some(geom) = cell0_geom {
        for (idx, shape) in geom.shapes.iter().enumerate() {
            if shape.relaxed_strip
                && let Ok(u) = u32::try_from(idx)
            {
                excluded_finishing_shapes.insert(u);
            }
        }
    }
    for rc in &input.drawing_bindings.run_contributions {
        if matches!(
            rc.kind.as_known(),
            Some(
                ContributionKind::CONTRIBUTION_RELAXED_STRIP
                    | ContributionKind::CONTRIBUTION_END_PAD
                    | ContributionKind::CONTRIBUTION_NOTCH_FILL
            )
        ) {
            excluded_finishing_shapes.insert(rc.shape_index);
        }
    }

    // Forwarded-copy-only shapes: exclude any shape_index whose ONLY
    // run_contributions are `CONTRIBUTION_FORWARDED_COPY`.
    let mut forwarded_copy_shapes: HashSet<u32> = HashSet::new();
    let mut non_copy_shapes: HashSet<u32> = HashSet::new();
    for rc in &input.drawing_bindings.run_contributions {
        match rc.kind.as_known() {
            Some(ContributionKind::CONTRIBUTION_FORWARDED_COPY) => {
                forwarded_copy_shapes.insert(rc.shape_index);
            }
            Some(
                ContributionKind::CONTRIBUTION_WIRE
                | ContributionKind::CONTRIBUTION_VIA_PAD
                | ContributionKind::CONTRIBUTION_VIA_CUT
                | ContributionKind::CONTRIBUTION_TERMINAL,
            ) => {
                non_copy_shapes.insert(rc.shape_index);
            }
            _ => {}
        }
    }
    let pure_forwarded_copy_shapes: HashSet<u32> = forwarded_copy_shapes
        .difference(&non_copy_shapes)
        .copied()
        .collect();

    // Index `LayerOwnership` by shape_index for via_name/scope resolution.
    let mut ownership_by_shape: HashMap<u32, Vec<&LayerOwnership>> = HashMap::new();
    for lo in &input.drawing_bindings.layer_ownership {
        ownership_by_shape
            .entry(lo.shape_index)
            .or_default()
            .push(lo);
    }

    let locations = LocationLookup::new(input.drawing_bindings);

    let mut entries: Vec<InterfaceCheckEntry> = Vec::new();
    let mut passed = true;

    // 1. Check `no_connect()` enforcement on every explicitly left-open pin of
    //    every placed checked child.
    let mut child_can_leave_open: HashMap<(String, String), bool> = HashMap::new();
    for (&inst_name, child) in &children_by_inst {
        for cport in &child.interface.ports {
            child_can_leave_open.insert(
                (inst_name.to_string(), cport.name.clone()),
                cport.can_leave_open,
            );
            let pin_key = (inst_name.to_string(), cport.name.clone());
            if input.open_pins.contains(&pin_key) {
                if cport.can_leave_open {
                    entries.push(InterfaceCheckEntry {
                        key: format!("external_wiring:open_pin:{inst_name}:{}", cport.name),
                        kind: EnumValue::from(
                            InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE,
                        ),
                        status: EnumValue::from(
                            InterfaceCheckStatus::INTERFACE_CHECK_STATUS_DELIBERATELY_UNUSED,
                        ),
                        occurrence_path: inst_name.to_string(),
                        port: cport.name.clone(),
                        ..Default::default()
                    });
                } else {
                    passed = false;
                    let using_loc = locations
                        .instance_use(inst_name)
                        .or_else(|| locations.interface_loc());
                    let declaring_loc = locations
                        .child_target_decl(inst_name)
                        .or_else(|| locations.interface_loc())
                        .or_else(|| using_loc.clone());
                    entries.push(InterfaceCheckEntry {
                        key: format!("external_wiring:open_pin:{inst_name}:{}", cport.name),
                        kind: EnumValue::from(
                            InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE,
                        ),
                        status: EnumValue::from(
                            InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED,
                        ),
                        occurrence_path: inst_name.to_string(),
                        port: cport.name.clone(),
                        diagnostics: vec![InterfaceDiagnostic {
                            message: format!(
                                "{inst_name}.{} is left open via no_connect(), but its checked \
                                 interface sets can_leave_open=false because its internal branches \
                                 require an external parent connection",
                                cport.name
                            ),
                            rule: "no_connect".to_string(),
                            declaring_location: opt_loc(declaring_loc),
                            using_location: opt_loc(using_loc),
                            ..Default::default()
                        }],
                        ..Default::default()
                    });
                }
            }
        }
    }

    // Collect every net to inspect in deterministic sorted order.
    let mut all_nets: BTreeSet<String> = BTreeSet::new();
    for port in &input.candidate.ports {
        all_nets.insert(port.name.clone());
    }
    for &net in inst_connections.values() {
        if !net.is_empty() {
            all_nets.insert(net.to_string());
        }
    }
    for tp in &input.drawing_bindings.terminal_pieces {
        if !tp.net.is_empty() {
            all_nets.insert(tp.net.clone());
        }
    }
    for rc in &input.drawing_bindings.run_contributions {
        if !rc.net.is_empty() {
            all_nets.insert(rc.net.clone());
        }
    }

    // Group placed child ports by parent net.
    let mut child_pins_by_net: BTreeMap<String, Vec<(&str, &InterfacePort, &PhysicalInterface)>> =
        BTreeMap::new();
    for (&inst_name, child) in &children_by_inst {
        for cport in &child.interface.ports {
            if let Some(&parent_net) = inst_connections.get(&(inst_name, cport.name.as_str()))
                && !parent_net.is_empty()
            {
                child_pins_by_net
                    .entry(parent_net.to_string())
                    .or_default()
                    .push((inst_name, cport, child.interface));
            }
        }
    }

    let mut derived_can_leave_open: BTreeMap<String, bool> = BTreeMap::new();
    let mut resolved_whole_forwards: BTreeMap<String, Vec<ConnectRequirement>> = BTreeMap::new();
    for req in &input.candidate.requirements {
        if let Some(requirement::Kind::WholeForward(fwd)) = &req.kind
            && let Some(child) = children_by_inst.get(fwd.instance.as_str())
            && let Some(cport) = child
                .interface
                .ports
                .iter()
                .find(|p| p.name == fwd.child_port)
        {
            let creqs: Vec<&Requirement> = child
                .interface
                .requirements
                .iter()
                .filter(|r| r.port == cport.name)
                .collect();
            resolved_whole_forwards.insert(
                req.port.clone(),
                resolve_port_connect_requirements(cport, &creqs),
            );
        }
    }

    // 2. Build the external wiring graph ONCE per net and evaluate attachments,
    //    public exports/unions, policy coverage, and derived `can_leave_open`.
    let private_layers: HashSet<&str> = input
        .drawing_bindings
        .private_sites
        .iter()
        .map(|ps| ps.layer.as_str())
        .collect();
    let mut private_support_by_net: BTreeMap<String, BTreeMap<String, ComponentLayerSupport>> =
        BTreeMap::new();

    for net in &all_nets {
        let net_graph = build_net_graph(
            net,
            &rules,
            input.drawing_bindings,
            &excluded_finishing_shapes,
            &pure_forwarded_copy_shapes,
            &ownership_by_shape,
            finishing_by_net
                .get(net.as_str())
                .map(Vec::as_slice)
                .unwrap_or(&[]),
            &children_by_inst,
            &inst_connections,
            &locations,
        );

        if !private_layers.is_empty() {
            let mut per_layer: BTreeMap<String, ComponentLayerSupport> = BTreeMap::new();
            for &layer in &private_layers {
                if let Some(support) = net_graph.private_layer_support(layer) {
                    per_layer.insert(layer.to_string(), support);
                }
            }
            if !per_layer.is_empty() {
                private_support_by_net.insert(net.clone(), per_layer);
            }
        }

        if !net_graph.landing_violations.is_empty() {
            passed = false;
            entries.extend(net_graph.landing_violations.iter().cloned());
        }

        // Gather logical endpoints (before grouping physical pieces by component)
        // and internal choices for this net.
        let mut endpoints: BTreeSet<LogicalEndpoint> = BTreeSet::new();
        let mut internal_choices: Vec<InternalChoice> = Vec::new();
        let mut has_connected_child_pin = false;

        if let Some(child_pins) = child_pins_by_net.get(net.as_str()) {
            for &(inst_name, cport, child_iface) in child_pins {
                if input
                    .open_pins
                    .contains(&(inst_name.to_string(), cport.name.clone()))
                {
                    // Skip feed requirements ONLY for explicitly `no_connect()` pins.
                    continue;
                }
                has_connected_child_pin = true;
                endpoints.insert(LogicalEndpoint::ChildPin {
                    instance: inst_name.to_string(),
                    port: cport.name.clone(),
                });
                let child_reqs: Vec<&Requirement> = child_iface
                    .requirements
                    .iter()
                    .filter(|r| r.port == cport.name)
                    .collect();
                let raw_choices = reduce_child_port_choices(cport, &child_reqs);
                for (keys, decl) in raw_choices {
                    let mut components = BTreeSet::new();
                    let mut members = Vec::new();
                    let single_site_key = if keys.len() == 1 {
                        keys[0].clone()
                    } else {
                        String::new()
                    };
                    for sk in &keys {
                        if let Some(&site_idx) = net_graph.child_site_index.get(&(
                            inst_name.to_string(),
                            cport.name.clone(),
                            sk.clone(),
                        )) {
                            let site_info = &net_graph.placed_sites[site_idx];
                            let nid = site_info.node_id;
                            let cid = net_graph.comp_of[nid];
                            components.insert(cid);
                            members.push((nid, cid, site_info.display_name()));
                        }
                    }
                    internal_choices.push(InternalChoice {
                        components,
                        members,
                        logical_endpoints: vec![LogicalEndpoint::ChildPin {
                            instance: inst_name.to_string(),
                            port: cport.name.clone(),
                        }],
                        declaration: format!("{inst_name}.{} {decl}", cport.name),
                        occurrence_path: inst_name.to_string(),
                        site_key: single_site_key,
                        terminal_owner: String::new(),
                        terminal_owner_is_fallback: false,
                        terminal_scope: String::new(),
                        terminal_devices: Vec::new(),
                    });
                }
            }
        }

        // Add every physical parent `TerminalPiece` on this net as its own
        // singleton choice while keeping logical endpoint identity separate.
        for tp in &input.drawing_bindings.terminal_pieces {
            if tp.net != *net || excluded_finishing_shapes.contains(&tp.shape_index) {
                continue;
            }
            let logical_eps: Vec<String> = if tp.endpoints.is_empty() {
                vec![format!("{}.{}", tp.owner, tp.terminal)]
            } else {
                tp.endpoints.clone()
            };
            for ep in &logical_eps {
                endpoints.insert(LogicalEndpoint::Terminal(ep.clone()));
            }
            let Some(node_id) = net_graph.shape_to_nodes.get(&tp.shape_index).and_then(|v| {
                v.iter()
                    .copied()
                    .find(|&nid| net_graph.comp_of[nid] != usize::MAX)
            }) else {
                continue;
            };
            let comp = net_graph.comp_of[node_id];
            let ep_label = logical_eps.join(",");
            let piece_label = format!("terminal:{ep_label}@{}({})", tp.layer, tp.piece_id);
            let mut components = BTreeSet::new();
            components.insert(comp);
            let mut terminal_devices: Vec<String> = Vec::new();
            for ep in &logical_eps {
                if !ep.starts_with("tap:")
                    && !ep.starts_with("dummy:")
                    && let Some((dev, _)) = ep.split_once('.')
                    && !dev.is_empty()
                    && !terminal_devices.iter().any(|existing| existing == dev)
                {
                    terminal_devices.push(dev.to_string());
                }
            }
            internal_choices.push(InternalChoice {
                components,
                members: vec![(node_id, comp, piece_label)],
                logical_endpoints: logical_eps
                    .iter()
                    .cloned()
                    .map(LogicalEndpoint::Terminal)
                    .collect(),
                declaration: format!("parent terminal `{ep_label}` ({})", tp.piece_id),
                occurrence_path: String::new(),
                site_key: tp.piece_id.clone(),
                terminal_owner: tp.owner.clone(),
                terminal_owner_is_fallback: tp.fallback_owner,
                terminal_scope: tp.scope.clone(),
                terminal_devices,
            });
        }

        if let Some(&pub_port) = published_ports_by_name.get(net.as_str()) {
            // Exported net:
            // (a) Derive `can_leave_open` from internal endpoints & choices alone
            //     (no help from public choices; omits distinct-endpoint test).
            let (can_open, open_reason) =
                derive_can_leave_open(&endpoints, &internal_choices, &child_can_leave_open);
            derived_can_leave_open.insert(pub_port.name.clone(), can_open);
            entries.push(InterfaceCheckEntry {
                key: format!("external_wiring:can_leave_open:{}", pub_port.name),
                kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION),
                status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_PASSED),
                port: pub_port.name.clone(),
                witnesses: vec![MeasuredWitness {
                    label: "can_leave_open".to_string(),
                    unit: "bool".to_string(),
                    actual: i64::from(can_open),
                    requested: 0,
                    detail: open_reason,
                    ..Default::default()
                }],
                ..Default::default()
            });

            // (b) Associate every public site of `pub_port` with one supporting
            //     external component (rejecting unions without a genuine
            //     external join and rejecting gaps on the site's declared layer).
            let mut public_site_support: HashMap<String, (CompId, usize)> = HashMap::new();
            let mut all_public_sites_ok = true;
            for site in &pub_port.sites {
                match resolve_public_site_support(
                    pub_port,
                    site,
                    &net_graph,
                    &input.drawing_bindings.forwarded_copies,
                    &locations,
                ) {
                    Ok((comp, rep_node)) => {
                        public_site_support.insert(site.key.clone(), (comp, rep_node));
                    }
                    Err(violation_entry) => {
                        passed = false;
                        all_public_sites_ok = false;
                        entries.push(*violation_entry);
                    }
                }
            }

            // (c) Reduce published requirements on `pub_port` into public
            //     choices. Invalid exports remain excluded from supplying
            //     valid coverage, while all remaining valid choices still run
            //     coverage and emit their witnesses.
            let pub_reqs = parent_reqs_by_port
                .get(pub_port.name.as_str())
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let raw_public = reduce_parent_port_choices(pub_port, pub_reqs, &children_by_inst);
            let mut public_choices: Vec<PublicChoice> = Vec::with_capacity(raw_public.len());
            for (keys, decl, source_handle) in raw_public {
                let mut components = BTreeSet::new();
                let mut sites = Vec::with_capacity(keys.len());
                let mut all_sites_valid = !keys.is_empty();
                for sk in keys {
                    if let Some(&(comp, rep_node)) = public_site_support.get(&sk) {
                        components.insert(comp);
                        sites.push((sk, Some((comp, rep_node))));
                    } else {
                        all_sites_valid = false;
                        sites.push((sk, None));
                    }
                }
                public_choices.push(PublicChoice {
                    components,
                    sites,
                    all_sites_valid,
                    declaration: decl,
                    source_handle,
                });
            }

            // (d) Policy coverage gate: for every internal choice `I`, require
            //     some valid public choice `P` with `P.components ⊆ I.components`.
            let pub_sets: Vec<BTreeSet<CompId>> = public_choices
                .iter()
                .map(|p| {
                    if p.all_sites_valid {
                        p.components.clone()
                    } else {
                        BTreeSet::new()
                    }
                })
                .collect();
            let index = PublicChoiceIndex::new(pub_sets);

            if internal_choices.is_empty() {
                if all_public_sites_ok {
                    entries.push(InterfaceCheckEntry {
                        key: format!("external_wiring:net:{net}"),
                        kind: EnumValue::from(
                            InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT,
                        ),
                        status: EnumValue::from(
                            InterfaceCheckStatus::INTERFACE_CHECK_STATUS_PASSED,
                        ),
                        port: pub_port.name.clone(),
                        attachment_events: net_graph.attachments.clone(),
                        ..Default::default()
                    });
                }
                continue;
            }

            let mut net_covered = true;
            let mut covering_decls: Vec<String> = Vec::new();
            let mut witness_paths: Vec<ComponentPath> = Vec::new();
            let mut per_choice_entries: Vec<InterfaceCheckEntry> =
                Vec::with_capacity(internal_choices.len());

            for (ic_idx, ic) in internal_choices.iter().enumerate() {
                if let Some(p_idx) = index.find_covering(&ic.components) {
                    let pc = &public_choices[p_idx];
                    if !covering_decls.contains(&pc.declaration) {
                        covering_decls.push(pc.declaration.clone());
                    }
                    // Reconstruct deterministic shortest paths from each
                    // covered public site to a matching internal member in the
                    // same component.
                    let mut choice_paths: Vec<ComponentPath> = Vec::new();
                    for (_, sup) in &pc.sites {
                        if let Some((p_comp, p_node)) = *sup
                            && let Some(&(i_node, _, _)) =
                                ic.members.iter().find(|&&(_, m_comp, _)| m_comp == p_comp)
                            && let Some(path) = net_graph.shortest_path(p_node, i_node)
                        {
                            choice_paths.push(path);
                        }
                    }
                    witness_paths.extend(choice_paths.iter().cloned());
                    per_choice_entries.push(InterfaceCheckEntry {
                        key: format!("external_wiring:coverage:{net}:{ic_idx}"),
                        kind: EnumValue::from(
                            InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT,
                        ),
                        status: EnumValue::from(
                            InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT,
                        ),
                        occurrence_path: ic.occurrence_path.clone(),
                        port: pub_port.name.clone(),
                        site_key: ic.site_key.clone(),
                        attachment_events: net_graph.attachments.clone(),
                        component_paths: choice_paths,
                        covering_requirements: vec![pc.declaration.clone()],
                        required_declaration: ic.declaration.clone(),
                        ..Default::default()
                    });
                } else {
                    net_covered = false;
                    passed = false;
                    let ce = build_counterexample(pub_port, ic, &public_choices);
                    let declaring_loc =
                        locations.connect_decl_for(&pub_port.name, ic, &public_choices);
                    let using_loc = locations.choice_use(ic).or_else(|| declaring_loc.clone());
                    per_choice_entries.push(InterfaceCheckEntry {
                        key: format!("external_wiring:coverage:{net}:{ic_idx}"),
                        kind: EnumValue::from(
                            InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT,
                        ),
                        status: EnumValue::from(
                            InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED,
                        ),
                        occurrence_path: ic.occurrence_path.clone(),
                        port: pub_port.name.clone(),
                        site_key: ic.site_key.clone(),
                        attachment_events: net_graph.attachments.clone(),
                        counterexample: MessageField::some(ce.clone()),
                        diagnostics: vec![InterfaceDiagnostic {
                            message: ce.description.clone(),
                            rule: "connect_coverage".to_string(),
                            declaring_location: opt_loc(declaring_loc),
                            using_location: opt_loc(using_loc),
                            ..Default::default()
                        }],
                        required_declaration: ic.declaration.clone(),
                        ..Default::default()
                    });
                }
            }

            if net_covered {
                entries.push(InterfaceCheckEntry {
                    key: format!("external_wiring:net:{net}"),
                    kind: EnumValue::from(
                        InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT,
                    ),
                    status: EnumValue::from(
                        InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT,
                    ),
                    port: pub_port.name.clone(),
                    attachment_events: net_graph.attachments.clone(),
                    component_paths: witness_paths,
                    covering_requirements: covering_decls,
                    ..Default::default()
                });
            }
            entries.extend(per_choice_entries);
        } else {
            // Internal net (not exported as a port of the parent).
            if internal_choices.is_empty() {
                continue;
            }
            let choice_sets: Vec<BTreeSet<CompId>> = internal_choices
                .iter()
                .map(|ic| ic.components.clone())
                .collect();
            match common_component(&choice_sets) {
                None => {
                    passed = false;
                    let main_comp =
                        select_main_internal_component(&internal_choices, has_connected_child_pin);
                    let mut connected_set: BTreeSet<String> = BTreeSet::new();
                    if let Some(mc) = main_comp {
                        for ic in &internal_choices {
                            if ic.components.contains(&mc) {
                                for (_, c, lbl) in &ic.members {
                                    if *c == mc {
                                        connected_set.insert(lbl.clone());
                                    }
                                }
                            }
                        }
                    }
                    let connected_sites: Vec<String> = connected_set.into_iter().collect();
                    let main_anchor_loc = main_comp.and_then(|mc| {
                        internal_choices
                            .iter()
                            .filter(|ic| ic.components.contains(&mc))
                            .find_map(|ic| locations.choice_use(ic))
                    });

                    let mut net_unfed: BTreeSet<String> = BTreeSet::new();
                    let mut unsatisfied_branch_list: Vec<String> = Vec::new();
                    let mut per_choice_entries: Vec<InterfaceCheckEntry> =
                        Vec::with_capacity(internal_choices.len());

                    for (ic_idx, ic) in internal_choices.iter().enumerate() {
                        if let Some(mc) = main_comp
                            && ic.components.contains(&mc)
                        {
                            let choice_paths = witness_paths_for_internal_choice(
                                ic_idx,
                                mc,
                                &internal_choices,
                                &net_graph,
                            );
                            per_choice_entries.push(InterfaceCheckEntry {
                                key: format!("external_wiring:internal_choice:{net}:{ic_idx}"),
                                kind: EnumValue::from(
                                    InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT,
                                ),
                                status: EnumValue::from(
                                    InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY,
                                ),
                                occurrence_path: ic.occurrence_path.clone(),
                                port: net.clone(),
                                site_key: ic.site_key.clone(),
                                attachment_events: net_graph.attachments.clone(),
                                component_paths: choice_paths,
                                required_declaration: ic.declaration.clone(),
                                ..Default::default()
                            });
                        } else {
                            let choice_unfed_set: BTreeSet<String> = ic
                                .members
                                .iter()
                                .filter(|&&(_, c, _)| Some(c) != main_comp)
                                .map(|(_, _, lbl)| lbl.clone())
                                .collect();
                            net_unfed.extend(choice_unfed_set.iter().cloned());
                            let choice_unfed: Vec<String> = choice_unfed_set.into_iter().collect();
                            let comps: Vec<String> =
                                ic.components.iter().map(|c| format!("#{c}")).collect();
                            unsatisfied_branch_list.push(format!(
                                "{} (components [{}])",
                                ic.declaration,
                                comps.join(", ")
                            ));

                            let using_loc = locations
                                .choice_use(ic)
                                .or_else(|| locations.interface_loc());
                            let declaring_loc = if !ic.occurrence_path.is_empty() {
                                locations
                                    .child_target_decl(&ic.occurrence_path)
                                    .or_else(|| main_anchor_loc.clone())
                                    .or_else(|| locations.interface_loc())
                                    .or_else(|| using_loc.clone())
                            } else {
                                main_anchor_loc
                                    .clone()
                                    .or_else(|| locations.interface_loc())
                                    .or_else(|| using_loc.clone())
                            };
                            let desc = if !connected_sites.is_empty() {
                                format!(
                                    "internal net `{net}`: {} is not reached by main connected \
                                     component [{}]; disconnected branch(es): [{}]",
                                    ic.declaration,
                                    connected_sites.join(", "),
                                    choice_unfed.join(", "),
                                )
                            } else {
                                format!(
                                    "internal net `{net}`: {} has no external connection to \
                                     another endpoint; disconnected branch(es): [{}]",
                                    ic.declaration,
                                    choice_unfed.join(", "),
                                )
                            };
                            let choice_ce = Counterexample {
                                description: desc.clone(),
                                connected_sites: connected_sites.clone(),
                                unfed_branches: choice_unfed,
                                ..Default::default()
                            };
                            per_choice_entries.push(InterfaceCheckEntry {
                                key: format!("external_wiring:internal_choice:{net}:{ic_idx}"),
                                kind: EnumValue::from(
                                    InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT,
                                ),
                                status: EnumValue::from(
                                    InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED,
                                ),
                                occurrence_path: ic.occurrence_path.clone(),
                                port: net.clone(),
                                site_key: ic.site_key.clone(),
                                attachment_events: net_graph.attachments.clone(),
                                counterexample: MessageField::some(choice_ce),
                                diagnostics: vec![InterfaceDiagnostic {
                                    message: desc,
                                    rule: "internal_net_connectivity".to_string(),
                                    declaring_location: opt_loc(declaring_loc),
                                    using_location: opt_loc(using_loc),
                                    ..Default::default()
                                }],
                                required_declaration: ic.declaration.clone(),
                                ..Default::default()
                            });
                        }
                    }

                    let unfed: Vec<String> = net_unfed.into_iter().collect();
                    let first_loc = internal_choices
                        .iter()
                        .filter(|ic| main_comp.is_none_or(|mc| !ic.components.contains(&mc)))
                        .find_map(|ic| locations.choice_use(ic))
                        .or_else(|| {
                            internal_choices
                                .iter()
                                .find_map(|ic| locations.choice_use(ic))
                        })
                        .or_else(|| locations.interface_loc());
                    let second_loc = main_anchor_loc
                        .filter(|loc| first_loc.as_ref() != Some(loc))
                        .or_else(|| {
                            internal_choices.iter().find_map(|ic| {
                                let loc = locations.choice_use(ic)?;
                                (first_loc.as_ref() != Some(&loc)).then_some(loc)
                            })
                        })
                        .or_else(|| locations.interface_loc())
                        .or_else(|| first_loc.clone());
                    let summary_msg = if !connected_sites.is_empty() {
                        format!(
                            "internal net `{net}` has no single external wiring component \
                             reaching all required choices (connected group [{}]; unfed \
                             branch(es) [{}]): {}",
                            connected_sites.join(", "),
                            unfed.join(", "),
                            unsatisfied_branch_list.join("; ")
                        )
                    } else {
                        format!(
                            "internal net `{net}` has no single external wiring component \
                             reaching all required choices: {}",
                            unsatisfied_branch_list.join("; ")
                        )
                    };
                    entries.push(InterfaceCheckEntry {
                        key: format!("external_wiring:internal:{net}"),
                        kind: EnumValue::from(
                            InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT,
                        ),
                        status: EnumValue::from(
                            InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED,
                        ),
                        port: net.clone(),
                        attachment_events: net_graph.attachments.clone(),
                        counterexample: MessageField::some(Counterexample {
                            description: summary_msg.clone(),
                            connected_sites,
                            unfed_branches: unfed,
                            ..Default::default()
                        }),
                        diagnostics: vec![InterfaceDiagnostic {
                            message: summary_msg,
                            rule: "internal_net_connectivity".to_string(),
                            declaring_location: opt_loc(first_loc),
                            using_location: opt_loc(second_loc),
                            ..Default::default()
                        }],
                        ..Default::default()
                    });
                    entries.extend(per_choice_entries);
                }
                Some(common_comp) => {
                    // Require another distinct logical endpoint whenever a
                    // connected child pin sits on this internal net.
                    if has_connected_child_pin && endpoints.len() < 2 {
                        passed = false;
                        let sole = endpoints
                            .iter()
                            .next()
                            .map(LogicalEndpoint::display)
                            .unwrap_or_else(|| net.clone());
                        let using_loc = internal_choices
                            .iter()
                            .find_map(|ic| locations.choice_use(ic))
                            .or_else(|| locations.interface_loc());
                        let declaring_loc = internal_choices
                            .iter()
                            .find(|ic| !ic.occurrence_path.is_empty())
                            .and_then(|ic| locations.child_target_decl(&ic.occurrence_path))
                            .or_else(|| locations.interface_loc())
                            .or_else(|| using_loc.clone());
                        let msg = format!(
                            "internal net `{net}` has only one logical endpoint (`{sole}`); \
                             joining sites of a single child pin without another distinct \
                             endpoint does not satisfy its connection requirement"
                        );
                        entries.push(InterfaceCheckEntry {
                            key: format!("external_wiring:internal:{net}"),
                            kind: EnumValue::from(
                                InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT,
                            ),
                            status: EnumValue::from(
                                InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED,
                            ),
                            port: net.clone(),
                            attachment_events: net_graph.attachments.clone(),
                            diagnostics: vec![InterfaceDiagnostic {
                                message: msg.clone(),
                                rule: "distinct_endpoint".to_string(),
                                declaring_location: opt_loc(declaring_loc.clone()),
                                using_location: opt_loc(using_loc.clone()),
                                ..Default::default()
                            }],
                            ..Default::default()
                        });
                        for (ic_idx, ic) in internal_choices.iter().enumerate() {
                            let choice_use = locations.choice_use(ic).or_else(|| using_loc.clone());
                            let choice_decl = if !ic.occurrence_path.is_empty() {
                                locations
                                    .child_target_decl(&ic.occurrence_path)
                                    .or_else(|| declaring_loc.clone())
                            } else {
                                declaring_loc.clone()
                            };
                            entries.push(InterfaceCheckEntry {
                                key: format!("external_wiring:internal_choice:{net}:{ic_idx}"),
                                kind: EnumValue::from(
                                    InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT,
                                ),
                                status: EnumValue::from(
                                    InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED,
                                ),
                                occurrence_path: ic.occurrence_path.clone(),
                                port: net.clone(),
                                site_key: ic.site_key.clone(),
                                attachment_events: net_graph.attachments.clone(),
                                diagnostics: vec![InterfaceDiagnostic {
                                    message: msg.clone(),
                                    rule: "distinct_endpoint".to_string(),
                                    declaring_location: opt_loc(choice_decl),
                                    using_location: opt_loc(choice_use),
                                    ..Default::default()
                                }],
                                required_declaration: ic.declaration.clone(),
                                ..Default::default()
                            });
                        }
                    } else {
                        // Reconstruct shortest paths from the first member in
                        // `common_comp` to every subsequent choice's member in
                        // `common_comp`, and record independent per-choice
                        // `SATISFIED_LOCALLY` witness entries.
                        let mut seen_nodes: HashSet<usize> = HashSet::new();
                        let chosen_nodes: Vec<usize> = internal_choices
                            .iter()
                            .filter_map(|ic| {
                                ic.members
                                    .iter()
                                    .find(|&&(_, m_comp, _)| m_comp == common_comp)
                                    .map(|&(nid, _, _)| nid)
                            })
                            .filter(|&nid| seen_nodes.insert(nid))
                            .collect();
                        let mut paths = Vec::new();
                        if let Some(&anchor) = chosen_nodes.first() {
                            for &other in &chosen_nodes[1..] {
                                if let Some(p) = net_graph.shortest_path(anchor, other) {
                                    paths.push(p);
                                }
                            }
                        }
                        entries.push(InterfaceCheckEntry {
                            key: format!("external_wiring:internal:{net}"),
                            kind: EnumValue::from(
                                InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT,
                            ),
                            status: EnumValue::from(
                                InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY,
                            ),
                            port: net.clone(),
                            attachment_events: net_graph.attachments.clone(),
                            component_paths: paths,
                            ..Default::default()
                        });
                        for (ic_idx, ic) in internal_choices.iter().enumerate() {
                            let choice_paths = witness_paths_for_internal_choice(
                                ic_idx,
                                common_comp,
                                &internal_choices,
                                &net_graph,
                            );
                            entries.push(InterfaceCheckEntry {
                                key: format!("external_wiring:internal_choice:{net}:{ic_idx}"),
                                kind: EnumValue::from(
                                    InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT,
                                ),
                                status: EnumValue::from(
                                    InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY,
                                ),
                                occurrence_path: ic.occurrence_path.clone(),
                                port: net.clone(),
                                site_key: ic.site_key.clone(),
                                attachment_events: net_graph.attachments.clone(),
                                component_paths: choice_paths,
                                required_declaration: ic.declaration.clone(),
                                ..Default::default()
                            });
                        }
                    }
                }
            }
        }
    }

    // 3. Unconditionally validate connected support for every individual
    //    `PrivateSite` across all flattened private subcells, even when no via
    //    landing was deferred on that site.
    for ps in &input.drawing_bindings.private_sites {
        if let Err(violation) =
            validate_private_site_support(ps, &private_support_by_net, &locations)
        {
            passed = false;
            entries.push(*violation);
        }
    }

    ExternalWiringResult {
        passed,
        derived_can_leave_open,
        resolved_whole_forwards,
        entries,
    }
}
