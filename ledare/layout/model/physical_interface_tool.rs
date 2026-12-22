// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! CLI tool for physical block interface emission (`emit`) and separate
//! publication gating (`validate`), invoked by `block_layout`'s
//! `LedarePhysicalInterfaceEmit` and `LedarePhysicalInterfaceValidate` actions.
//!
//! `emit` always writes both `<name>_<pdk>_interface_candidate.binpb` and
//! `<name>_<pdk>_interface_report.binpb` (even when a check, region, or
//! declaration fails) so inspection targets never require validation success.
//!
//! `validate` is the separate gating action that publishes
//! `<name>_<pdk>_physical_interface.binpb` and its sibling producer-generated
//! `<name>_<pdk>_interface_identity.binpb` (`ExpectedInterfaceIdentity`) ONLY
//! on success: unconditionally requiring a passing checked report, matching
//! `report.candidate_digest`, matching `report.bindings_digest`, matching
//! `--pdk-descriptor` digest, drawn `Geometry` top cell (refusing
//! `ExternalGds`), matching cell fingerprint, valid producer-supplied child
//! expectations for consumed fields, 1-to-1 `SchematicBindings` coverage of
//! placed non-subcell instances, and matching embedded child cell names and
//! subtree fingerprints.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use buffa::{EnumValue, Message, MessageField};
use cell_box::bbox;
use cell_rust_proto::ledare::cell;
use cell_tree::Tree;
use circuit_rust_proto::ledare::{Device, Module, Package, device, module, port};
use declarations_rust_proto::ledare::procedural::SchematicBindings;
use external_wiring::{ExternalWiringInput, PlacedChildInput, check_external_wiring};
use geometry::{Rect, Transform};
use pdk_rust_proto::ledare::Pdk;
use physical_interface::drawing_bindings::{
    bind_authored_sites_to_drawing_bindings, merge_drawing_bindings_from_dirs,
};
use physical_interface::{
    FORMAT_VERSION, PdkInterfaceRules, PlacedChildInstances, Region, SEMANTICS_VERSION,
    canonical_bytes, clear_unknown_fields_interface, expected_identity_of, interface_digest,
    normalize, placed_child_instances, project_external_gds, proto_rect,
    resolve_port_connect_requirements, sha256_hex, tree_fingerprints, validate_child_interface,
    validate_drawing_bindings, validate_for_publication, validate_pdk_descriptor_rules,
    validate_structure,
};
use physical_interface_rust_proto::ledare::{
    Axis, ChildInterfaceDigest, DrawingBindings, ExpectedInterfaceIdentity, InterfaceCheckEntry,
    InterfaceCheckEntryKind, InterfaceCheckStatus, InterfaceDiagnostic, InterfaceIdentity,
    InterfacePort, InterfaceReport, MeasuredWitness, PhysicalInterface, PortGroup, Requirement,
    Site, guarantee, requirement, requirement_origin,
};
use sha2::{Digest, Sha256};

#[cfg(test)]
#[path = "physical_interface_tool_tests.rs"]
mod tests;

struct ChildInput {
    field: String,
    target_label: String,
    cells_path: String,
    interface_path: String,
    expected_identity_path: String,
}

fn parse_child_arg(raw: &str) -> Result<ChildInput, String> {
    // Format: <field>|<cells_path>|<interface_path>|<expected_identity_path>|<target_label>
    // Keeping `target_label` last lets diagnostic target labels contain `|` unambiguously.
    let parts: Vec<&str> = raw.splitn(5, '|').collect();
    if parts.len() != 5 {
        return Err(format!(
            "--child={raw}: expected \
             <field>|<cells>|<interface>|<expected_identity>|<target_label>"
        ));
    }
    if parts.iter().any(|p| p.is_empty()) {
        return Err(format!(
            "--child={raw}: field, cells, interface, expected_identity, and target_label must all \
             be non-empty"
        ));
    }
    Ok(ChildInput {
        field: parts[0].to_string(),
        cells_path: parts[1].to_string(),
        interface_path: parts[2].to_string(),
        expected_identity_path: parts[3].to_string(),
        target_label: parts[4].to_string(),
    })
}

