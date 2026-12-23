// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the circuit's top module says of the block's boundary: the ports and
//! groups that its interface must have, and whether the [`SchematicBindings`] and
//! the authored declarations agree with it.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use buffa::MessageField;
use cell_tree::Tree;
use circuit_rust_proto::ledare::{Device, Instance, Module, Package, device, module};
use declarations_rust_proto::ledare::procedural::SchematicBindings;
use geometry::Rect;
use physical_interface::{Region, proto_rect};
use physical_interface_rust_proto::ledare::{
    InterfaceCheckEntry, InterfaceCheckEntryKind, InterfacePin, InterfacePort, PhysicalInterface,
    PortGroup,
};

use crate::entries::violated_entry;

pub(super) fn find_top_module(package: &Package) -> Result<&Module, String> {
    package
        .modules
        .iter()
        .find(|m| m.name == package.top)
        .ok_or_else(|| format!("circuit package has no top module {:?}", package.top))
}

pub(super) fn build_ports_and_groups(
    top_module: &Module,
    tree: &Tree,
) -> Result<(Vec<PortGroup>, Vec<InterfacePort>), String> {
    // Collect pins from top cell by net, preserving authored pin order.
    let mut pins_by_net: HashMap<&str, Vec<(&str, Rect)>> = HashMap::new();
    for pin in cell_box::pins(tree, 0) {
        let rect = cell_tree::rect(pin.rect.as_option());
        pins_by_net
            .entry(pin.net.as_str())
            .or_default()
            .push((pin.layer.as_str(), rect));
    }

    let mut port_groups: Vec<PortGroup> = Vec::new();
    let mut active_group: Option<&str> = None;
    let mut ports: Vec<InterfacePort> = Vec::with_capacity(top_module.ports.len());

    for port in &top_module.ports {
        if port.group.is_empty() {
            active_group = None;
        } else if active_group != Some(port.group.as_str()) {
            active_group = Some(port.group.as_str());
            port_groups.push(PortGroup {
                name: port.group.clone(),
                ports: vec![port.name.clone()],
                ..Default::default()
            });
        } else if let Some(last) = port_groups.last_mut() {
            last.ports.push(port.name.clone());
        }

        // Schematic `no_connect` means the module connects no internal device or
        // instance pin to the port (e.g. a substrate ground) and is distinct
        // from physical `can_leave_open`, which defaults to false.
        let pin_list = pins_by_net
            .get(port.name.as_str())
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let single_unnamed_pin = pin_list.len() == 1;
        let mut pins = Vec::with_capacity(pin_list.len());
        for (idx, &(layer, rect)) in pin_list.iter().enumerate() {
            let key = if single_unnamed_pin {
                String::new()
            } else {
                format!("pin_{idx}")
            };
            let region = Region::from_rects([rect])
                .map_err(|e| format!("port `{}` pin {idx}: {e}", port.name))?;
            pins.push(InterfacePin {
                key,
                layer: layer.to_string(),
                region: MessageField::some(region.to_proto()),
                ..Default::default()
            });
        }

        ports.push(InterfacePort {
            name: port.name.clone(),
            group: port.group.clone(),
            can_leave_open: false,
            single_unnamed_pin,
            pins,
            ..Default::default()
        });
    }

    Ok((port_groups, ports))
}

/// Each group's name and its ports' names, in order.
pub(super) fn group_members(groups: &[PortGroup]) -> Vec<(&str, Vec<&str>)> {
    groups
        .iter()
        .map(|g| {
            (
                g.name.as_str(),
                g.ports.iter().map(String::as_str).collect(),
            )
        })
        .collect()
}

/// The instances of a circuit's top module and what they connect.
pub(super) struct CircuitInstances<'a> {
    pub(super) all: &'a [Instance],
    /// Each instance's module. Of instances with one name, the last counts.
    pub(super) module_by_name: BTreeMap<&'a str, &'a str>,
    /// The name of each instance that an earlier one has already, in the
    /// circuit's order.
    pub(super) duplicates: Vec<&'a str>,
    /// The net on each `(instance, port)`.
    pub(super) connections: HashMap<(&'a str, &'a str), &'a str>,
}

