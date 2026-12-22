// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The check's inputs, indexed once for its passes over the nets.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use cell_rust_proto::ledare::cell;
use circuit_rust_proto::ledare::{Module, module};
use physical_interface_rust_proto::ledare::{
    ContributionKind, DrawingBindings, InterfacePort, LayerOwnership, PhysicalInterface,
    Requirement,
};

use crate::locations::LocationLookup;
use crate::net_graph::FinishingShapeInfo;
use crate::rules::{WiringRules, pi_rect_checked};
use crate::{ExternalWiringInput, PlacedChildInput};

/// One pin of a placed checked child.
pub(super) struct ChildPin<'a> {
    pub(super) instance: &'a str,
    pub(super) port: &'a InterfacePort,
    pub(super) interface: &'a PhysicalInterface,
}

/// The inputs of one check, with the lookups that its nets share.
pub(super) struct WiringContext<'a> {
    pub(super) input: &'a ExternalWiringInput<'a>,
    pub(super) rules: WiringRules,
    pub(super) locations: LocationLookup<'a>,
    /// Placed checked children by instance name (sorted deterministically).
    pub(super) children_by_inst: BTreeMap<&'a str, PlacedChildInput<'a>>,
    /// Published parent ports by port name.
    pub(super) published_ports_by_name: BTreeMap<&'a str, &'a InterfacePort>,
    /// `(instance, child_port) -> can_leave_open` of the placed checked children.
    pub(super) child_can_leave_open: HashMap<(String, String), bool>,
    /// Finishing shape indices of cell 0, which never join anything. Those that
    /// [`Self::finishing_on`] gives can still support a public site.
    pub(super) excluded_finishing_shapes: HashSet<u32>,
    /// Shapes whose only contributions are forwarded copies.
    pub(super) pure_forwarded_copy_shapes: HashSet<u32>,
    /// `LayerOwnership` by shape_index for via_name/scope resolution.
    pub(super) ownership_by_shape: HashMap<u32, Vec<&'a LayerOwnership>>,
    /// `(instance_name, child_port) -> parent_net` from the circuit's top module.
    inst_connections: HashMap<(&'a str, &'a str), &'a str>,
    /// Candidate requirements by parent port.
    parent_reqs_by_port: HashMap<&'a str, Vec<&'a Requirement>>,
    finishing_by_net: HashMap<&'a str, Vec<FinishingShapeInfo>>,
    /// Placed child pins by parent net.
    child_pins_by_net: BTreeMap<&'a str, Vec<ChildPin<'a>>>,
}

impl<'a> WiringContext<'a> {
    pub(super) fn new(input: &'a ExternalWiringInput<'a>) -> Self {
        let mut children_by_inst: BTreeMap<&str, PlacedChildInput<'_>> = BTreeMap::new();
        for &child in input.placed_children {
            children_by_inst.insert(child.instance, child);
        }
        let mut published_ports_by_name: BTreeMap<&str, &InterfacePort> = BTreeMap::new();
        for port in &input.candidate.ports {
            published_ports_by_name.insert(port.name.as_str(), port);
        }
        let mut parent_reqs_by_port: HashMap<&str, Vec<&Requirement>> = HashMap::new();
        for req in &input.candidate.requirements {
            parent_reqs_by_port
                .entry(req.port.as_str())
                .or_default()
                .push(req);
        }
        let mut ownership_by_shape: HashMap<u32, Vec<&LayerOwnership>> = HashMap::new();
        for lo in &input.drawing_bindings.layer_ownership {
            ownership_by_shape
                .entry(lo.shape_index)
                .or_default()
                .push(lo);
        }
        let inst_connections = instance_connections(input.top_module);
        let mut child_can_leave_open: HashMap<(String, String), bool> = HashMap::new();
        let mut child_pins_by_net: BTreeMap<&str, Vec<ChildPin<'_>>> = BTreeMap::new();
        for (&instance, child) in &children_by_inst {
            for port in &child.interface.ports {
                child_can_leave_open.insert(
                    (instance.to_string(), port.name.clone()),
                    port.can_leave_open,
                );
                if let Some(&parent_net) = inst_connections.get(&(instance, port.name.as_str()))
                    && !parent_net.is_empty()
                {
                    child_pins_by_net
                        .entry(parent_net)
                        .or_default()
                        .push(ChildPin {
                            instance,
                            port,
                            interface: child.interface,
                        });
                }
            }
        }
        Self {
            input,
            rules: WiringRules::from_pdk(input.pdk),
            locations: LocationLookup::new(input.drawing_bindings),
            children_by_inst,
            published_ports_by_name,
            child_can_leave_open,
            excluded_finishing_shapes: excluded_finishing_shapes(input),
            pure_forwarded_copy_shapes: pure_forwarded_copy_shapes(input.drawing_bindings),
            ownership_by_shape,
            inst_connections,
            parent_reqs_by_port,
            finishing_by_net: finishing_by_net(input.drawing_bindings),
            child_pins_by_net,
        }
    }