fn read_bytes(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

fn write_bytes(path: &str, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = Path::new(path).parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(path, bytes).map_err(|e| format!("{path}: {e}"))
}

fn find_top_module(package: &Package) -> Result<&Module, String> {
    package
        .modules
        .iter()
        .find(|m| m.name == package.top)
        .ok_or_else(|| format!("circuit package has no top module {:?}", package.top))
}

fn violated_entry(
    key: impl Into<String>,
    kind: InterfaceCheckEntryKind,
    rule: impl Into<String>,
    message: impl Into<String>,
) -> InterfaceCheckEntry {
    InterfaceCheckEntry {
        key: key.into(),
        kind: EnumValue::from(kind),
        status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
        diagnostics: vec![InterfaceDiagnostic {
            message: message.into(),
            rule: rule.into(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn build_ports_and_groups(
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
        let single_unnamed_site = pin_list.len() == 1;
        let mut sites = Vec::with_capacity(pin_list.len());
        for (idx, &(layer, rect)) in pin_list.iter().enumerate() {
            let key = if single_unnamed_site {
                String::new()
            } else {
                format!("pin_{idx}")
            };
            let region = Region::from_rects([rect])
                .map_err(|e| format!("port `{}` pin {idx}: {e}", port.name))?;
            sites.push(Site {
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
            single_unnamed_site,
            sites,
            ..Default::default()
        });
    }

    Ok((port_groups, ports))
}

enum AuthoredInput {
    Absent,
    Decoded(Box<PhysicalInterface>),
    Undecodable { raw_bytes: Vec<u8>, error: String },
}

fn clear_unknown_fields_bindings(bindings: &mut SchematicBindings) {
    bindings.__buffa_unknown_fields.clear();
    for port in &mut bindings.ports {
        port.__buffa_unknown_fields.clear();
    }
    for inst in &mut bindings.instances {
        inst.__buffa_unknown_fields.clear();
        for open in &mut inst.open_pins {
            open.__buffa_unknown_fields.clear();
        }
    }
}

fn canonical_bindings_bytes(bindings: &SchematicBindings) -> Vec<u8> {
    let mut clean = bindings.clone();
    clear_unknown_fields_bindings(&mut clean);
    clean.encode_to_vec()
}

/// Computes `declarations_digest` over canonical `SchematicBindings` (unknown
/// fields stripped) and authored `PhysicalInterface` declarations.
///
/// For decoded authored declarations, strips unknown fields, clears `identity`,
/// defaults `0` versions to `FORMAT_VERSION` / `SEMANTICS_VERSION` (preserving
/// explicit non-zero versions), and normalizes regions before hashing under
/// domain tag `b"norm"` so equivalent region subdivisions keep identical
/// `declarations_digest` values. Falls back to `b"raw_invalid"` when
/// normalization fails and `b"raw_undecodable"` over raw authored bytes when
/// protobuf decoding fails, so `emit` always writes inspectable artifacts.
fn compute_declarations_digest(
    canonical_bindings: Option<&[u8]>,
    authored: &AuthoredInput,
) -> String {
    let mut hasher = Sha256::new();
    if let Some(bytes) = canonical_bindings {
        hasher.update([1u8]);
        hasher.update((bytes.len() as u64).to_le_bytes());
        hasher.update(bytes);
    } else {
        hasher.update([0u8]);
    }
    match authored {
        AuthoredInput::Absent => {
            hasher.update(0u64.to_le_bytes());
        }
        AuthoredInput::Decoded(authored_iface) => {
            let mut decl_only = (**authored_iface).clone();
            clear_unknown_fields_interface(&mut decl_only);
            decl_only.identity = MessageField::none();
            if decl_only.format_version == 0 {
                decl_only.format_version = FORMAT_VERSION;
            }
            if decl_only.semantics_version == 0 {
                decl_only.semantics_version = SEMANTICS_VERSION;
            }
            let (tag, bytes): (&[u8], Vec<u8>) = match normalize(&decl_only) {
                Ok(norm) => (b"norm", norm.encode_to_vec()),
                Err(_) => (b"raw_invalid", decl_only.encode_to_vec()),
            };
            hasher.update((tag.len() as u64).to_le_bytes());
            hasher.update(tag);
            hasher.update((bytes.len() as u64).to_le_bytes());
            hasher.update(&bytes);
        }
        AuthoredInput::Undecodable { raw_bytes, .. } => {
            let tag: &[u8] = b"raw_undecodable";
            hasher.update((tag.len() as u64).to_le_bytes());
            hasher.update(tag);
            hasher.update((raw_bytes.len() as u64).to_le_bytes());
            hasher.update(raw_bytes);
        }
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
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
/// `no_connect`, and `open_pins`) against the resolved circuit top module.
fn check_bindings_match_circuit(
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
            for open in &ib.open_pins {
                if !seen_open.insert(open.pin.as_str()) {
                    ok = false;
                    entries.push(violated_entry(
                        format!("bindings:open_pins:{}:{}", ib.name, open.pin),
                        InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                        "bindings",
                        format!(
                            "SchematicBindings lists duplicate open pin `{}` on instance `{}`",
                            open.pin, ib.name
                        ),
                    ));
                    continue;
                }
                match inst_conns.get(&(ib.name.as_str(), open.pin.as_str())) {
                    None => {
                        ok = false;
                        entries.push(violated_entry(
                            format!("bindings:open_pins:{}:{}", ib.name, open.pin),
                            InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                            "bindings",
                            format!(
                                "SchematicBindings declares open pin `{}` (net `{}`) on instance \
                                 `{}`, which has no such pin connection in circuit top module `{}`",
                                open.pin, open.net, ib.name, top_module.name
                            ),
                        ));
                    }
                    Some(&actual_net) => {
                        if actual_net != open.net {
                            ok = false;
                            entries.push(violated_entry(
                                format!("bindings:open_pins:{}:{}", ib.name, open.pin),
                                InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                                "bindings",
                                format!(
                                    "SchematicBindings declares open pin `{}` on instance `{}` on \
                                     net `{}`, but circuit connects it to `{actual_net}`",
                                    open.pin, ib.name, open.net
                                ),
                            ));
                        } else if port_names.contains(open.net.as_str()) {
                            ok = false;
                            entries.push(violated_entry(
                                format!("bindings:open_pins:{}:{}", ib.name, open.pin),
                                InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                                "bindings",
                                format!(
                                    "SchematicBindings declares open pin `{}` on instance `{}` on \
                                     net `{}`, which is a port of circuit top module `{}`",
                                    open.pin, ib.name, open.net, top_module.name
                                ),
                            ));
                        } else if net_pin_count.get(open.net.as_str()).copied().unwrap_or(0) != 1 {
                            ok = false;
                            entries.push(violated_entry(
                                format!("bindings:open_pins:{}:{}", ib.name, open.pin),
                                InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                                "bindings",
                                format!(
                                    "SchematicBindings declares open pin `{}` on instance `{}` on \
                                     shared net `{}` (expected a dedicated net)",
                                    open.pin, ib.name, open.net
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

/// Refuses inferring synthetic site keys (`pin_0`, `pin_1`, ...) from raw cell
/// pin record order on checked ports with multiple pin records; checked
/// multi-record ports must declare explicit authored site identities.
fn check_no_inferred_multi_pin_ports(
    expected_ports: &[InterfacePort],
    entries: &mut Vec<InterfaceCheckEntry>,
) -> bool {
    let mut ok = true;
    for port in expected_ports {
        if !port.single_unnamed_site && port.sites.len() > 1 {
            ok = false;
            let mut entry = violated_entry(
                format!("declaration:multi_pin_sites:{}", port.name),
                InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                "site_identity",
                format!(
                    "checked port `{}` has {} pin records in the drawn cell and must declare \
                     explicit authored site identities rather than inferring names from pin order",
                    port.name,
                    port.sites.len()
                ),
            );
            entry.port = port.name.clone();
            entries.push(entry);
        }
    }
    ok
}

/// Cross-checks authored `outline`, `ports`, and `port_groups` against the
/// actual drawn cell bounds (`bbox(&tree)`) and the resolved schematic
/// (`Package` + `SchematicBindings`), populating omitted defaults without ever
/// silently trusting mismatched authored values.
fn check_and_fill_authored_boundary(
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
    let expected_group_tuples: Vec<(&str, Vec<&str>)> = expected_groups
        .iter()
        .map(|g| {
            (
                g.name.as_str(),
                g.ports.iter().map(String::as_str).collect(),
            )
        })
        .collect();

    if authored.ports.is_empty() {
        if !check_no_inferred_multi_pin_ports(expected_ports, entries) {
            ok = false;
        }
        authored.ports = expected_ports.to_vec();
        if authored.port_groups.is_empty() {
            authored.port_groups = expected_groups.to_vec();
        } else {
            let authored_group_tuples: Vec<(&str, Vec<&str>)> = authored
                .port_groups
                .iter()
                .map(|g| {
                    (
                        g.name.as_str(),
                        g.ports.iter().map(String::as_str).collect(),
                    )
                })
                .collect();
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
            let authored_group_tuples: Vec<(&str, Vec<&str>)> = authored
                .port_groups
                .iter()
                .map(|g| {
                    (
                        g.name.as_str(),
                        g.ports.iter().map(String::as_str).collect(),
                    )
                })
                .collect();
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

fn edge_key(side: EnumValue<port::Edge>) -> String {
    match side.as_known() {
        Some(port::Edge::TOP) => "top".to_string(),
        Some(port::Edge::BOTTOM) => "bottom".to_string(),
        Some(port::Edge::LEFT) => "left".to_string(),
        Some(port::Edge::RIGHT) => "right".to_string(),
        _ => format!("edge_{}", side.to_i32()),
    }
}

fn transform_axis(axis: EnumValue<Axis>, tf: &Transform) -> EnumValue<Axis> {
    let swaps = matches!(tf.rotation, 90 | 270);
    match axis.as_known() {
        Some(Axis::AXIS_HORIZONTAL) if swaps => EnumValue::from(Axis::AXIS_VERTICAL),
        Some(Axis::AXIS_VERTICAL) if swaps => EnumValue::from(Axis::AXIS_HORIZONTAL),
        _ => axis,
    }
}

fn check_local_guarantees(
    iface: &PhysicalInterface,
    tree: &Tree,
    bounds: Rect,
    support_by_site: &HashMap<(String, String), Region>,
    pdk_rules: &PdkInterfaceRules,
    entries: &mut Vec<InterfaceCheckEntry>,
) -> bool {
    let mut all_ok = true;
    let geometry = tree.geometry(0);
    let landmark_map: HashMap<&str, (i32, i64)> = iface
        .landmarks
        .iter()
        .map(|l| (l.name.as_str(), (l.axis.to_i32(), l.coordinate_quarter_nm)))
        .collect();

    let drawn_abut: BTreeSet<i32> = geometry.abutting.iter().map(|e| e.to_i32()).collect();
    let published_abut: BTreeSet<i32> = iface
        .guarantees
        .iter()
        .filter_map(|g| match &g.kind {
            Some(guarantee::Kind::Abutment(abut)) => Some(abut.edges.iter().map(|e| e.to_i32())),
            _ => None,
        })
        .flatten()
        .collect();
    let edge_label = |code: i32| -> String {
        match EnumValue::<port::Edge>::from(code).as_known() {
            Some(port::Edge::TOP) => "\"top\"".to_string(),
            Some(port::Edge::BOTTOM) => "\"bottom\"".to_string(),
            Some(port::Edge::LEFT) => "\"left\"".to_string(),
            Some(port::Edge::RIGHT) => "\"right\"".to_string(),
            _ => format!("{code}"),
        }
    };
    let mut saw_abut_guarantee = false;

    for (idx, g) in iface.guarantees.iter().enumerate() {
        match &g.kind {
            Some(guarantee::Kind::Abutment(abut)) => {
                saw_abut_guarantee = true;
                let missing: Vec<String> = abut
                    .edges
                    .iter()
                    .map(|e| e.to_i32())
                    .filter(|e| !drawn_abut.contains(e))
                    .map(edge_label)
                    .collect();
                let extra: Vec<String> = drawn_abut
                    .iter()
                    .copied()
                    .filter(|e| !published_abut.contains(e))
                    .map(edge_label)
                    .collect();
                let passed = missing.is_empty() && extra.is_empty();
                if !passed {
                    all_ok = false;
                }
                let mut diags = Vec::new();
                if !missing.is_empty() {
                    diags.push(InterfaceDiagnostic {
                        message: format!(
                            "declared abutting edges [{}] are not present on drawn cell's \
                             Geometry.abutting",
                            missing.join(", ")
                        ),
                        rule: "abutment".to_string(),
                        ..Default::default()
                    });
                }
                if !extra.is_empty() {
                    diags.push(InterfaceDiagnostic {
                        message: format!(
                            "drawn cell's Geometry.abutting includes undeclared sides [{}] not \
                             published by `abut(...)` in `guarantees`",
                            extra.join(", ")
                        ),
                        rule: "abutment".to_string(),
                        ..Default::default()
                    });
                }
                entries.push(InterfaceCheckEntry {
                    key: format!("guarantee:abutment:{idx}"),
                    kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_GUARANTEE),
                    status: EnumValue::from(if passed {
                        InterfaceCheckStatus::INTERFACE_CHECK_STATUS_PASSED
                    } else {
                        InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED
                    }),
                    diagnostics: diags,
                    ..Default::default()
                });
            }
            Some(guarantee::Kind::PublishedPosition(pos)) => {
                let actual = landmark_map.get(pos.landmark.as_str()).copied();
                let requested_qnm_wide = i128::from(pos.coordinate_nm) * 4;
                let passed = actual.is_some_and(|(ax, qnm)| {
                    ax == pos.axis.to_i32() && i128::from(qnm) == requested_qnm_wide
                });
                if !passed {
                    all_ok = false;
                }
                entries.push(InterfaceCheckEntry {
                    key: format!("guarantee:line_at:{}", pos.landmark),
                    kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_GUARANTEE),
                    status: EnumValue::from(if passed {
                        InterfaceCheckStatus::INTERFACE_CHECK_STATUS_PASSED
                    } else {
                        InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED
                    }),
                    witnesses: vec![MeasuredWitness {
                        label: pos.landmark.clone(),
                        unit: "quarter_nm".to_string(),
                        actual: actual.map(|(_, q)| q).unwrap_or(0),
                        requested: pos.coordinate_nm.checked_mul(4).unwrap_or(0),
                        detail: format!("requested {} nm", pos.coordinate_nm),
                        ..Default::default()
                    }],
                    diagnostics: if passed {
                        vec![]
                    } else {
                        vec![InterfaceDiagnostic {
                            message: format!(
                                "published position on landmark `{}` mismatch: actual {:?} vs \
                                 requested {} quarter-nm",
                                pos.landmark,
                                actual.map(|(_, q)| q),
                                requested_qnm_wide
                            ),
                            rule: "line_at".to_string(),
                            ..Default::default()
                        }]
                    },
                    ..Default::default()
                });
            }
            Some(guarantee::Kind::MatingOffer(offer)) => {
                let found_site = iface
                    .ports
                    .iter()
                    .find(|p| p.name == offer.port)
                    .and_then(|p| p.sites.iter().find(|s| s.key == offer.site_key));
                let mut failure_reason: Option<String> = None;
                let passed = match found_site {
                    None => false,
                    Some(s) => match s.designated.as_option() {
                        None => false,
                        Some(d) => {
                            let end_matches = d.mating_ends.iter().any(|end| {
                                end.side == offer.side && (!offer.continuable || end.continuable)
                            });
                            let reaches_outline = match offer.side.as_known() {
                                Some(port::Edge::LEFT) => {
                                    d.orientation.as_known() == Some(Axis::AXIS_HORIZONTAL)
                                        && d.x0 == bounds.x0
                                }
                                Some(port::Edge::RIGHT) => {
                                    d.orientation.as_known() == Some(Axis::AXIS_HORIZONTAL)
                                        && d.x1 == bounds.x1
                                }
                                Some(port::Edge::BOTTOM) => {
                                    d.orientation.as_known() == Some(Axis::AXIS_VERTICAL)
                                        && d.y0 == bounds.y0
                                }
                                Some(port::Edge::TOP) => {
                                    d.orientation.as_known() == Some(Axis::AXIS_VERTICAL)
                                        && d.y1 == bounds.y1
                                }
                                _ => false,
                            };
                            let within_bounds = d.x0 < d.x1
                                && d.y0 < d.y1
                                && d.x0 >= bounds.x0
                                && d.x1 <= bounds.x1
                                && d.y0 >= bounds.y0
                                && d.y1 <= bounds.y1;
                            let metal_supported = within_bounds
                                && support_by_site
                                    .get(&(offer.port.clone(), offer.site_key.clone()))
                                    .is_some_and(|support| {
                                        support.contains_rect(&Rect::new(d.x0, d.y0, d.x1, d.y1))
                                    });
                            let mut ok =
                                end_matches && reaches_outline && within_bounds && metal_supported;
                            if ok && offer.continuable {
                                let (across, depth) = match d.orientation.as_known() {
                                    Some(Axis::AXIS_HORIZONTAL) => (
                                        i128::from(d.y1) - i128::from(d.y0),
                                        i128::from(d.x1) - i128::from(d.x0),
                                    ),
                                    Some(Axis::AXIS_VERTICAL) => (
                                        i128::from(d.x1) - i128::from(d.x0),
                                        i128::from(d.y1) - i128::from(d.y0),
                                    ),
                                    _ => (0, 0),
                                };
                                let grid = i128::from(pdk_rules.grid_nm);
                                if 2 * depth < across {
                                    ok = false;
                                    failure_reason = Some(format!(
                                        "continuable offer on port `{}` site `{}` (layer {:?}) \
                                         strip is {across} nm wide but only {depth} nm deep; \
                                         continuation anchoring requires full-width depth of at \
                                         least half its width",
                                        offer.port, offer.site_key, s.layer
                                    ));
                                } else if grid > 0
                                    && (i128::from(d.x0) % grid != 0
                                        || i128::from(d.x1) % grid != 0
                                        || i128::from(d.y0) % grid != 0
                                        || i128::from(d.y1) % grid != 0)
                                {
                                    ok = false;
                                    failure_reason = Some(format!(
                                        "continuable offer on port `{}` site `{}` (layer {:?}) \
                                         has off-grid strip bounds [{}, {}, {}, {}] on a {grid} nm \
                                         grid",
                                        offer.port, offer.site_key, s.layer, d.x0, d.y0, d.x1, d.y1
                                    ));
                                } else if grid > 0 && across % (2 * grid) != 0 {
                                    ok = false;
                                    failure_reason = Some(format!(
                                        "continuable offer on port `{}` site `{}` (layer {:?}) \
                                         strip is {across} nm wide on a {grid} nm grid (an odd \
                                         number of grid steps across); continuation centre \
                                         placement requires an even number of grid steps",
                                        offer.port, offer.site_key, s.layer
                                    ));
                                } else if let Some(&min_w) =
                                    pdk_rules.layer_min_widths.get(&s.layer)
                                    && across < i128::from(min_w)
                                {
                                    ok = false;
                                    failure_reason = Some(format!(
                                        "continuable offer on port `{}` site `{}` (layer {:?}) \
                                         strip is {across} nm wide, narrower than {layer} minimum \
                                         width {min_w} nm",
                                        offer.port,
                                        offer.site_key,
                                        s.layer,
                                        layer = s.layer
                                    ));
                                }
                            }
                            ok
                        }
                    },
                };
                if !passed {
                    all_ok = false;
                }
                entries.push(InterfaceCheckEntry {
                    key: format!(
                        "guarantee:mating_offer:{}:{}:{}",
                        offer.port,
                        offer.site_key,
                        edge_key(offer.side)
                    ),
                    kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_GUARANTEE),
                    status: EnumValue::from(if passed {
                        InterfaceCheckStatus::INTERFACE_CHECK_STATUS_PASSED
                    } else {
                        InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED
                    }),
                    port: offer.port.clone(),
                    site_key: offer.site_key.clone(),
                    diagnostics: if passed {
                        vec![]
                    } else {
                        vec![InterfaceDiagnostic {
                            message: failure_reason.unwrap_or_else(|| {
                                format!(
                                    "mating offer on `{}` site `{}` is not backed by drawn \
                                     same-net metal on a matching designated conductor end \
                                     reaching cell outline {bounds}",
                                    offer.port, offer.site_key
                                )
                            }),
                            rule: "mating_offer".to_string(),
                            ..Default::default()
                        }]
                    },
                    ..Default::default()
                });
            }
            None => {
                all_ok = false;
            }
        }
    }
    if !saw_abut_guarantee && !drawn_abut.is_empty() {
        let extra: Vec<String> = drawn_abut.iter().copied().map(edge_label).collect();
        all_ok = false;
        entries.push(InterfaceCheckEntry {
            key: "guarantee:abutment:drawn_mismatch".to_string(),
            kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_GUARANTEE),
            status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
            diagnostics: vec![InterfaceDiagnostic {
                message: format!(
                    "drawn cell's Geometry.abutting declares sides [{}], but no `abut(...)` \
                     guarantee is published in `guarantees`",
                    extra.join(", ")
                ),
                rule: "abutment".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        });
    }
    all_ok
}

/// Validated direct-child metadata retained after checking a child input
/// against its drawn library, producer expectation, and active PDK rules.
struct ValidatedChild {
    top_cell: String,
    cell_fingerprint: String,
    interface: PhysicalInterface,
}

/// Validates one direct child against its drawn library, producer-supplied
/// `ExpectedInterfaceIdentity` file, selected `target_label`, `pdk`, and the
/// parent's current `pdk_rules_digest`. Never self-derives expectations.
///
/// Returns `(top_cell, actual_interface_digest, expected_cell_fingerprint,
/// child_interface)`, all already verified against the child's drawn `Tree` and
/// producer expectation.
fn validate_checked_child(
    child: &ChildInput,
    pdk: &str,
    pdk_rules_digest: &str,
) -> Result<(String, String, String, PhysicalInterface), String> {
    let c_cells = read_bytes(&child.cells_path)?;
    let c_tree = Tree::read(c_cells).map_err(|e| format!("{}: {e}", child.cells_path))?;
    let c_iface_bytes = read_bytes(&child.interface_path)?;
    let c_iface = build_decode::decode::<PhysicalInterface>(&c_iface_bytes)
        .map_err(|e| format!("{}: {e}", child.interface_path))?;
    let c_expected_bytes = read_bytes(&child.expected_identity_path)?;
    let expected = build_decode::decode::<ExpectedInterfaceIdentity>(&c_expected_bytes)
        .map_err(|e| format!("{}: {e}", child.expected_identity_path))?;

    if expected.target_label != child.target_label {
        return Err(format!(
            "child `{}` producer expectation target_label {:?} does not match selected target {:?}",
            child.field, expected.target_label, child.target_label
        ));
    }
    if expected.pdk != pdk {
        return Err(format!(
            "child `{}` producer expectation pdk {:?} does not match parent pdk {:?}",
            child.field, expected.pdk, pdk
        ));
    }
    validate_child_interface(&c_iface, &c_tree, &expected, Some(pdk_rules_digest))
        .map_err(|e| format!("child `{}`: {e}", child.field))?;

    let actual_digest = interface_digest(&c_iface);
    Ok((
        expected.top_cell,
        actual_digest,
        expected.cell_fingerprint,
        c_iface,
    ))
}

/// One site-level or requirement-origin violation `(entry_key, port, site_key, message)`.
type SiteViolation = (String, String, String, String);

/// Result of verifying drawn same-net, same-layer metal coverage for every site.
struct SiteMetalCoverage {
    violations: Vec<SiteViolation>,
    support_by_site: HashMap<(String, String), Region>,
}

/// Verifies that every site layer is a metal layer declared by the active PDK
/// descriptor and that every `SiteOrigin` and child `RequirementOrigin`
/// references a real placed direct-child instance, port, and (for sites) site
/// key on that validated child's `PhysicalInterface`, and (when circuit
/// instance connections are available) matches the destination parent port net.
fn validate_site_and_origin_references(
    iface: &PhysicalInterface,
    valid_metals: &BTreeSet<&str>,
    placed_scan: &PlacedChildInstances,
    bound_field_by_inst: &BTreeMap<&str, &str>,
    validated_children: &HashMap<&str, ValidatedChild>,
    inst_connections: Option<&HashMap<(&str, &str), &str>>,
) -> Vec<SiteViolation> {
    let mut violations = Vec::new();
    for port in &iface.ports {
        for site in &port.sites {
            if !valid_metals.contains(site.layer.as_str()) {
                violations.push((
                    format!("site:layer:{}:{}", port.name, site.key),
                    port.name.clone(),
                    site.key.clone(),
                    format!(
                        "site `{}` on port `{}` names layer {:?}, which is not a routing metal \
                         layer declared by the PDK descriptor ({:?})",
                        site.key, port.name, site.layer, valid_metals
                    ),
                ));
            }
            let parent_region = site
                .region
                .as_option()
                .and_then(|r| Region::from_proto_normalized(r).ok());
            for origin in &site.origins {
                let Some(&child_field) = bound_field_by_inst.get(origin.instance.as_str()) else {
                    violations.push((
                        format!("site:origin:{}:{}", port.name, site.key),
                        port.name.clone(),
                        site.key.clone(),
                        format!(
                            "site `{}` on port `{}` references origin instance `{}` which is not \
                             a placed direct-child instance",
                            site.key, port.name, origin.instance
                        ),
                    ));
                    continue;
                };
                let Some(validated_child) = validated_children.get(child_field) else {
                    violations.push((
                        format!("site:origin:{}:{}", port.name, site.key),
                        port.name.clone(),
                        site.key.clone(),
                        format!(
                            "site `{}` on port `{}` references origin instance `{}` (child field \
                             `{child_field}`), whose validated child interface is unavailable",
                            site.key, port.name, origin.instance
                        ),
                    ));
                    continue;
                };
                let Some(child_port) = validated_child
                    .interface
                    .ports
                    .iter()
                    .find(|p| p.name == origin.port)
                else {
                    violations.push((
                        format!("site:origin:{}:{}", port.name, site.key),
                        port.name.clone(),
                        site.key.clone(),
                        format!(
                            "site `{}` on port `{}` references unknown child port `{}` on \
                             instance `{}`",
                            site.key, port.name, origin.port, origin.instance
                        ),
                    ));
                    continue;
                };
                let Some(child_site) = child_port.sites.iter().find(|s| s.key == origin.site_key)
                else {
                    violations.push((
                        format!("site:origin:{}:{}", port.name, site.key),
                        port.name.clone(),
                        site.key.clone(),
                        format!(
                            "site `{}` on port `{}` references unknown child site `{}` on `{}.{}`",
                            site.key, port.name, origin.site_key, origin.instance, origin.port
                        ),
                    ));
                    continue;
                };
                if let Some(conns) = inst_connections {
                    match conns
                        .get(&(origin.instance.as_str(), origin.port.as_str()))
                        .copied()
                    {
                        Some(net) if net == port.name => {}
                        Some(net) => {
                            violations.push((
                                format!("site:origin:{}:{}", port.name, site.key),
                                port.name.clone(),
                                site.key.clone(),
                                format!(
                                    "site `{}` on port `{}` references origin `{}.{}`, which the \
                                     circuit connects to net `{net}` instead of `{}`",
                                    site.key, port.name, origin.instance, origin.port, port.name
                                ),
                            ));
                            continue;
                        }
                        None => {
                            violations.push((
                                format!("site:origin:{}:{}", port.name, site.key),
                                port.name.clone(),
                                site.key.clone(),
                                format!(
                                    "site `{}` on port `{}` references origin `{}.{}`, which is \
                                     not connected in the circuit top module",
                                    site.key, port.name, origin.instance, origin.port
                                ),
                            ));
                            continue;
                        }
                    }
                }
                if child_site.layer != site.layer {
                    violations.push((
                        format!("site:origin:{}:{}", port.name, site.key),
                        port.name.clone(),
                        site.key.clone(),
                        format!(
                            "site `{}` on port `{}` (layer {:?}) cites origin `{}.{}` site `{}` \
                             on layer {:?}",
                            site.key,
                            port.name,
                            site.layer,
                            origin.instance,
                            origin.port,
                            origin.site_key,
                            child_site.layer
                        ),
                    ));
                    continue;
                }
                if let (Some(embedded), Some(parent_reg), Some(child_proto)) = (
                    placed_scan.instances.get(origin.instance.as_str()),
                    parent_region.as_ref(),
                    child_site.region.as_option(),
                ) && let Ok(child_reg) = Region::from_proto_normalized(child_proto)
                    && let Ok(transformed) = child_reg.transform(&embedded.transform)
                    && !parent_reg.contains_region(&transformed)
                {
                    violations.push((
                        format!("site:origin:{}:{}", port.name, site.key),
                        port.name.clone(),
                        site.key.clone(),
                        format!(
                            "site `{}` on port `{}` region does not contain transformed origin \
                             `{}.{}` site `{}`",
                            site.key, port.name, origin.instance, origin.port, origin.site_key
                        ),
                    ));
                }
            }
        }
    }
    for req in &iface.requirements {
        if let Some(origin) = req.origin.as_option()
            && let Some(requirement_origin::Source::Child(child)) = &origin.source
        {
            let Some(&child_field) = bound_field_by_inst.get(child.instance.as_str()) else {
                violations.push((
                    format!("requirements:origin:{}", req.port),
                    req.port.clone(),
                    String::new(),
                    format!(
                        "requirement on port `{}` references origin instance `{}` which is not a \
                         placed direct-child instance",
                        req.port, child.instance
                    ),
                ));
                continue;
            };
            let Some(validated_child) = validated_children.get(child_field) else {
                violations.push((
                    format!("requirements:origin:{}", req.port),
                    req.port.clone(),
                    String::new(),
                    format!(
                        "requirement on port `{}` references origin instance `{}` (child field \
                         `{child_field}`), whose validated child interface is unavailable",
                        req.port, child.instance
                    ),
                ));
                continue;
            };
            if !validated_child
                .interface
                .ports
                .iter()
                .any(|p| p.name == child.child_port)
            {
                violations.push((
                    format!("requirements:origin:{}", req.port),
                    req.port.clone(),
                    String::new(),
                    format!(
                        "requirement on port `{}` references unknown child port `{}` on instance \
                         `{}`",
                        req.port, child.child_port, child.instance
                    ),
                ));
                continue;
            }
            if let Some(conns) = inst_connections {
                match conns
                    .get(&(child.instance.as_str(), child.child_port.as_str()))
                    .copied()
                {
                    Some(net) if net == req.port => {}
                    Some(net) => violations.push((
                        format!("requirements:origin:{}", req.port),
                        req.port.clone(),
                        String::new(),
                        format!(
                            "requirement on port `{}` references origin `{}.{}`, which the \
                             circuit connects to net `{net}` instead of `{}`",
                            req.port, child.instance, child.child_port, req.port
                        ),
                    )),
                    None => violations.push((
                        format!("requirements:origin:{}", req.port),
                        req.port.clone(),
                        String::new(),
                        format!(
                            "requirement on port `{}` references origin `{}.{}`, which is not \
                             connected in the circuit top module",
                            req.port, child.instance, child.child_port
                        ),
                    )),
                }
            }
        }
    }
    violations
}

/// Verifies every `WholeForward` requirement on `iface` against actual placed
/// direct-child instances (`bound_field_by_inst`), their validated
/// `PhysicalInterface`s (`validated_children`), and (when circuit connections
/// are available) the parent's netlist connections.
///
/// Returns `(parent_port, message)` violations for any forward targeting an
/// unplaced/nonexistent instance, a missing child port, a child port connected
/// to a different parent net, mismatched `single_unnamed_site`/site keys/per-site
/// `optional_site` flags, or incomplete `fwd.site_keys`.
fn validate_whole_forwards(
    iface: &PhysicalInterface,
    placed_scan: &PlacedChildInstances,
    bound_field_by_inst: &BTreeMap<&str, &str>,
    validated_children: &HashMap<&str, ValidatedChild>,
    inst_connections: Option<&HashMap<(&str, &str), &str>>,
    require_resolved: bool,
) -> Vec<(String, String)> {
    let mut violations = Vec::new();
    let parent_ports: HashMap<&str, &InterfacePort> =
        iface.ports.iter().map(|p| (p.name.as_str(), p)).collect();
    for req in &iface.requirements {
        let Some(requirement::Kind::WholeForward(fwd)) = &req.kind else {
            continue;
        };
        let Some(&child_field) = bound_field_by_inst.get(fwd.instance.as_str()) else {
            violations.push((
                req.port.clone(),
                format!(
                    "whole_forward requirement on port `{}` references instance `{}` which is not \
                     a placed direct-child instance",
                    req.port, fwd.instance
                ),
            ));
            continue;
        };
        let Some(validated_child) = validated_children.get(child_field) else {
            violations.push((
                req.port.clone(),
                format!(
                    "whole_forward requirement on port `{}` references instance `{}` (child field \
                     `{child_field}`), whose validated child interface is unavailable",
                    req.port, fwd.instance
                ),
            ));
            continue;
        };
        let Some(parent_port) = parent_ports.get(req.port.as_str()).copied() else {
            violations.push((
                req.port.clone(),
                format!(
                    "whole_forward requirement references unknown parent port `{}`",
                    req.port
                ),
            ));
            continue;
        };
        let Some(child_port) = validated_child
            .interface
            .ports
            .iter()
            .find(|p| p.name == fwd.child_port)
        else {
            violations.push((
                req.port.clone(),
                format!(
                    "whole_forward requirement on port `{}` references unknown child port `{}` on \
                     instance `{}` (child field `{child_field}`)",
                    req.port, fwd.child_port, fwd.instance
                ),
            ));
            continue;
        };
        if let Some(conns) = inst_connections {
            match conns
                .get(&(fwd.instance.as_str(), fwd.child_port.as_str()))
                .copied()
            {
                Some(net) if net == req.port => {}
                Some(net) => {
                    violations.push((
                        req.port.clone(),
                        format!(
                            "whole_forward requirement on port `{}` forwards `{}.{}`, which the \
                             circuit connects to net `{net}` instead of `{}`",
                            req.port, fwd.instance, fwd.child_port, req.port
                        ),
                    ));
                    continue;
                }
                None => {
                    violations.push((
                        req.port.clone(),
                        format!(
                            "whole_forward requirement on port `{}` forwards `{}.{}`, which is \
                             not connected in the circuit top module",
                            req.port, fwd.instance, fwd.child_port
                        ),
                    ));
                    continue;
                }
            }
        }
        if parent_port.single_unnamed_site != child_port.single_unnamed_site {
            violations.push((
                req.port.clone(),
                format!(
                    "whole_forward requirement on port `{}` has single_unnamed_site={} but child \
                     port `{}` on `{}` has single_unnamed_site={}",
                    req.port,
                    parent_port.single_unnamed_site,
                    fwd.child_port,
                    fwd.instance,
                    child_port.single_unnamed_site
                ),
            ));
            continue;
        }
        let parent_sites: Vec<(&str, bool)> = parent_port
            .sites
            .iter()
            .map(|s| (s.key.as_str(), s.optional_site))
            .collect();
        let child_sites: Vec<(&str, bool)> = child_port
            .sites
            .iter()
            .map(|s| (s.key.as_str(), s.optional_site))
            .collect();
        if parent_sites != child_sites {
            violations.push((
                req.port.clone(),
                format!(
                    "whole_forward requirement on port `{}` sites {:?} do not match child port \
                     `{}` on `{}` in declaration order ({:?})",
                    req.port, parent_sites, fwd.child_port, fwd.instance, child_sites
                ),
            ));
            continue;
        }
        let fwd_key_order: Vec<&str> = fwd.site_keys.iter().map(String::as_str).collect();
        let expected_key_order: Vec<&str> = child_sites.iter().map(|(k, _)| *k).collect();
        if fwd_key_order.is_empty() || fwd_key_order != expected_key_order {
            violations.push((
                req.port.clone(),
                format!(
                    "whole_forward requirement on port `{}` site_keys {:?} do not match child \
                     port `{}` sites in declaration order ({:?})",
                    req.port, fwd.site_keys, fwd.child_port, expected_key_order
                ),
            ));
            continue;
        }
        let Some(embedded) = placed_scan.instances.get(fwd.instance.as_str()) else {
            violations.push((
                req.port.clone(),
                format!(
                    "whole_forward requirement on port `{}` references unplaced instance `{}`",
                    req.port, fwd.instance
                ),
            ));
            continue;
        };
        let child_site_by_key: HashMap<&str, &Site> = child_port
            .sites
            .iter()
            .map(|s| (s.key.as_str(), s))
            .collect();
        for parent_site in &parent_port.sites {
            let Some(&child_site) = child_site_by_key.get(parent_site.key.as_str()) else {
                continue;
            };
            if parent_site.layer != child_site.layer {
                violations.push((
                    req.port.clone(),
                    format!(
                        "whole_forward requirement on port `{}` site `{}` declares layer {:?}, \
                         but forwarded `{}.{}` site `{}` is on layer {:?}",
                        req.port,
                        parent_site.key,
                        parent_site.layer,
                        fwd.instance,
                        fwd.child_port,
                        child_site.key,
                        child_site.layer
                    ),
                ));
                continue;
            }
            let expected_straight =
                transform_axis(child_site.straight_orientation, &embedded.transform);
            if parent_site.straight_orientation != expected_straight {
                violations.push((
                    req.port.clone(),
                    format!(
                        "whole_forward requirement on port `{}` site `{}` straight_orientation \
                         {:?} does not match transformed `{}.{}` straight_orientation {:?}",
                        req.port,
                        parent_site.key,
                        parent_site.straight_orientation,
                        fwd.instance,
                        fwd.child_port,
                        expected_straight
                    ),
                ));
            }
            let Some(parent_proto) = parent_site.region.as_option() else {
                continue;
            };
            let Ok(parent_reg) = Region::from_proto_normalized(parent_proto) else {
                continue;
            };
            let Some(child_proto) = child_site.region.as_option() else {
                continue;
            };
            let Ok(child_reg) = Region::from_proto_normalized(child_proto) else {
                continue;
            };
            let Ok(expected_reg) = child_reg.transform(&embedded.transform) else {
                violations.push((
                    req.port.clone(),
                    format!(
                        "whole_forward requirement on port `{}` site `{}` overflowed transforming \
                         `{}.{}`",
                        req.port, parent_site.key, fwd.instance, fwd.child_port
                    ),
                ));
                continue;
            };
            if parent_reg != expected_reg {
                violations.push((
                    req.port.clone(),
                    format!(
                        "whole_forward requirement on port `{}` site `{}` region does not match \
                         exact transformed `{}.{}` site `{}` region",
                        req.port, parent_site.key, fwd.instance, fwd.child_port, child_site.key
                    ),
                ));
            }
            match (
                child_site.designated.as_option(),
                parent_site.designated.as_option(),
            ) {
                (Some(cd), Some(pd)) => {
                    let expected_orient = transform_axis(cd.orientation, &embedded.transform);
                    let expected_strip = embedded
                        .transform
                        .checked_rect(&Rect::new(cd.x0, cd.y0, cd.x1, cd.y1));
                    let actual_strip = Rect::new(pd.x0, pd.y0, pd.x1, pd.y1);
                    if pd.orientation != expected_orient || expected_strip != Some(actual_strip) {
                        violations.push((
                            req.port.clone(),
                            format!(
                                "whole_forward requirement on port `{}` site `{}` designated \
                                 conductor ({:?}, {actual_strip}) does not match transformed \
                                 `{}.{}` conductor ({expected_orient:?}, {expected_strip:?})",
                                req.port,
                                parent_site.key,
                                pd.orientation,
                                fwd.instance,
                                fwd.child_port
                            ),
                        ));
                    }
                }
                (Some(_), None) => {
                    violations.push((
                        req.port.clone(),
                        format!(
                            "whole_forward requirement on port `{}` site `{}` dropped designated \
                             conductor metadata from `{}.{}`",
                            req.port, parent_site.key, fwd.instance, fwd.child_port
                        ),
                    ));
                }
                (None, Some(pd)) => {
                    let actual_strip = Rect::new(pd.x0, pd.y0, pd.x1, pd.y1);
                    if parent_reg.single_rect() != Some(actual_strip) {
                        violations.push((
                            req.port.clone(),
                            format!(
                                "whole_forward requirement on port `{}` site `{}` declares \
                                 designated conductor {actual_strip} not matching the intact \
                                 forwarded rectangular site of `{}.{}`",
                                req.port, parent_site.key, fwd.instance, fwd.child_port
                            ),
                        ));
                    }
                }
                (None, None) => {}
            }
        }
        let child_reqs: Vec<&Requirement> = validated_child
            .interface
            .requirements
            .iter()
            .filter(|r| r.port == child_port.name)
            .collect();
        let expected_connects = resolve_port_connect_requirements(child_port, &child_reqs);
        if require_resolved && fwd.resolved_connects.is_empty() {
            violations.push((
                req.port.clone(),
                format!(
                    "whole_forward requirement on port `{}` is missing resolved connect choices \
                     inherited from `{}.{}`",
                    req.port, fwd.instance, fwd.child_port
                ),
            ));
        } else if !fwd.resolved_connects.is_empty() && fwd.resolved_connects != expected_connects {
            violations.push((
                req.port.clone(),
                format!(
                    "whole_forward requirement on port `{}` resolved connect choices do not match \
                     `{}.{}`",
                    req.port, fwd.instance, fwd.child_port
                ),
            ));
        }
    }
    violations
}

/// Populates `WholeForwardRequirement.resolved_connects` on `iface` from each
/// forwarded direct child's validated `PhysicalInterface` so published
/// interfaces preserve `any_of` / `all_of` choices across forwarding chains.
fn resolve_whole_forward_connects(
    iface: &mut PhysicalInterface,
    bound_field_by_inst: &BTreeMap<&str, &str>,
    validated_children: &HashMap<&str, ValidatedChild>,
) {
    for req in &mut iface.requirements {
        let Some(requirement::Kind::WholeForward(fwd)) = &mut req.kind else {
            continue;
        };
        let Some(&child_field) = bound_field_by_inst.get(fwd.instance.as_str()) else {
            continue;
        };
        let Some(validated_child) = validated_children.get(child_field) else {
            continue;
        };
        let Some(child_port) = validated_child
            .interface
            .ports
            .iter()
            .find(|p| p.name == fwd.child_port)
        else {
            continue;
        };
        let child_reqs: Vec<&Requirement> = validated_child
            .interface
            .requirements
            .iter()
            .filter(|r| r.port == child_port.name)
            .collect();
        fwd.resolved_connects = resolve_port_connect_requirements(child_port, &child_reqs);
    }
}

/// Verifies that every declared site's region is covered by actual same-net,
/// same-layer drawn metal in `tree` (cell `0` and any private `subcell == true`
/// subcells, plus validated direct-child sites referenced by `WholeForward` or
/// `SiteOrigin` transformed into cell `0`'s frame).
///
/// Returns `(violations, support_by_site)` where `support_by_site` holds the
/// actual same-net, same-layer metal `Region` collected for each `(port, site_key)`.
fn validate_site_metal_coverage(
    iface: &PhysicalInterface,
    tree: &Tree,
    placed_scan: &PlacedChildInstances,
    bound_field_by_inst: &BTreeMap<&str, &str>,
    validated_children: &HashMap<&str, ValidatedChild>,
    inst_connections: Option<&HashMap<(&str, &str), &str>>,
) -> SiteMetalCoverage {
    let mut own_metal_rects: HashMap<(&str, &str), Vec<Rect>> = HashMap::new();
    let identity = Transform {
        x: 0,
        y: 0,
        rotation: 0,
        mirror: false,
    };
    let mut stack: Vec<(usize, Transform)> = vec![(0, identity)];
    while let Some((cell_idx, cur_tf)) = stack.pop() {
        let Some(cell::Body::Geometry(geom)) = &tree.message(cell_idx).body else {
            continue;
        };
        for (shape, rect) in geom.shapes.iter().zip(&tree.cells()[cell_idx].rects) {
            if shape.net.is_empty() || shape.layer.is_empty() {
                continue;
            }
            if let Some(moved) = cur_tf.checked_rect(rect) {
                own_metal_rects
                    .entry((shape.net.as_str(), shape.layer.as_str()))
                    .or_default()
                    .push(moved);
            }
        }
        for inst in &tree.cells()[cell_idx].instances {
            let is_subcell = matches!(
                &tree.message(inst.cell).body,
                Some(cell::Body::Geometry(cg)) if cg.subcell
            );
            if is_subcell && let Some(next_tf) = inst.transform.checked_then(&cur_tf) {
                stack.push((inst.cell, next_tf));
            }
        }
    }

    let mut whole_forward_by_port: HashMap<&str, (&str, &str)> = HashMap::new();
    for req in &iface.requirements {
        if let Some(requirement::Kind::WholeForward(fwd)) = &req.kind {
            whole_forward_by_port.insert(
                req.port.as_str(),
                (fwd.instance.as_str(), fwd.child_port.as_str()),
            );
        }
    }

    let add_child_site_rects = |inst_name: &str,
                                child_port_name: &str,
                                child_site_key: &str,
                                expected_parent_net: &str,
                                expected_layer: &str,
                                out: &mut Vec<Rect>| {
        if let Some(conns) = inst_connections
            && conns.get(&(inst_name, child_port_name)).copied() != Some(expected_parent_net)
        {
            return;
        }
        let Some(embedded) = placed_scan.instances.get(inst_name) else {
            return;
        };
        let Some(&child_field) = bound_field_by_inst.get(inst_name) else {
            return;
        };
        let Some(validated_child) = validated_children.get(child_field) else {
            return;
        };
        let Some(child_port) = validated_child
            .interface
            .ports
            .iter()
            .find(|p| p.name == child_port_name)
        else {
            return;
        };
        let Some(child_site) = child_port
            .sites
            .iter()
            .find(|s| s.key == child_site_key && s.layer == expected_layer)
        else {
            return;
        };
        let Some(proto_region) = child_site.region.as_option() else {
            return;
        };
        let Ok(child_region) = Region::from_proto_normalized(proto_region) else {
            return;
        };
        if let Ok(transformed) = child_region.transform(&embedded.transform) {
            out.extend(transformed.rects());
        }
    };

    let mut violations = Vec::new();
    let mut support_by_site: HashMap<(String, String), Region> = HashMap::new();
    for port in &iface.ports {
        for site in &port.sites {
            let Some(proto_region) = site.region.as_option() else {
                continue;
            };
            let Ok(site_region) = Region::from_proto_normalized(proto_region) else {
                continue;
            };
            if site_region.is_empty() {
                continue;
            }
            let mut support_rects: Vec<Rect> = own_metal_rects
                .get(&(port.name.as_str(), site.layer.as_str()))
                .cloned()
                .unwrap_or_default();
            if let Some(&(fwd_inst, fwd_port)) = whole_forward_by_port.get(port.name.as_str()) {
                add_child_site_rects(
                    fwd_inst,
                    fwd_port,
                    site.key.as_str(),
                    port.name.as_str(),
                    site.layer.as_str(),
                    &mut support_rects,
                );
            }
            for origin in &site.origins {
                add_child_site_rects(
                    origin.instance.as_str(),
                    origin.port.as_str(),
                    origin.site_key.as_str(),
                    port.name.as_str(),
                    site.layer.as_str(),
                    &mut support_rects,
                );
            }
            let support_region = if support_rects.is_empty() {
                Region::empty()
            } else {
                Region::from_rects(support_rects).unwrap_or_else(|_| Region::empty())
            };
            if !support_region.contains_region(&site_region) {
                violations.push((
                    format!("site:support:{}:{}", port.name, site.key),
                    port.name.clone(),
                    site.key.clone(),
                    format!(
                        "site `{}` on port `{}` (layer {:?}) is not covered by drawn same-net \
                         metal on that layer",
                        site.key, port.name, site.layer
                    ),
                ));
            }
            support_by_site.insert((port.name.clone(), site.key.clone()), support_region);
        }
    }
    SiteMetalCoverage {
        violations,
        support_by_site,
    }
}

fn run_emit(args: &[String]) -> Result<(), String> {
    let mut flags: BTreeMap<String, String> = BTreeMap::new();
    let mut children_raw: Vec<ChildInput> = Vec::new();
    let mut checked_flag = false;
    let mut derive_outline = false;

    for arg in args {
        if arg == "--checked" {
            checked_flag = true;
            continue;
        }
        if arg == "--derive-outline" {
            derive_outline = true;
            continue;
        }
        let Some((flag, value)) = arg.split_once('=') else {
            return Err(format!("{arg}: expected --flag=value"));
        };
        if flag == "--child" {
            children_raw.push(parse_child_arg(value)?);
            continue;
        }
        match flag {
            "--cells"
            | "--circuit"
            | "--pdk-descriptor"
            | "--target-label"
            | "--pdk"
            | "--bindings"
            | "--drawing-bindings"
            | "--bound-drawing-bindings"
            | "--authored-interface"
            | "--candidate"
            | "--report" => {
                if flags.insert(flag.to_string(), value.to_string()).is_some() {
                    return Err(format!("{flag} given twice"));
                }
            }
            _ => return Err(format!("unknown flag {flag} for emit")),
        }
    }

    let req = |name: &str| -> Result<&str, String> {
        flags
            .get(name)
            .map(String::as_str)
            .ok_or_else(|| format!("{name} is required"))
    };

    let cells_path = req("--cells")?;
    let circuit_path = req("--circuit")?;
    let pdk_desc_path = req("--pdk-descriptor")?;
    let target_label = req("--target-label")?;
    let pdk = req("--pdk")?;
    let candidate_path = req("--candidate")?;
    let report_path = req("--report")?;

    let cells_bytes = read_bytes(cells_path)?;
    let tree = Tree::read(cells_bytes).map_err(|e| format!("{cells_path}: {e}"))?;
    if tree.library().pdk != pdk {
        return Err(format!(
            "{cells_path}: drawn cell library is on PDK {:?}, expected --pdk {:?}",
            tree.library().pdk,
            pdk
        ));
    }
    let circuit_bytes = read_bytes(circuit_path)?;
    let package = build_decode::decode::<Package>(&circuit_bytes)
        .map_err(|e| format!("{circuit_path}: {e}"))?;
    let pdk_desc_bytes = read_bytes(pdk_desc_path)?;
    let pdk_msg = build_decode::decode::<Pdk>(&pdk_desc_bytes)
        .map_err(|e| format!("{pdk_desc_path}: {e}"))?;

    let bindings = match flags.get("--bindings") {
        Some(path) => {
            let bytes = read_bytes(path)?;
            Some(
                build_decode::decode::<SchematicBindings>(&bytes)
                    .map_err(|e| format!("--bindings: {e}"))?,
            )
        }
        None => None,
    };
    let authored = match flags.get("--authored-interface") {
        Some(path) => {
            let bytes = read_bytes(path)?;
            match build_decode::decode::<PhysicalInterface>(&bytes) {
                Ok(mut decoded) => {
                    if derive_outline {
                        decoded.outline = MessageField::none();
                    }
                    AuthoredInput::Decoded(Box::new(decoded))
                }
                Err(e) => AuthoredInput::Undecodable {
                    raw_bytes: bytes,
                    error: format!("{path}: {e}"),
                },
            }
        }
        None => AuthoredInput::Absent,
    };

    let canonical_bindings = bindings.as_ref().map(canonical_bindings_bytes);
    let bindings_digest = canonical_bindings
        .as_deref()
        .map(sha256_hex)
        .unwrap_or_default();
    let pdk_rules = validate_pdk_descriptor_rules(&pdk_desc_bytes, pdk)
        .map_err(|e| format!("{pdk_desc_path}: {e}"))?;
    let pdk_rules_digest = pdk_rules.digest.clone();
    let valid_metals: BTreeSet<&str> = pdk_rules.metals.iter().map(String::as_str).collect();
    let circuit_digest = sha256_hex(&circuit_bytes);
    let declarations_digest = compute_declarations_digest(canonical_bindings.as_deref(), &authored);

    // External GDS top cell always produces an unchecked projection.
    if tree.external(0).is_some() {
        let (mut iface, mut report) =
            project_external_gds(&tree, target_label, pdk).map_err(|e| e.to_string())?;
        if let Some(id) = iface.identity.as_option_mut() {
            id.pdk_rules_digest = pdk_rules_digest.clone();
            id.circuit_digest = circuit_digest.clone();
            id.declarations_digest = declarations_digest.clone();
            id.bindings_digest = bindings_digest.clone();
        }
        if let Some(id) = report.identity.as_option_mut() {
            id.pdk_rules_digest = pdk_rules_digest;
            id.circuit_digest = circuit_digest;
            id.declarations_digest = declarations_digest;
            id.bindings_digest = bindings_digest.clone();
        }
        report.candidate_digest = interface_digest(&iface);
        report.bindings_digest = bindings_digest;
        write_bytes(candidate_path, &iface.encode_to_vec())?;
        write_bytes(report_path, &report.encode_to_vec())?;
        return Ok(());
    }

    let checked_mode = checked_flag || !matches!(authored, AuthoredInput::Absent);

    // Sort children deterministically by field and reject duplicate `--child` flags.
    children_raw.sort_by(|a, b| a.field.cmp(&b.field));
    for pair in children_raw.windows(2) {
        if pair[0].field == pair[1].field {
            return Err(format!("--child gives field `{}` twice", pair[0].field));
        }
    }

    let bounds = bbox(&tree).map_err(|e| e.to_string())?;
    let prints = tree_fingerprints(&tree).map_err(|e| e.to_string())?;
    let cell_fp = prints
        .first()
        .cloned()
        .ok_or_else(|| "tree has no top cell".to_string())?;
    let placed_scan = placed_child_instances(&tree, &prints);
    let top_module = find_top_module(&package)?;
    let (expected_groups, expected_ports) = build_ports_and_groups(top_module, &tree)?;
    let module_instances = match &top_module.body {
        Some(module::Body::Netlist(netlist)) => netlist.instances.as_slice(),
        _ => &[],
    };
    let mut module_inst_by_name: BTreeMap<&str, &str> = BTreeMap::new();
    let mut duplicate_circuit_instances: BTreeSet<&str> = BTreeSet::new();
    let mut inst_connections: HashMap<(&str, &str), &str> = HashMap::new();
    for inst in module_instances {
        if module_inst_by_name
            .insert(inst.name.as_str(), inst.module.as_str())
            .is_some()
        {
            duplicate_circuit_instances.insert(inst.name.as_str());
        }
        for conn in &inst.connections {
            inst_connections.insert((inst.name.as_str(), conn.port.as_str()), conn.net.as_str());
        }
    }

    let mut entries: Vec<InterfaceCheckEntry> = Vec::new();
    let mut bindings_ok = true;
    let mut children_ok = true;
    let mut drawing_bindings_ok = true;

    // Validate optional `--drawing-bindings` sidecar against the drawn cell
    // tree without copying any drawing provenance into `PhysicalInterface`.
    let mut validated_raw_db: Option<DrawingBindings> = None;
    let mut raw_db_bytes_opt: Option<Vec<u8>> = None;
    if let Some(db_path) = flags.get("--drawing-bindings") {
        let db_bytes = read_bytes(db_path)?;
        raw_db_bytes_opt = Some(db_bytes.clone());
        let validation = build_decode::decode::<DrawingBindings>(&db_bytes)
            .map_err(|e| format!("{db_path}: {e}"))
            .and_then(|db| {
                validate_drawing_bindings(&db, &tree)
                    .map(|()| db)
                    .map_err(|e| e.to_string())
            });
        match validation {
            Ok(db) => {
                validated_raw_db = Some(db);
            }
            Err(err) => {
                if checked_mode {
                    drawing_bindings_ok = false;
                    entries.push(violated_entry(
                        "drawing_bindings:validate",
                        InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                        "drawing_bindings",
                        format!("drawing bindings validation failed: {err}"),
                    ));
                } else {
                    return Err(format!("--drawing-bindings: {err}"));
                }
            }
        }
    } else if flags.contains_key("--bound-drawing-bindings") {
        return Err("--bound-drawing-bindings requires --drawing-bindings".to_string());
    }

    // Determine consumed `placed_fields` from placed/bound occurrences FIRST so
    // unused declared children do not fail emission or enter `child_interfaces`.
    let mut bound_field_by_inst: BTreeMap<&str, &str> = BTreeMap::new();
    let mut placed_fields: BTreeSet<&str> = BTreeSet::new();

    if checked_mode {
        if package.top != tree.library().top || top_module.name != tree.library().top {
            bindings_ok = false;
            entries.push(violated_entry(
                "bindings:top_cell",
                InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                "bindings",
                format!(
                    "circuit top module {:?} (package.top {:?}) does not match drawn cell \
                     library top {:?}",
                    top_module.name,
                    package.top,
                    tree.library().top
                ),
            ));
        }

        for dup in &duplicate_circuit_instances {
            bindings_ok = false;
            entries.push(violated_entry(
                format!("circuit:duplicate_instance:{dup}"),
                InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE,
                "child_bindings",
                format!(
                    "circuit top module `{}` declares duplicate instance `{dup}`",
                    top_module.name
                ),
            ));
        }
        for dup in &placed_scan.duplicates {
            children_ok = false;
            entries.push(violated_entry(
                format!("child:duplicate_placed:{dup}"),
                InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE,
                "child_bindings",
                format!(
                    "drawn cell `{}` places duplicate non-subcell instance `{dup}`",
                    tree.library().top
                ),
            ));
        }

        if let Some(b) = bindings.as_ref() {
            if !check_bindings_match_circuit(top_module, &expected_groups, b, &mut entries) {
                bindings_ok = false;
            }
            let mut bound_seen: BTreeSet<&str> = BTreeSet::new();
            for ib in &b.instances {
                if !bound_seen.insert(ib.name.as_str()) {
                    bindings_ok = false;
                    entries.push(violated_entry(
                        format!("bindings:duplicate_instance:{}", ib.name),
                        InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE,
                        "child_bindings",
                        format!("duplicate instance `{}` in SchematicBindings", ib.name),
                    ));
                    continue;
                }
                let in_circuit = module_inst_by_name.contains_key(ib.name.as_str());
                if !in_circuit {
                    bindings_ok = false;
                    entries.push(violated_entry(
                        format!("bindings:phantom_instance:{}", ib.name),
                        InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE,
                        "child_bindings",
                        format!(
                            "SchematicBindings names phantom instance `{}` not present in circuit \
                             top module `{}`",
                            ib.name, top_module.name
                        ),
                    ));
                }
                let in_tree = placed_scan.instances.contains_key(ib.name.as_str());
                if !in_tree {
                    children_ok = false;
                    entries.push(violated_entry(
                        format!("child:unplaced:{}", ib.name),
                        InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE,
                        "child_bindings",
                        format!(
                            "SchematicBindings instance `{}` is not placed as a non-subcell \
                             instance in drawn cell `{}`",
                            ib.name,
                            tree.library().top
                        ),
                    ));
                }
                if ib.child_field.is_empty() {
                    children_ok = false;
                    entries.push(violated_entry(
                        format!("child:instance:{}", ib.name),
                        InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE,
                        "child_bindings",
                        format!(
                            "placed instance `{}` has an empty child_field in SchematicBindings",
                            ib.name
                        ),
                    ));
                    continue;
                }
                if in_circuit || in_tree {
                    bound_field_by_inst.insert(ib.name.as_str(), ib.child_field.as_str());
                    placed_fields.insert(ib.child_field.as_str());
                }
            }
            for inst in module_instances {
                if !bound_seen.contains(inst.name.as_str()) {
                    children_ok = false;
                    entries.push(violated_entry(
                        format!("child:unbound:{}", inst.name),
                        InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE,
                        "child_bindings",
                        format!(
                            "circuit instance `{}` (module `{}`) is missing from \
                             SchematicBindings",
                            inst.name, inst.module
                        ),
                    ));
                }
            }
            for placed_name in placed_scan.instances.keys() {
                if !bound_seen.contains(placed_name.as_str()) {
                    children_ok = false;
                    entries.push(violated_entry(
                        format!("child:unexpected_placed:{placed_name}"),
                        InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE,
                        "child_bindings",
                        format!(
                            "drawn cell `{}` places unexpected non-subcell instance \
                             `{placed_name}` not declared in SchematicBindings",
                            tree.library().top
                        ),
                    ));
                }
            }
        } else if !module_instances.is_empty()
            || !placed_scan.instances.is_empty()
            || !placed_scan.duplicates.is_empty()
        {
            children_ok = false;
            entries.push(violated_entry(
                "child:bindings_missing",
                InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                "child_bindings",
                "checked hierarchical block requires --bindings to verify placed child instances"
                    .to_string(),
            ));
        }
    } else if let Some(b) = bindings.as_ref() {
        for ib in &b.instances {
            if !ib.child_field.is_empty() && placed_scan.instances.contains_key(ib.name.as_str()) {
                placed_fields.insert(ib.child_field.as_str());
            }
        }
    } else if !placed_scan.instances.is_empty() {
        for child in &children_raw {
            placed_fields.insert(child.field.as_str());
        }
    }

    let supplied_fields: BTreeSet<&str> = children_raw.iter().map(|c| c.field.as_str()).collect();
    let consumed_children: Vec<&ChildInput> = children_raw
        .iter()
        .filter(|c| placed_fields.contains(c.field.as_str()))
        .collect();

    let mut child_digests: Vec<ChildInterfaceDigest> = Vec::with_capacity(consumed_children.len());
    let mut validated_children: HashMap<&str, ValidatedChild> = HashMap::new();

    for child in &consumed_children {
        match validate_checked_child(child, pdk, &pdk_rules_digest) {
            Ok((top_cell, actual_digest, expected_cell_fp, child_iface)) => {
                validated_children.insert(
                    child.field.as_str(),
                    ValidatedChild {
                        top_cell,
                        cell_fingerprint: expected_cell_fp,
                        interface: child_iface,
                    },
                );
                if checked_mode {
                    entries.push(InterfaceCheckEntry {
                        key: format!("child:{}", child.field),
                        kind: EnumValue::from(
                            InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE,
                        ),
                        status: EnumValue::from(
                            InterfaceCheckStatus::INTERFACE_CHECK_STATUS_PASSED,
                        ),
                        occurrence_path: child.field.clone(),
                        ..Default::default()
                    });
                }
                child_digests.push(ChildInterfaceDigest {
                    field: child.field.clone(),
                    target_label: child.target_label.clone(),
                    interface_digest: actual_digest,
                    ..Default::default()
                });
            }
            Err(err) => {
                if checked_mode {
                    children_ok = false;
                    entries.push(InterfaceCheckEntry {
                        key: format!("child:{}", child.field),
                        kind: EnumValue::from(
                            InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE,
                        ),
                        status: EnumValue::from(
                            InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED,
                        ),
                        occurrence_path: child.field.clone(),
                        diagnostics: vec![InterfaceDiagnostic {
                            message: err,
                            rule: "child_interface".to_string(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    });
                } else {
                    return Err(err);
                }
            }
        }
    }

    if checked_mode {
        let mut missing_fields_reported: BTreeSet<&str> = BTreeSet::new();
        for (&inst_name, &child_field) in &bound_field_by_inst {
            if !supplied_fields.contains(child_field) {
                children_ok = false;
                if missing_fields_reported.insert(child_field) {
                    entries.push(violated_entry(
                        format!("child:missing:{child_field}"),
                        InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE,
                        "child_bindings",
                        format!(
                            "placed instance `{inst_name}` requires child field `{child_field}`, \
                             which was not supplied as a checked child binding"
                        ),
                    ));
                }
                continue;
            }
            let Some(validated_child) = validated_children.get(child_field) else {
                // Child validation already failed and recorded `child:<field>`.
                continue;
            };
            let expected_top_cell = &validated_child.top_cell;
            let expected_cell_fp = &validated_child.cell_fingerprint;
            if let Some(&expected_mod) = module_inst_by_name.get(inst_name)
                && expected_top_cell != expected_mod
            {
                children_ok = false;
                entries.push(violated_entry(
                    format!("child:module:{inst_name}"),
                    InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE,
                    "child_bindings",
                    format!(
                        "placed instance `{inst_name}` (module `{expected_mod}`) is bound to \
                         child field `{child_field}` whose drawn top cell is `{expected_top_cell}`"
                    ),
                ));
            }
            if let Some(embedded) = placed_scan.instances.get(inst_name) {
                if &embedded.cell_name != expected_top_cell {
                    children_ok = false;
                    entries.push(violated_entry(
                        format!("child:embedded_cell:{inst_name}"),
                        InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE,
                        "child_embedded",
                        format!(
                            "placed instance `{inst_name}` embeds cell `{}` in drawn tree, but \
                             validated child field `{child_field}` expects top cell \
                             `{expected_top_cell}`",
                            embedded.cell_name
                        ),
                    ));
                }
                if &embedded.cell_fingerprint != expected_cell_fp {
                    children_ok = false;
                    entries.push(violated_entry(
                        format!("child:embedded_fingerprint:{inst_name}"),
                        InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE,
                        "child_embedded",
                        format!(
                            "placed instance `{inst_name}` embeds cell `{}` with fingerprint {}, \
                             but validated child field `{child_field}` expects cell_fingerprint \
                             {expected_cell_fp}",
                            embedded.cell_name, embedded.cell_fingerprint
                        ),
                    ));
                }
            }
        }
    }

    let mut open_pins: BTreeSet<(String, String)> = BTreeSet::new();
    if let Some(b) = bindings.as_ref() {
        for ib in &b.instances {
            for open in &ib.open_pins {
                open_pins.insert((ib.name.clone(), open.pin.clone()));
            }
        }
    }

    let identity = InterfaceIdentity {
        target_label: target_label.to_string(),
        pdk: pdk.to_string(),
        pdk_rules_digest,
        circuit_digest,
        top_cell: tree.library().top.clone(),
        cell_fingerprint: cell_fp,
        declarations_digest,
        child_interfaces: child_digests,
        unchecked: !checked_mode,
        bindings_digest: bindings_digest.clone(),
        ..Default::default()
    };

    let (candidate, passed, summary) = match authored {
        AuthoredInput::Decoded(mut authored_iface) => {
            let authored_iface = &mut *authored_iface;
            let mut version_diags: Vec<InterfaceDiagnostic> = Vec::new();
            if authored_iface.format_version == 0 {
                authored_iface.format_version = FORMAT_VERSION;
            } else if authored_iface.format_version != FORMAT_VERSION {
                version_diags.push(InterfaceDiagnostic {
                    message: format!(
                        "unsupported authored physical interface format_version {} (expected \
                         {FORMAT_VERSION})",
                        authored_iface.format_version
                    ),
                    rule: "version".to_string(),
                    ..Default::default()
                });
            }
            if authored_iface.semantics_version == 0 {
                authored_iface.semantics_version = SEMANTICS_VERSION;
            } else if authored_iface.semantics_version != SEMANTICS_VERSION {
                version_diags.push(InterfaceDiagnostic {
                    message: format!(
                        "unsupported authored physical interface semantics_version {} (expected \
                         {SEMANTICS_VERSION})",
                        authored_iface.semantics_version
                    ),
                    rule: "version".to_string(),
                    ..Default::default()
                });
            }
            let version_ok = version_diags.is_empty();
            if !version_ok {
                entries.push(InterfaceCheckEntry {
                    key: "structure:version".to_string(),
                    kind: EnumValue::from(
                        InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                    ),
                    status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
                    diagnostics: version_diags,
                    ..Default::default()
                });
            }

            authored_iface.identity = MessageField::some(identity.clone());

            let boundary_ok = check_and_fill_authored_boundary(
                authored_iface,
                bounds,
                &expected_groups,
                &expected_ports,
                &mut entries,
            );
            let (mut candidate, normalize_ok) = match normalize(authored_iface) {
                Ok(norm) => (norm, true),
                Err(err) => {
                    entries.push(violated_entry(
                        "structure:normalize",
                        InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                        "structure",
                        err.to_string(),
                    ));
                    (authored_iface.clone(), false)
                }
            };
            let structure_ok = if normalize_ok && version_ok {
                match validate_structure(&candidate) {
                    Ok(()) => true,
                    Err(err) => {
                        entries.push(violated_entry(
                            "structure:validate",
                            InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                            "structure",
                            err.to_string(),
                        ));
                        false
                    }
                }
            } else {
                false
            };
            let placed_bound_field_by_inst: BTreeMap<&str, &str> = bound_field_by_inst
                .iter()
                .filter(|&(&inst, _)| placed_scan.instances.contains_key(inst))
                .map(|(&inst, &field)| (inst, field))
                .collect();
            let whole_forward_violations = validate_whole_forwards(
                &candidate,
                &placed_scan,
                &placed_bound_field_by_inst,
                &validated_children,
                Some(&inst_connections),
                false,
            );
            let whole_forwards_ok = whole_forward_violations.is_empty();
            for (port, msg) in whole_forward_violations {
                let mut entry = violated_entry(
                    format!("requirements:whole_forward:{port}"),
                    InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT,
                    "whole_forward",
                    msg,
                );
                entry.port = port;
                entries.push(entry);
            }
            if whole_forwards_ok && structure_ok {
                resolve_whole_forward_connects(
                    &mut candidate,
                    &placed_bound_field_by_inst,
                    &validated_children,
                );
            }
            let ref_violations = validate_site_and_origin_references(
                &candidate,
                &valid_metals,
                &placed_scan,
                &placed_bound_field_by_inst,
                &validated_children,
                Some(&inst_connections),
            );
            let refs_ok = ref_violations.is_empty();
            for (key, port, site_key, msg) in ref_violations {
                let mut entry = violated_entry(
                    key,
                    InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                    "reference",
                    msg,
                );
                entry.port = port;
                entry.site_key = site_key;
                entries.push(entry);
            }
            let SiteMetalCoverage {
                violations: support_violations,
                support_by_site,
            } = validate_site_metal_coverage(
                &candidate,
                &tree,
                &placed_scan,
                &placed_bound_field_by_inst,
                &validated_children,
                Some(&inst_connections),
            );
            let support_ok = support_violations.is_empty();
            for (key, port, site_key, msg) in support_violations {
                let mut entry = violated_entry(
                    key,
                    InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                    "site_metal_support",
                    msg,
                );
                entry.port = port;
                entry.site_key = site_key;
                entries.push(entry);
            }
            let guarantees_ok = check_local_guarantees(
                &candidate,
                &tree,
                bounds,
                &support_by_site,
                &pdk_rules,
                &mut entries,
            );
            let external_wiring_ok = if let Some(raw_db) = validated_raw_db.as_ref()
                && children_ok
                && bindings_ok
                && drawing_bindings_ok
                && version_ok
                && boundary_ok
                && normalize_ok
                && structure_ok
            {
                run_external_wiring_gate(
                    &mut candidate,
                    &tree,
                    &pdk_msg,
                    raw_db,
                    top_module,
                    &open_pins,
                    &placed_scan,
                    &placed_bound_field_by_inst,
                    &validated_children,
                    &mut entries,
                )
            } else {
                true
            };
            let ok = children_ok
                && bindings_ok
                && drawing_bindings_ok
                && version_ok
                && boundary_ok
                && normalize_ok
                && structure_ok
                && whole_forwards_ok
                && refs_ok
                && support_ok
                && guarantees_ok
                && external_wiring_ok;
            let summary = if ok {
                "checked physical interface passed".to_string()
            } else {
                "checked physical interface failed; inspect report entries".to_string()
            };
            (candidate, ok, summary)
        }
        AuthoredInput::Undecodable { error, .. } => {
            entries.push(violated_entry(
                "structure:decode",
                InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                "decode",
                format!("failed to decode authored physical interface: {error}"),
            ));
            let mut undecodable_id = identity.clone();
            undecodable_id.unchecked = true;
            let base = PhysicalInterface {
                format_version: FORMAT_VERSION,
                semantics_version: SEMANTICS_VERSION,
                identity: MessageField::some(undecodable_id),
                outline: MessageField::some(proto_rect(bounds)),
                port_groups: expected_groups,
                ports: expected_ports,
                ..Default::default()
            };
            let candidate = normalize(&base).unwrap_or(base);
            (
                candidate,
                false,
                "checked physical interface failed; inspect report entries".to_string(),
            )
        }
        AuthoredInput::Absent => {
            let candidate = PhysicalInterface {
                format_version: FORMAT_VERSION,
                semantics_version: SEMANTICS_VERSION,
                identity: MessageField::some(identity.clone()),
                outline: MessageField::some(proto_rect(bounds)),
                port_groups: expected_groups,
                ports: expected_ports,
                ..Default::default()
            };
            let (mut candidate, normalize_ok) = match normalize(&candidate) {
                Ok(norm) => (norm, true),
                Err(err) => {
                    entries.push(violated_entry(
                        "structure:normalize",
                        InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                        "structure",
                        err.to_string(),
                    ));
                    (candidate, false)
                }
            };
            if checked_mode {
                let site_identities_ok =
                    check_no_inferred_multi_pin_ports(&candidate.ports, &mut entries);
                let structure_ok = if normalize_ok {
                    match validate_structure(&candidate) {
                        Ok(()) => true,
                        Err(err) => {
                            entries.push(violated_entry(
                                "structure:validate",
                                InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                                "structure",
                                err.to_string(),
                            ));
                            false
                        }
                    }
                } else {
                    false
                };
                let placed_bound_field_by_inst: BTreeMap<&str, &str> = bound_field_by_inst
                    .iter()
                    .filter(|&(&inst, _)| placed_scan.instances.contains_key(inst))
                    .map(|(&inst, &field)| (inst, field))
                    .collect();
                let ref_violations = validate_site_and_origin_references(
                    &candidate,
                    &valid_metals,
                    &placed_scan,
                    &placed_bound_field_by_inst,
                    &validated_children,
                    Some(&inst_connections),
                );
                let refs_ok = ref_violations.is_empty();
                for (key, port, site_key, msg) in ref_violations {
                    let mut entry = violated_entry(
                        key,
                        InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                        "reference",
                        msg,
                    );
                    entry.port = port;
                    entry.site_key = site_key;
                    entries.push(entry);
                }
                let SiteMetalCoverage {
                    violations: support_violations,
                    ..
                } = validate_site_metal_coverage(
                    &candidate,
                    &tree,
                    &placed_scan,
                    &placed_bound_field_by_inst,
                    &validated_children,
                    Some(&inst_connections),
                );
                let support_ok = support_violations.is_empty();
                for (key, port, site_key, msg) in support_violations {
                    let mut entry = violated_entry(
                        key,
                        InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                        "site_metal_support",
                        msg,
                    );
                    entry.port = port;
                    entry.site_key = site_key;
                    entries.push(entry);
                }
                let external_wiring_ok = if let Some(raw_db) = validated_raw_db.as_ref()
                    && children_ok
                    && bindings_ok
                    && drawing_bindings_ok
                    && site_identities_ok
                    && normalize_ok
                    && structure_ok
                {
                    run_external_wiring_gate(
                        &mut candidate,
                        &tree,
                        &pdk_msg,
                        raw_db,
                        top_module,
                        &open_pins,
                        &placed_scan,
                        &placed_bound_field_by_inst,
                        &validated_children,
                        &mut entries,
                    )
                } else {
                    true
                };
                let ok = children_ok
                    && bindings_ok
                    && drawing_bindings_ok
                    && site_identities_ok
                    && normalize_ok
                    && structure_ok
                    && refs_ok
                    && support_ok
                    && external_wiring_ok;
                let summary = if ok {
                    "checked physical interface passed".to_string()
                } else {
                    "checked physical interface failed; inspect report entries".to_string()
                };
                (candidate, ok, summary)
            } else {
                entries.push(InterfaceCheckEntry {
                    key: format!("legacy:{}", tree.library().top),
                    kind: EnumValue::from(
                        InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                    ),
                    status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_UNCHECKED),
                    ..Default::default()
                });
                (
                    candidate,
                    false,
                    "unmigrated legacy projection (unchecked)".to_string(),
                )
            }
        }
    };

    let candidate_digest = interface_digest(&candidate);
    let report = InterfaceReport {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        identity: candidate.identity.clone(),
        passed,
        checked: checked_mode,
        summary,
        entries,
        candidate_digest,
        bindings_digest,
        ..Default::default()
    };

    write_bytes(candidate_path, &candidate.encode_to_vec())?;
    write_bytes(report_path, &report.encode_to_vec())?;
    if let Some(bound_path) = flags.get("--bound-drawing-bindings") {
        if let Some(raw_db) = validated_raw_db.as_ref() {
            let bound_db = if checked_mode {
                bind_authored_sites_to_drawing_bindings(raw_db, &candidate, &tree)
            } else {
                raw_db.clone()
            };
            write_bytes(bound_path, &bound_db.encode_to_vec())?;
        } else if let Some(raw_bytes) = raw_db_bytes_opt.as_ref() {
            write_bytes(bound_path, raw_bytes)?;
        }
    }
    Ok(())
}

/// Runs the external wiring component graph, attachment checks, `connect`
/// policy coverage gate, `can_leave_open` derivation, and `no_connect()`
/// enforcement, applying derived `can_leave_open` values to `candidate.ports`
/// and appending deterministic entries to `entries`.
#[allow(clippy::too_many_arguments)]
fn run_external_wiring_gate(
    candidate: &mut PhysicalInterface,
    tree: &Tree,
    pdk: &Pdk,
    raw_db: &DrawingBindings,
    top_module: &Module,
    open_pins: &BTreeSet<(String, String)>,
    placed_scan: &PlacedChildInstances,
    placed_bound_field_by_inst: &BTreeMap<&str, &str>,
    validated_children: &HashMap<&str, ValidatedChild>,
    entries: &mut Vec<InterfaceCheckEntry>,
) -> bool {
    let mut placed_children: Vec<PlacedChildInput<'_>> = Vec::new();
    for (&inst_name, &child_field) in placed_bound_field_by_inst {
        if let (Some(embedded), Some(validated)) = (
            placed_scan.instances.get(inst_name),
            validated_children.get(child_field),
        ) {
            placed_children.push(PlacedChildInput {
                instance: inst_name,
                transform: embedded.transform,
                interface: &validated.interface,
            });
        }
    }
    let result = check_external_wiring(&ExternalWiringInput {
        candidate,
        tree,
        pdk,
        drawing_bindings: raw_db,
        top_module,
        open_pins,
        placed_children: &placed_children,
    });
    for port in &mut candidate.ports {
        if let Some(&derived) = result.derived_can_leave_open.get(port.name.as_str()) {
            port.can_leave_open = derived;
        }
    }
    entries.extend(result.entries);
    result.passed
}

/// Extracts derived `can_leave_open` booleans recorded by the external wiring
/// gate in `report.entries`, if any are present.
///
/// Returns `Ok(None)` when `report` contains no `external_wiring:can_leave_open:*`
/// entries (e.g. synthetic calls that omitted `--drawing-bindings`). When any
/// such entry is present, requires complete, unique, passing 1-to-1 coverage of
/// every port in `expected_ports`.
fn extract_derived_can_leave_open(
    report: &InterfaceReport,
    expected_ports: &[InterfacePort],
) -> Result<Option<BTreeMap<String, bool>>, String> {
    const PREFIX: &str = "external_wiring:can_leave_open:";
    let expected_names: BTreeSet<&str> = expected_ports.iter().map(|p| p.name.as_str()).collect();
    let mut derived: BTreeMap<String, bool> = BTreeMap::new();
    for entry in &report.entries {
        let Some(port_name) = entry.key.strip_prefix(PREFIX) else {
            continue;
        };
        if !expected_names.contains(port_name) {
            return Err(format!(
                "report derived can_leave_open entry references unknown port `{port_name}`"
            ));
        }
        if entry.port != port_name {
            return Err(format!(
                "report derived can_leave_open entry `{}` has mismatched port `{}`",
                entry.key, entry.port
            ));
        }
        let Some(witness) = entry.witnesses.iter().find(|w| w.label == "can_leave_open") else {
            return Err(format!(
                "report derived can_leave_open entry `{}` is missing its witness",
                entry.key
            ));
        };
        let value = match witness.actual {
            0 => false,
            1 => true,
            other => {
                return Err(format!(
                    "report derived can_leave_open entry `{}` has invalid boolean witness {other}",
                    entry.key
                ));
            }
        };
        if derived.insert(port_name.to_string(), value).is_some() {
            return Err(format!(
                "report contains duplicate derived can_leave_open entry for port `{port_name}`"
            ));
        }
    }
    if derived.is_empty() {
        return Ok(None);
    }
    for name in &expected_names {
        if !derived.contains_key(*name) {
            return Err(format!(
                "report is missing derived can_leave_open entry for port `{name}`"
            ));
        }
    }
    Ok(Some(derived))
}

fn run_validate(args: &[String]) -> Result<(), String> {
    let mut flags: BTreeMap<String, String> = BTreeMap::new();
    let mut children_raw: Vec<ChildInput> = Vec::new();
    let mut derive_outline = false;

    for arg in args {
        if arg == "--derive-outline" {
            derive_outline = true;
            continue;
        }
        let Some((flag, value)) = arg.split_once('=') else {
            return Err(format!("{arg}: expected --flag=value"));
        };
        if flag == "--child" {
            children_raw.push(parse_child_arg(value)?);
            continue;
        }
        match flag {
            "--candidate"
            | "--report"
            | "--cells"
            | "--circuit"
            | "--pdk-descriptor"
            | "--bindings"
            | "--authored-interface"
            | "--output"
            | "--output-identity"
            | "--expected-identity"
            | "--target-label"
            | "--pdk" => {
                if flags.insert(flag.to_string(), value.to_string()).is_some() {
                    return Err(format!("{flag} given twice"));
                }
            }
            _ => return Err(format!("unknown flag {flag} for validate")),
        }
    }

    let req = |name: &str| -> Result<&str, String> {
        flags
            .get(name)
            .map(String::as_str)
            .ok_or_else(|| format!("{name} is required"))
    };

    let candidate_path = req("--candidate")?;
    let report_path = req("--report")?;
    let cells_path = req("--cells")?;
    let circuit_path = req("--circuit")?;
    let pdk_desc_path = req("--pdk-descriptor")?;
    let output_path = req("--output")?;

    let candidate_bytes = read_bytes(candidate_path)?;
    let candidate = build_decode::decode::<PhysicalInterface>(&candidate_bytes)
        .map_err(|e| format!("{candidate_path}: {e}"))?;
    let report_bytes = read_bytes(report_path)?;
    let report = build_decode::decode::<InterfaceReport>(&report_bytes)
        .map_err(|e| format!("{report_path}: {e}"))?;
    let cells_bytes = read_bytes(cells_path)?;
    let tree = Tree::read(cells_bytes).map_err(|e| format!("{cells_path}: {e}"))?;
    let pdk_desc_bytes = read_bytes(pdk_desc_path)?;
    let expected_pdk = flags
        .get("--pdk")
        .map(String::as_str)
        .unwrap_or(tree.library().pdk.as_str());
    if tree.library().pdk != expected_pdk {
        return Err(format!(
            "{cells_path}: drawn cell library is on PDK {:?}, expected --pdk {:?}",
            tree.library().pdk,
            expected_pdk
        ));
    }
    let pdk_rules = validate_pdk_descriptor_rules(&pdk_desc_bytes, expected_pdk)
        .map_err(|e| format!("{pdk_desc_path}: {e}"))?;
    let pdk_rules_digest = pdk_rules.digest.clone();
    let valid_metals: BTreeSet<&str> = pdk_rules.metals.iter().map(String::as_str).collect();

    let bindings = match flags.get("--bindings") {
        Some(path) => {
            let bytes = read_bytes(path)?;
            Some(
                build_decode::decode::<SchematicBindings>(&bytes)
                    .map_err(|e| format!("{path}: {e}"))?,
            )
        }
        None => None,
    };
    let authored = match flags.get("--authored-interface") {
        Some(path) => {
            let bytes = read_bytes(path)?;
            match build_decode::decode::<PhysicalInterface>(&bytes) {
                Ok(mut decoded) => {
                    if derive_outline {
                        decoded.outline = MessageField::none();
                    }
                    AuthoredInput::Decoded(Box::new(decoded))
                }
                Err(e) => {
                    return Err(format!(
                        "cannot publish undecodable --authored-interface {path}: {e}"
                    ));
                }
            }
        }
        None => AuthoredInput::Absent,
    };
    let expected = match flags.get("--expected-identity") {
        Some(path) => {
            let bytes = read_bytes(path)?;
            Some(
                build_decode::decode::<ExpectedInterfaceIdentity>(&bytes)
                    .map_err(|e| format!("{path}: {e}"))?,
            )
        }
        None => None,
    };

    let published = validate_for_publication(
        &candidate,
        &report,
        &tree,
        &pdk_rules_digest,
        expected.as_ref(),
    )
    .map_err(|e| e.to_string())?;

    let pub_id = published
        .identity
        .as_option()
        .ok_or_else(|| "published interface missing identity".to_string())?;
    if let Some(target_label) = flags.get("--target-label")
        && &pub_id.target_label != target_label
    {
        return Err(format!(
            "candidate target_label {:?} does not match --target-label {:?}",
            pub_id.target_label, target_label
        ));
    }
    if let Some(pdk) = flags.get("--pdk")
        && &pub_id.pdk != pdk
    {
        return Err(format!(
            "candidate pdk {:?} does not match --pdk {:?}",
            pub_id.pdk, pdk
        ));
    }

    // Compute cell fingerprints once and discover all placed non-subcell
    // child instances embedded in the parent's drawn Tree.
    let prints = tree_fingerprints(&tree).map_err(|e| e.to_string())?;
    let placed_scan = placed_child_instances(&tree, &prints);
    if !placed_scan.duplicates.is_empty() {
        return Err(format!(
            "drawn cell `{}` for {} places duplicate non-subcell instance(s): {:?}",
            tree.library().top,
            pub_id.target_label,
            placed_scan.duplicates
        ));
    }

    // Verify `report.bindings_digest` against `--bindings`.
    let actual_bindings_digest = bindings
        .as_ref()
        .map(|b| sha256_hex(&canonical_bindings_bytes(b)));
    match actual_bindings_digest.as_deref() {
        Some(actual) => {
            if report.bindings_digest.is_empty() {
                return Err(format!(
                    "--bindings was supplied for {}, but report has empty bindings_digest",
                    pub_id.target_label
                ));
            }
            if report.bindings_digest != actual {
                return Err(format!(
                    "report bindings_digest {} for {} does not match supplied --bindings digest {}",
                    report.bindings_digest, pub_id.target_label, actual
                ));
            }
        }
        None => {
            if !report.bindings_digest.is_empty() {
                return Err(format!(
                    "report for {} records bindings_digest {}, so --bindings is required",
                    pub_id.target_label, report.bindings_digest
                ));
            }
            if !placed_scan.instances.is_empty() {
                return Err(format!(
                    "drawn cell `{}` for {} places non-subcell child instance(s), so --bindings \
                     is required",
                    tree.library().top,
                    pub_id.target_label
                ));
            }
        }
    }

    // Verify `SchematicBindings.instances` 1-to-1 against `tree`'s placed
    // non-subcell instances and collect consumed `placed_fields` BEFORE
    // validating child inputs.
    let mut bound_field_by_inst: BTreeMap<&str, &str> = BTreeMap::new();
    let mut placed_fields: BTreeSet<&str> = BTreeSet::new();
    if let Some(b) = bindings.as_ref() {
        if b.module != tree.library().top {
            return Err(format!(
                "SchematicBindings module {:?} does not match drawn cell library top {:?}",
                b.module,
                tree.library().top
            ));
        }
        for ib in &b.instances {
            if bound_field_by_inst.contains_key(ib.name.as_str()) {
                return Err(format!(
                    "duplicate instance `{}` in SchematicBindings",
                    ib.name
                ));
            }
            if ib.child_field.is_empty() {
                return Err(format!(
                    "placed instance `{}` has an empty child_field in SchematicBindings",
                    ib.name
                ));
            }
            if !placed_scan.instances.contains_key(ib.name.as_str()) {
                return Err(format!(
                    "SchematicBindings instance `{}` is not placed as a non-subcell instance in \
                     drawn cell `{}`",
                    ib.name,
                    tree.library().top
                ));
            }
            bound_field_by_inst.insert(ib.name.as_str(), ib.child_field.as_str());
            placed_fields.insert(ib.child_field.as_str());
        }
        for placed_name in placed_scan.instances.keys() {
            if !bound_field_by_inst.contains_key(placed_name.as_str()) {
                return Err(format!(
                    "drawn cell `{}` places unexpected non-subcell instance `{placed_name}` not \
                     declared in SchematicBindings",
                    tree.library().top
                ));
            }
        }
    }

    // Sort `--child` flags and reject duplicate fields even for unused children.
    children_raw.sort_by(|a, b| a.field.cmp(&b.field));
    for pair in children_raw.windows(2) {
        if pair[0].field == pair[1].field {
            return Err(format!("--child gives field `{}` twice", pair[0].field));
        }
    }

    let supplied_fields: BTreeSet<&str> = children_raw.iter().map(|c| c.field.as_str()).collect();
    for (&inst_name, &child_field) in &bound_field_by_inst {
        if !supplied_fields.contains(child_field) {
            return Err(format!(
                "placed instance `{inst_name}` requires child field `{child_field}`, which was \
                 omitted from validate inputs"
            ));
        }
    }

    // Filter to consumed child fields only, then validate each consumed child
    // and cross-check candidate `child_interfaces` and embedded subtrees.
    let consumed_children: Vec<&ChildInput> = children_raw
        .iter()
        .filter(|c| placed_fields.contains(c.field.as_str()))
        .collect();
    let mut expected_children: Vec<ChildInterfaceDigest> =
        Vec::with_capacity(consumed_children.len());
    let mut validated_children: HashMap<&str, ValidatedChild> = HashMap::new();
    for child in &consumed_children {
        let (top_cell, actual_digest, expected_cell_fp, child_iface) =
            validate_checked_child(child, &pub_id.pdk, &pdk_rules_digest)?;
        validated_children.insert(
            child.field.as_str(),
            ValidatedChild {
                top_cell,
                cell_fingerprint: expected_cell_fp,
                interface: child_iface,
            },
        );
        expected_children.push(ChildInterfaceDigest {
            field: child.field.clone(),
            target_label: child.target_label.clone(),
            interface_digest: actual_digest,
            ..Default::default()
        });
    }
    if pub_id.child_interfaces != expected_children {
        return Err(format!(
            "candidate child_interfaces for {} do not match validated child inputs",
            pub_id.target_label
        ));
    }

    for (inst_name, embedded) in &placed_scan.instances {
        let child_field = bound_field_by_inst.get(inst_name.as_str()).ok_or_else(|| {
            format!("placed instance `{inst_name}` is not bound in SchematicBindings")
        })?;
        let validated_child = validated_children.get(child_field).ok_or_else(|| {
            format!("placed instance `{inst_name}` requires validated field `{child_field}`")
        })?;
        let expected_top_cell = &validated_child.top_cell;
        let expected_cell_fp = &validated_child.cell_fingerprint;
        if &embedded.cell_name != expected_top_cell {
            return Err(format!(
                "placed instance `{inst_name}` embeds cell `{}` in drawn tree, but validated \
                 child field `{child_field}` expects top cell `{expected_top_cell}`",
                embedded.cell_name
            ));
        }
        if &embedded.cell_fingerprint != expected_cell_fp {
            return Err(format!(
                "placed instance `{inst_name}` embeds cell `{}` with fingerprint {}, but \
                 validated child field `{child_field}` expects cell_fingerprint {expected_cell_fp}",
                embedded.cell_name, embedded.cell_fingerprint
            ));
        }
    }

    let bounds = bbox(&tree).map_err(|e| e.to_string())?;
    let circuit_bytes = read_bytes(circuit_path)?;
    let actual_circuit_digest = sha256_hex(&circuit_bytes);
    if actual_circuit_digest != pub_id.circuit_digest {
        return Err(format!(
            "candidate circuit_digest {} for {} does not match --circuit digest \
             {actual_circuit_digest}",
            pub_id.circuit_digest, pub_id.target_label
        ));
    }
    let package = build_decode::decode::<Package>(&circuit_bytes)
        .map_err(|e| format!("{circuit_path}: {e}"))?;
    let top_mod = find_top_module(&package)?;
    if package.top != tree.library().top || top_mod.name != tree.library().top {
        return Err(format!(
            "circuit top module {:?} (package.top {:?}) does not match drawn cell library top {:?}",
            top_mod.name,
            package.top,
            tree.library().top
        ));
    }
    let module_instances = match &top_mod.body {
        Some(module::Body::Netlist(netlist)) => netlist.instances.as_slice(),
        _ => &[],
    };
    let mut module_inst_by_name: BTreeMap<&str, &str> = BTreeMap::new();
    let mut inst_connections: HashMap<(&str, &str), &str> = HashMap::new();
    for inst in module_instances {
        if module_inst_by_name
            .insert(inst.name.as_str(), inst.module.as_str())
            .is_some()
        {
            return Err(format!(
                "circuit top module `{}` declares duplicate instance `{}`",
                top_mod.name, inst.name
            ));
        }
        for conn in &inst.connections {
            inst_connections.insert((inst.name.as_str(), conn.port.as_str()), conn.net.as_str());
        }
    }
    for inst in module_instances {
        let Some(&child_field) = bound_field_by_inst.get(inst.name.as_str()) else {
            return Err(format!(
                "circuit instance `{}` (module `{}`) is missing from SchematicBindings",
                inst.name, inst.module
            ));
        };
        if let Some(validated_child) = validated_children.get(child_field)
            && validated_child.top_cell != inst.module
        {
            return Err(format!(
                "placed instance `{}` (module `{}`) is bound to child field `{child_field}` \
                 whose drawn top cell is `{}`",
                inst.name, inst.module, validated_child.top_cell
            ));
        }
    }
    for &inst_name in bound_field_by_inst.keys() {
        if !module_inst_by_name.contains_key(inst_name) {
            return Err(format!(
                "SchematicBindings names phantom instance `{inst_name}` not present in circuit \
                 top module `{}`",
                top_mod.name
            ));
        }
    }

    // Recompute declarations_digest independently from `--bindings` and
    // `--authored-interface` so swapped bindings or stale authored inputs cannot
    // evade publication even if `report.bindings_digest` is tampered with.
    let canonical_bindings = bindings.as_ref().map(canonical_bindings_bytes);
    let actual_decl_digest = compute_declarations_digest(canonical_bindings.as_deref(), &authored);
    if actual_decl_digest != pub_id.declarations_digest {
        return Err(format!(
            "candidate declarations_digest {} for {} does not match current declarations/bindings \
             digest {actual_decl_digest}",
            pub_id.declarations_digest, pub_id.target_label
        ));
    }
    let expected_bindings_digest = actual_bindings_digest.as_deref().unwrap_or("");
    if pub_id.bindings_digest != expected_bindings_digest {
        return Err(format!(
            "candidate bindings_digest {:?} for {} does not match supplied --bindings digest {:?}",
            pub_id.bindings_digest, pub_id.target_label, expected_bindings_digest
        ));
    }

    // Independently re-verify published outline, ports, port groups, authored
    // declarations, and SchematicBindings against the drawn cell bounds and
    // circuit top module.
    let (expected_groups, expected_ports) = build_ports_and_groups(top_mod, &tree)?;
    let mut expected_candidate = match &authored {
        AuthoredInput::Decoded(authored_iface) => {
            let mut expected = (**authored_iface).clone();
            if expected.format_version == 0 {
                expected.format_version = FORMAT_VERSION;
            } else if expected.format_version != FORMAT_VERSION {
                return Err(format!(
                    "unsupported authored physical interface format_version {} (expected \
                     {FORMAT_VERSION})",
                    expected.format_version
                ));
            }
            if expected.semantics_version == 0 {
                expected.semantics_version = SEMANTICS_VERSION;
            } else if expected.semantics_version != SEMANTICS_VERSION {
                return Err(format!(
                    "unsupported authored physical interface semantics_version {} (expected \
                     {SEMANTICS_VERSION})",
                    expected.semantics_version
                ));
            }
            expected.identity = MessageField::some(pub_id.clone());
            let mut boundary_entries = Vec::new();
            if !check_and_fill_authored_boundary(
                &mut expected,
                bounds,
                &expected_groups,
                &expected_ports,
                &mut boundary_entries,
            ) {
                let detail = boundary_entries
                    .into_iter()
                    .flat_map(|e| e.diagnostics)
                    .map(|d| d.message)
                    .next()
                    .unwrap_or_else(|| {
                        "authored physical interface does not match cell bounds or circuit"
                            .to_string()
                    });
                return Err(detail);
            }
            normalize(&expected)
                .map_err(|e| format!("authored physical interface failed normalization: {e}"))?
        }
        AuthoredInput::Absent => {
            let mut site_id_entries = Vec::new();
            if !check_no_inferred_multi_pin_ports(&expected_ports, &mut site_id_entries) {
                let detail = site_id_entries
                    .into_iter()
                    .flat_map(|e| e.diagnostics)
                    .map(|d| d.message)
                    .next()
                    .unwrap_or_else(|| {
                        "checked multi-pin port requires explicit authored site identities"
                            .to_string()
                    });
                return Err(detail);
            }
            let base = PhysicalInterface {
                format_version: FORMAT_VERSION,
                semantics_version: SEMANTICS_VERSION,
                identity: MessageField::some(pub_id.clone()),
                outline: MessageField::some(proto_rect(bounds)),
                port_groups: expected_groups.clone(),
                ports: expected_ports.clone(),
                ..Default::default()
            };
            normalize(&base)
                .map_err(|e| format!("default physical interface failed normalization: {e}"))?
        }
        AuthoredInput::Undecodable { error, .. } => {
            return Err(format!(
                "cannot publish undecodable authored physical interface: {error}"
            ));
        }
    };
    let expected_outline = proto_rect(bounds);
    if published.outline.as_option() != Some(&expected_outline) {
        return Err(format!(
            "published outline {:?} does not match drawn cell bounding box {bounds}",
            published.outline.as_option()
        ));
    }
    let actual_port_names: Vec<&str> = published.ports.iter().map(|p| p.name.as_str()).collect();
    let expected_port_names: Vec<&str> = expected_ports.iter().map(|p| p.name.as_str()).collect();
    if actual_port_names != expected_port_names {
        return Err(format!(
            "published ports {actual_port_names:?} do not match schematic ports \
             {expected_port_names:?}"
        ));
    }
    for (p, exp) in published.ports.iter().zip(&expected_ports) {
        if p.group != exp.group {
            return Err(format!(
                "published port `{}` group {:?} does not match schematic group {:?}",
                p.name, p.group, exp.group
            ));
        }
    }
    let actual_group_tuples: Vec<(&str, Vec<&str>)> = published
        .port_groups
        .iter()
        .map(|g| {
            (
                g.name.as_str(),
                g.ports.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    let expected_group_tuples: Vec<(&str, Vec<&str>)> = expected_groups
        .iter()
        .map(|g| {
            (
                g.name.as_str(),
                g.ports.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    if actual_group_tuples != expected_group_tuples {
        return Err(format!(
            "published port_groups {actual_group_tuples:?} do not match schematic port_groups \
             {expected_group_tuples:?}"
        ));
    }
    if let Some(derived_open) = extract_derived_can_leave_open(&report, &expected_candidate.ports)?
    {
        for port in &mut expected_candidate.ports {
            if let Some(&val) = derived_open.get(port.name.as_str()) {
                port.can_leave_open = val;
            }
        }
    }
    resolve_whole_forward_connects(
        &mut expected_candidate,
        &bound_field_by_inst,
        &validated_children,
    );
    if canonical_bytes(&published).map_err(|e| e.to_string())?
        != canonical_bytes(&expected_candidate).map_err(|e| e.to_string())?
    {
        return Err(format!(
            "published interface for {} does not match normalized authored declarations",
            pub_id.target_label
        ));
    }
    if let Some(b) = bindings.as_ref() {
        let mut binding_entries = Vec::new();
        if !check_bindings_match_circuit(top_mod, &expected_groups, b, &mut binding_entries) {
            let detail = binding_entries
                .into_iter()
                .flat_map(|e| e.diagnostics)
                .map(|d| d.message)
                .next()
                .unwrap_or_else(|| "SchematicBindings do not match circuit top module".into());
            return Err(detail);
        }
        for ib in &b.instances {
            if ib.open_pins.is_empty() || !placed_scan.instances.contains_key(ib.name.as_str()) {
                continue;
            }
            if let Some(&child_field) = bound_field_by_inst.get(ib.name.as_str())
                && let Some(vc) = validated_children.get(child_field)
            {
                for open in &ib.open_pins {
                    if let Some(cport) = vc.interface.ports.iter().find(|p| p.name == open.pin)
                        && !cport.can_leave_open
                    {
                        return Err(format!(
                            "{}.{} is left open via no_connect(), but its checked interface sets \
                             can_leave_open=false",
                            ib.name, open.pin
                        ));
                    }
                }
            }
        }
    }

    let whole_forward_violations = validate_whole_forwards(
        &published,
        &placed_scan,
        &bound_field_by_inst,
        &validated_children,
        Some(&inst_connections),
        true,
    );
    if let Some((_, first_err)) = whole_forward_violations.into_iter().next() {
        return Err(first_err);
    }
    let ref_violations = validate_site_and_origin_references(
        &published,
        &valid_metals,
        &placed_scan,
        &bound_field_by_inst,
        &validated_children,
        Some(&inst_connections),
    );
    if let Some((_, _, _, first_err)) = ref_violations.into_iter().next() {
        return Err(first_err);
    }
    let SiteMetalCoverage {
        violations: support_violations,
        support_by_site,
    } = validate_site_metal_coverage(
        &published,
        &tree,
        &placed_scan,
        &bound_field_by_inst,
        &validated_children,
        Some(&inst_connections),
    );
    if let Some((_, _, _, first_err)) = support_violations.into_iter().next() {
        return Err(first_err);
    }
    let mut check_entries = Vec::new();
    if !check_local_guarantees(
        &published,
        &tree,
        bounds,
        &support_by_site,
        &pdk_rules,
        &mut check_entries,
    ) {
        let detail = check_entries
            .into_iter()
            .filter(|e| {
                e.status == EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
            })
            .flat_map(|e| e.diagnostics)
            .map(|d| d.message)
            .next()
            .unwrap_or_else(|| "published guarantee failed verification".to_string());
        return Err(detail);
    }

    let bytes = canonical_bytes(&published).map_err(|e| e.to_string())?;
    let published_identity = expected_identity_of(&published).map_err(|e| e.to_string())?;
    write_bytes(output_path, &bytes)?;
    if let Some(identity_path) = flags.get("--output-identity") {
        write_bytes(identity_path, &published_identity.encode_to_vec())?;
    }
    Ok(())
}

fn run_merge_bindings(args: &[String]) -> Result<(), String> {
    let mut flags: BTreeMap<String, String> = BTreeMap::new();
    let mut subcell_dirs: Vec<PathBuf> = Vec::new();

    for arg in args {
        let Some((flag, value)) = arg.split_once('=') else {
            return Err(format!("{arg}: expected --flag=value"));
        };
        if flag == "--subcell-bindings-dir" {
            subcell_dirs.push(PathBuf::from(value));
            continue;
        }
        match flag {
            "--cells" | "--local-bindings" | "--output" => {
                if flags.insert(flag.to_string(), value.to_string()).is_some() {
                    return Err(format!("{flag} given twice"));
                }
            }
            _ => return Err(format!("unknown flag {flag} for merge-bindings")),
        }
    }

    let req = |name: &str| -> Result<&str, String> {
        flags
            .get(name)
            .map(String::as_str)
            .ok_or_else(|| format!("{name} is required"))
    };

    let cells_path = req("--cells")?;
    let local_path = req("--local-bindings")?;
    let output_path = req("--output")?;

    let cells_bytes = read_bytes(cells_path)?;
    let tree = Tree::read(cells_bytes).map_err(|e| format!("{cells_path}: {e}"))?;
    if tree.cells().is_empty() {
        return Err(format!("{cells_path}: drawn cell library has no top cell"));
    }
    let Some(cell::Body::Geometry(geom)) = &tree.message(0).body else {
        return Err(format!(
            "{cells_path}: top cell {:?} does not have a Geometry body",
            tree.library().top
        ));
    };

    let local_bytes = read_bytes(local_path)?;
    let local = build_decode::decode::<DrawingBindings>(&local_bytes)
        .map_err(|e| format!("{local_path}: {e}"))?;

    if local.flattened_subcells.is_empty() {
        validate_drawing_bindings(&local, &tree)
            .map_err(|e| format!("{local_path}: drawing bindings failed validation: {e}"))?;
        write_bytes(output_path, &local_bytes)?;
        return Ok(());
    }

    let merged = merge_drawing_bindings_from_dirs(&local, geom, &subcell_dirs)?;
    validate_drawing_bindings(&merged, &tree)
        .map_err(|e| format!("merged drawing bindings failed validation: {e}"))?;
    write_bytes(output_path, &merged.encode_to_vec())?;
    Ok(())
}

fn run(argv: &[String]) -> Result<(), String> {
    let Some((subcmd, rest)) = argv.split_first() else {
        return Err("expected subcommand `emit`, `validate`, or `merge-bindings`".to_string());
    };
    match subcmd.as_str() {
        "emit" => run_emit(rest),
        "validate" => run_validate(rest),
        "merge-bindings" => run_merge_bindings(rest),
        other => Err(format!(
            "unknown subcommand `{other}` (expected `emit`, `validate`, or `merge-bindings`)"
        )),
    }
}

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    match run(&argv) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("physical_interface_tool: {error}");
            ExitCode::FAILURE
        }
    }
}