impl<'a> CircuitInstances<'a> {
    pub(super) fn of(top_module: &'a Module) -> Self {
        let mut out = CircuitInstances {
            all: match &top_module.body {
                Some(module::Body::Netlist(netlist)) => netlist.instances.as_slice(),
                _ => &[],
            },
            module_by_name: BTreeMap::new(),
            duplicates: Vec::new(),
            connections: HashMap::new(),
        };
        for inst in out.all {
            if out
                .module_by_name
                .insert(inst.name.as_str(), inst.module.as_str())
                .is_some()
            {
                out.duplicates.push(inst.name.as_str());
            }
            for conn in &inst.connections {
                out.connections
                    .insert((inst.name.as_str(), conn.port.as_str()), conn.net.as_str());
            }
        }
        out
    }
}

fn record_device_nets<'a>(dev: &'a Device, net_pin_count: &mut HashMap<&'a str, usize>) {
    let mut bump = |net: &'a str| {
        if !net.is_empty() {
            *net_pin_count.entry(net).or_insert(0) += 1;
        }
    };
    match &dev.kind {
        Some(device::Kind::Mosfet(m)) => {
            bump(&m.d);
            bump(&m.g);
            bump(&m.s);
            bump(&m.b);
        }
        Some(device::Kind::PdkResistor(r)) => {
            bump(&r.a);
            bump(&r.b);
            bump(&r.body);
        }
        Some(device::Kind::PdkCapacitor(c)) => {
            bump(&c.a);
            bump(&c.b);
        }
        Some(device::Kind::PdkDiode(d)) => {
            bump(&d.a);
            bump(&d.c);
        }
        Some(device::Kind::IdealResistor(r)) => {
            bump(&r.a);
            bump(&r.b);
        }
        Some(device::Kind::IdealCapacitor(c)) => {
            bump(&c.a);
            bump(&c.b);
        }
        Some(device::Kind::IdealInductor(l)) => {
            bump(&l.a);
            bump(&l.b);
        }
        Some(device::Kind::VoltageSource(v)) => {
            bump(&v.p);
            bump(&v.n);
        }
        Some(device::Kind::CurrentSource(i)) => {
            bump(&i.p);
            bump(&i.n);
        }
        Some(device::Kind::Vcvs(e)) => {
            bump(&e.p);
            bump(&e.n);
            bump(&e.cp);
            bump(&e.cn);
        }
        Some(device::Kind::Vccs(g)) => {
            bump(&g.p);
            bump(&g.n);
            bump(&g.cp);
            bump(&g.cn);
        }
        Some(device::Kind::Switch(s)) => {
            bump(&s.a);
            bump(&s.b);
            bump(&s.cp);
            bump(&s.cn);
        }
        None => {}
    }
}