    /// Every net to inspect, in deterministic sorted order.
    pub(super) fn nets(&self) -> BTreeSet<String> {
        let mut all_nets: BTreeSet<String> = BTreeSet::new();
        for port in &self.input.candidate.ports {
            all_nets.insert(port.name.clone());
        }
        for &net in self.inst_connections.values() {
            if !net.is_empty() {
                all_nets.insert(net.to_string());
            }
        }
        for tp in &self.input.drawing_bindings.terminal_pieces {
            if !tp.net.is_empty() {
                all_nets.insert(tp.net.clone());
            }
        }
        for rc in &self.input.drawing_bindings.run_contributions {
            if !rc.net.is_empty() {
                all_nets.insert(rc.net.clone());
            }
        }
        all_nets
    }

    /// The parent net that a child's pin connects to.
    pub(super) fn net_of_pin(&self, instance: &str, port: &str) -> Option<&'a str> {
        self.inst_connections.get(&(instance, port)).copied()
    }

    /// The placed child pins on parent net `net`.
    pub(super) fn child_pins_on(&self, net: &str) -> &[ChildPin<'a>] {
        self.child_pins_by_net
            .get(net)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// The candidate's requirements on its port `port`.
    pub(super) fn requirements_on(&self, port: &str) -> &[&'a Requirement] {
        self.parent_reqs_by_port
            .get(port)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// The finishing shapes on parent net `net`.
    pub(super) fn finishing_on(&self, net: &str) -> &[FinishingShapeInfo] {
        self.finishing_by_net
            .get(net)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }
}

fn instance_connections(top_module: &Module) -> HashMap<(&str, &str), &str> {
    let mut inst_connections: HashMap<(&str, &str), &str> = HashMap::new();
    if let Some(module::Body::Netlist(netlist)) = &top_module.body {
        for inst in &netlist.instances {
            for conn in &inst.connections {
                inst_connections
                    .insert((inst.name.as_str(), conn.port.as_str()), conn.net.as_str());
            }
        }
    }
    inst_connections
}

/// Collects the finishing shape indices of cell 0, by their provenance, their
/// `relaxed_strip` mark or their contributions.
fn excluded_finishing_shapes(input: &ExternalWiringInput<'_>) -> HashSet<u32> {
    let mut excluded: HashSet<u32> = HashSet::new();
    for fin in &input.drawing_bindings.finishing_provenance {
        excluded.insert(fin.shape_index);
    }
    if let Some(cell::Body::Geometry(geom)) = &input.tree.message(0).body {
        for (idx, shape) in geom.shapes.iter().enumerate() {
            if shape.relaxed_strip
                && let Ok(u) = u32::try_from(idx)
            {
                excluded.insert(u);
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
            excluded.insert(rc.shape_index);
        }
    }
    excluded
}

fn finishing_by_net(bindings: &DrawingBindings) -> HashMap<&str, Vec<FinishingShapeInfo>> {
    let mut by_net: HashMap<&str, Vec<FinishingShapeInfo>> = HashMap::new();
    for fin in &bindings.finishing_provenance {
        if let Some(r) = pi_rect_checked(fin.rect.as_option()) {
            by_net
                .entry(fin.net.as_str())
                .or_default()
                .push(FinishingShapeInfo {
                    layer: fin.layer.clone(),
                    rect: r,
                    origin_shape_index: fin.origin_shape_index,
                });
        }
    }
    by_net
}

/// Forwarded-copy-only shapes: exclude any shape_index whose ONLY
/// run_contributions are `CONTRIBUTION_FORWARDED_COPY`.
fn pure_forwarded_copy_shapes(bindings: &DrawingBindings) -> HashSet<u32> {
    let mut forwarded_copy_shapes: HashSet<u32> = HashSet::new();
    let mut non_copy_shapes: HashSet<u32> = HashSet::new();
    for rc in &bindings.run_contributions {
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
    forwarded_copy_shapes
        .difference(&non_copy_shapes)
        .copied()
        .collect()
}
