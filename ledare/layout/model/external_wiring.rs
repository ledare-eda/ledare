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

use std::collections::{BTreeMap, BTreeSet, HashSet};

use cell_tree::Tree;
use circuit_rust_proto::ledare::Module;
use geometry::Transform;
use pdk_rust_proto::ledare::Pdk;
use physical_interface::resolve_port_connect_requirements;
use physical_interface_rust_proto::ledare::{
    ConnectRequirement, DrawingBindings, InterfaceCheckEntry, InterfaceCheckEntryKind,
    InterfaceCheckStatus, InterfacePort, PhysicalInterface, requirement,
};

use crate::choices::{InternalChoice, InternalChoices, forwarded_child_port};
use crate::context::WiringContext;
use crate::entries::{diagnostic, entry};
use crate::graph_builder::build_net_graph;
use crate::net_graph::NetGraph;
use crate::private_sites::{PrivateSupport, private_support_on, validate_private_site_support};

#[path = "external_wiring/choices.rs"]
mod choices;
#[path = "external_wiring/context.rs"]
mod context;
#[path = "external_wiring/entries.rs"]
mod entries;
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
#[path = "external_wiring/nodes.rs"]
mod nodes;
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
    let context = WiringContext::new(input);
    let mut result = ExternalWiringResult {
        passed: true,
        derived_can_leave_open: BTreeMap::new(),
        resolved_whole_forwards: resolved_whole_forwards(&context),
        entries: Vec::new(),
    };

    // 1. Check `no_connect()` enforcement on every explicitly left-open pin of
    //    every placed checked child.
    check_open_pins(&context, &mut result);

    // 2. Build the external wiring graph ONCE per net and evaluate attachments,
    //    public exports/unions, policy coverage, and derived `can_leave_open`.
    let private_layers: HashSet<&str> = input
        .drawing_bindings
        .private_sites
        .iter()
        .map(|ps| ps.layer.as_str())
        .collect();
    let mut private_support_by_net = PrivateSupport::new();
    for net in &context.nets() {
        let net_graph = build_net_graph(net, &context);
        let private_support = private_support_on(&private_layers, &net_graph);
        if !private_support.is_empty() {
            private_support_by_net.insert(net.clone(), private_support);
        }
        if !net_graph.landing_violations.is_empty() {
            result.passed = false;
            result
                .entries
                .extend(net_graph.landing_violations.iter().cloned());
        }

        let check = NetCheck {
            context: &context,
            net,
            graph: &net_graph,
            internal: &InternalChoices::gather(net, &context, &net_graph),
        };
        if let Some(&pub_port) = context.published_ports_by_name.get(net.as_str()) {
            check.check_exported(pub_port, &mut result);
        } else {
            check.check_internal(&mut result);
        }
    }

    // 3. Unconditionally validate connected support for every individual
    //    `PrivateSite` across all flattened private subcells, even when no via
    //    landing was deferred on that site.
    for ps in &input.drawing_bindings.private_sites {
        if let Err(violation) =
            validate_private_site_support(ps, &private_support_by_net, &context.locations)
        {
            result.passed = false;
            result.entries.push(*violation);
        }
    }
    result
}

/// The connect requirements that each `WholeForward` port of the candidate
/// takes from the child port that it forwards.
fn resolved_whole_forwards(
    context: &WiringContext<'_>,
) -> BTreeMap<String, Vec<ConnectRequirement>> {
    let mut resolved: BTreeMap<String, Vec<ConnectRequirement>> = BTreeMap::new();
    for req in &context.input.candidate.requirements {
        if let Some(requirement::Kind::WholeForward(fwd)) = &req.kind
            && let Some((cport, creqs)) = forwarded_child_port(fwd, &context.children_by_inst)
        {
            resolved.insert(
                req.port.clone(),
                resolve_port_connect_requirements(cport, &creqs),
            );
        }
    }
    resolved
}

/// Records each explicitly left-open pin of a placed checked child, a violation
/// where the child needs it connected.
fn check_open_pins(context: &WiringContext<'_>, result: &mut ExternalWiringResult) {
    for (&inst_name, child) in &context.children_by_inst {
        for cport in &child.interface.ports {
            let pin_key = (inst_name.to_string(), cport.name.clone());
            if !context.input.open_pins.contains(&pin_key) {
                continue;
            }
            if !cport.can_leave_open {
                result.passed = false;
            }
            result
                .entries
                .push(open_pin_entry(context, inst_name, cport));
        }
    }
}

fn open_pin_entry(
    context: &WiringContext<'_>,
    inst_name: &str,
    cport: &InterfacePort,
) -> InterfaceCheckEntry {
    let pin_entry = |status| InterfaceCheckEntry {
        occurrence_path: inst_name.to_string(),
        port: cport.name.clone(),
        ..entry(
            format!("external_wiring:open_pin:{inst_name}:{}", cport.name),
            InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE,
            status,
        )
    };
    if cport.can_leave_open {
        return pin_entry(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_DELIBERATELY_UNUSED);
    }
    let locations = &context.locations;
    let using_loc = locations
        .instance_use(inst_name)
        .or_else(|| locations.interface_loc());
    let declaring_loc = locations
        .child_target_decl(inst_name)
        .or_else(|| locations.interface_loc())
        .or_else(|| using_loc.clone());
    InterfaceCheckEntry {
        diagnostics: vec![diagnostic(
            format!(
                "{inst_name}.{} is left open via no_connect(), but its checked \
                 interface sets can_leave_open=false because its internal branches \
                 require an external parent connection",
                cport.name
            ),
            "no_connect",
            declaring_loc,
            using_loc,
        )],
        ..pin_entry(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
    }
}

/// One net to judge: its verified graph, and what its own child pins and
/// terminals ask of it.
struct NetCheck<'a> {
    context: &'a WiringContext<'a>,
    net: &'a str,
    graph: &'a NetGraph,
    internal: &'a InternalChoices,
}

impl NetCheck<'_> {
    /// An entry on the net as a whole.
    fn net_entry(&self, key: String, status: InterfaceCheckStatus) -> InterfaceCheckEntry {
        InterfaceCheckEntry {
            port: self.net.to_string(),
            attachment_events: self.graph.attachments.clone(),
            ..entry(
                key,
                InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT,
                status,
            )
        }
    }

    /// An entry on one internal choice of the net.
    fn choice_entry(
        &self,
        key: String,
        ic: &InternalChoice,
        status: InterfaceCheckStatus,
    ) -> InterfaceCheckEntry {
        InterfaceCheckEntry {
            occurrence_path: ic.occurrence_path.clone(),
            site_key: ic.site_key.clone(),
            required_declaration: ic.declaration.clone(),
            ..self.net_entry(key, status)
        }
    }
}