/// Cross-checks `SchematicBindings` metadata (module name, ports, group order,
/// `no_connect`, and `open_ports`) against the resolved circuit top module.
pub(super) fn check_bindings_match_circuit(
    top_module: &Module,
    expected_groups: &[PortGroup],
    bindings: &SchematicBindings,
    entries: &mut Vec<InterfaceCheckEntry>,
) -> bool {
    let mut ok = true;
    if bindings.module != top_module.name {
        ok = false;
        entries.push(violated_entry(
            "bindings:module",
            InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
            "bindings",
            format!(
                "SchematicBindings module {:?} does not match circuit top module {:?}",
                bindings.module, top_module.name
            ),
        ));
    }
    let expected_ports: Vec<(&str, &str)> = top_module
        .ports
        .iter()
        .map(|p| (p.name.as_str(), p.group.as_str()))
        .collect();
    let bound_ports: Vec<(&str, &str)> = bindings
        .ports
        .iter()
        .map(|p| (p.name.as_str(), p.group.as_str()))
        .collect();
    if bound_ports != expected_ports {
        ok = false;
        entries.push(violated_entry(
            "bindings:ports",
            InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
            "bindings",
            format!(
                "SchematicBindings ports {bound_ports:?} do not match circuit ports \
                 {expected_ports:?}"
            ),
        ));
    }
    let expected_group_order: Vec<&str> = expected_groups.iter().map(|g| g.name.as_str()).collect();
    let bound_group_order: Vec<&str> = bindings
        .port_group_order
        .iter()
        .map(String::as_str)
        .collect();
    if bound_group_order != expected_group_order {
        ok = false;
        entries.push(violated_entry(
            "bindings:port_group_order",
            InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
            "bindings",
            format!(
                "SchematicBindings port_group_order {bound_group_order:?} does not match circuit \
                 port group order {expected_group_order:?}"
            ),
        ));
    }

    if let Some(module::Body::Netlist(netlist)) = &top_module.body {
        let port_names: BTreeSet<&str> = top_module.ports.iter().map(|p| p.name.as_str()).collect();
        let mut net_pin_count: HashMap<&str, usize> = HashMap::new();
        for dev in &netlist.devices {
            record_device_nets(dev, &mut net_pin_count);
        }
        let mut inst_conns: HashMap<(&str, &str), &str> = HashMap::new();
        for inst in &netlist.instances {
            for conn in &inst.connections {
                if !conn.net.is_empty() {
                    *net_pin_count.entry(conn.net.as_str()).or_insert(0) += 1;
                }
                inst_conns.insert((inst.name.as_str(), conn.port.as_str()), conn.net.as_str());
            }
        }

        for pb in &bindings.ports {
            if pb.no_connect && net_pin_count.get(pb.name.as_str()).copied().unwrap_or(0) > 0 {
                ok = false;
                entries.push(violated_entry(
                    format!("bindings:port_no_connect:{}", pb.name),
                    InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                    "bindings",
                    format!(
                        "SchematicBindings marks port `{}` as no_connect=true, but the circuit \
                         connects device or instance pins to net `{}`",
                        pb.name, pb.name
                    ),
                ));
            }
        }

        for ib in &bindings.instances {
            let mut seen_open: BTreeSet<&str> = BTreeSet::new();
            for open in &ib.open_ports {
                if !seen_open.insert(open.port.as_str()) {
                    ok = false;
                    entries.push(violated_entry(
                        format!("bindings:open_ports:{}:{}", ib.name, open.port),
                        InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                        "bindings",
                        format!(
                            "SchematicBindings lists duplicate open port `{}` on instance `{}`",
                            open.port, ib.name
                        ),
                    ));
                    continue;
                }
                match inst_conns.get(&(ib.name.as_str(), open.port.as_str())) {
                    None => {
                        ok = false;
                        entries.push(violated_entry(
                            format!("bindings:open_ports:{}:{}", ib.name, open.port),
                            InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                            "bindings",
                            format!(
                                "SchematicBindings declares open port `{}` (net `{}`) on instance \
                                 `{}`, which has no such port in circuit top module `{}`",
                                open.port, open.net, ib.name, top_module.name
                            ),
                        ));
                    }
                    Some(&actual_net) => {
                        if actual_net != open.net {
                            ok = false;
                            entries.push(violated_entry(
                                format!("bindings:open_ports:{}:{}", ib.name, open.port),
                                InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                                "bindings",
                                format!(
                                    "SchematicBindings declares open port `{}` on instance `{}` on \
                                     net `{}`, but circuit connects it to `{actual_net}`",
                                    open.port, ib.name, open.net
                                ),
                            ));
                        } else if port_names.contains(open.net.as_str()) {
                            ok = false;
                            entries.push(violated_entry(
                                format!("bindings:open_ports:{}:{}", ib.name, open.port),
                                InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                                "bindings",
                                format!(
                                    "SchematicBindings declares open port `{}` on instance `{}` on \
                                     net `{}`, which is a port of circuit top module `{}`",
                                    open.port, ib.name, open.net, top_module.name
                                ),
                            ));
                        } else if net_pin_count.get(open.net.as_str()).copied().unwrap_or(0) != 1 {
                            ok = false;
                            entries.push(violated_entry(
                                format!("bindings:open_ports:{}:{}", ib.name, open.port),
                                InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                                "bindings",
                                format!(
                                    "SchematicBindings declares open port `{}` on instance `{}` on \
                                     shared net `{}` (expected a dedicated net)",
                                    open.port, ib.name, open.net
                                ),
                            ));
                        }
                    }
                }
            }
        }
    }
    ok
}

/// Cross-checks authored `outline`, `ports`, and `port_groups` against the
/// actual drawn cell bounds (`bbox(&tree)`) and the resolved schematic
/// (`Package` + `SchematicBindings`), rejecting missing authored `ports` on any
/// block whose schematic has ports and populating only omitted `outline` or
/// `port_groups` defaults without silently trusting mismatched values.
pub(super) fn check_and_fill_authored_boundary(
    authored: &mut PhysicalInterface,
    bounds: Rect,
    expected_groups: &[PortGroup],
    expected_ports: &[InterfacePort],
    entries: &mut Vec<InterfaceCheckEntry>,
) -> bool {
    let mut ok = true;

    // 1. Outline: populate if unset, strictly verify against cell_box::bbox if set.
    match authored.outline.as_option() {
        None => {
            authored.outline = MessageField::some(proto_rect(bounds));
        }
        Some(given) => {
            if given.x0 != bounds.x0
                || given.y0 != bounds.y0
                || given.x1 != bounds.x1
                || given.y1 != bounds.y1
            {
                ok = false;
                entries.push(violated_entry(
                    "declaration:outline",
                    InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                    "outline",
                    format!(
                        "authored outline ({}, {})-({}, {}) does not match drawn cell bounds \
                         ({}, {})-({}, {})",
                        given.x0,
                        given.y0,
                        given.x1,
                        given.y1,
                        bounds.x0,
                        bounds.y0,
                        bounds.x1,
                        bounds.y1
                    ),
                ));
            }
        }
    }

    // 2. Ports & port_groups: populate only when authored omits them; otherwise
    // verify exact names, count, order, and port group membership.
    let expected_group_tuples = group_members(expected_groups);

    if authored.ports.is_empty() && expected_ports.is_empty() {
        if authored.port_groups.is_empty() {
            authored.port_groups = expected_groups.to_vec();
        } else {
            let authored_group_tuples = group_members(&authored.port_groups);
            if authored_group_tuples != expected_group_tuples {
                ok = false;
                entries.push(violated_entry(
                    "declaration:port_groups",
                    InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                    "port_groups",
                    format!(
                        "authored port_groups {authored_group_tuples:?} do not match schematic \
                         port_groups {expected_group_tuples:?}"
                    ),
                ));
            }
        }
    } else {
        let authored_names: Vec<&str> = authored.ports.iter().map(|p| p.name.as_str()).collect();
        let expected_names: Vec<&str> = expected_ports.iter().map(|p| p.name.as_str()).collect();
        if authored_names != expected_names {
            ok = false;
            entries.push(violated_entry(
                "declaration:ports",
                InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                "ports",
                format!(
                    "authored ports {authored_names:?} do not match schematic ports \
                     {expected_names:?} in names, count, and order"
                ),
            ));
        }

        let expected_by_name: HashMap<&str, &InterfacePort> = expected_ports
            .iter()
            .map(|p| (p.name.as_str(), p))
            .collect();
        for port in &mut authored.ports {
            if let Some(exp) = expected_by_name.get(port.name.as_str()) {
                if port.group.is_empty() {
                    port.group = exp.group.clone();
                } else if port.group != exp.group {
                    ok = false;
                    entries.push(violated_entry(
                        format!("declaration:port_group:{}", port.name),
                        InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                        "port_groups",
                        format!(
                            "authored port `{}` declares group {:?}, but schematic declares {:?}",
                            port.name, port.group, exp.group
                        ),
                    ));
                }
            }
        }

        if authored.port_groups.is_empty() {
            authored.port_groups = expected_groups.to_vec();
        } else {
            let authored_group_tuples = group_members(&authored.port_groups);
            if authored_group_tuples != expected_group_tuples {
                ok = false;
                entries.push(violated_entry(
                    "declaration:port_groups",
                    InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                    "port_groups",
                    format!(
                        "authored port_groups {authored_group_tuples:?} do not match schematic \
                         port_groups {expected_group_tuples:?}"
                    ),
                ));
            }
        }
    }

    ok
}
