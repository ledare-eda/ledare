// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `emit`: writes a block's candidate interface and its report, also where a check
//! fails.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use buffa::{EnumValue, Message, MessageField};
use cell_box::bbox;
use cell_tree::Tree;
use circuit_rust_proto::ledare::{Module, Package, module};
use declarations_rust_proto::ledare::procedural::SchematicBindings;
use external_wiring::{ExternalWiringInput, PlacedChildInput, check_external_wiring};
use pdk_rust_proto::ledare::Pdk;
use physical_interface::drawing_bindings::bind_authored_sites_to_drawing_bindings;
use physical_interface::{
    FORMAT_VERSION, PlacedChildInstances, SEMANTICS_VERSION, interface_digest, normalize,
    placed_child_instances, project_external_gds, proto_rect, sha256_hex, tree_fingerprints,
    validate_drawing_bindings, validate_pdk_descriptor_rules, validate_structure,
};
use physical_interface_rust_proto::ledare::{
    ChildInterfaceDigest, DrawingBindings, InterfaceCheckEntry, InterfaceCheckEntryKind,
    InterfaceCheckStatus, InterfaceDiagnostic, InterfaceIdentity, InterfaceReport,
    PhysicalInterface,
};

use crate::children::{ValidatedChild, validate_checked_child};
use crate::circuit::{
    build_ports_and_groups, check_and_fill_authored_boundary, check_bindings_match_circuit,
    find_top_module,
};
use crate::declarations::{canonical_bindings_bytes, compute_declarations_digest};
use crate::entries::violated_entry;
use crate::guarantees::check_local_guarantees;
use crate::inputs::{AuthoredInput, ChildInput, parse_child_arg, read_bytes, write_bytes};
use crate::sites::{
    SiteMetalCoverage, validate_site_and_origin_references, validate_site_metal_coverage,
};
use crate::whole_forwards::{resolve_whole_forward_connects, validate_whole_forwards};

pub(super) fn run_emit(args: &[String]) -> Result<(), String> {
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
            if checked_mode {
                entries.push(violated_entry(
                    "structure:authored",
                    InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                    "authored",
                    "checked physical interface requires --authored-interface".to_string(),
                ));
                let mut missing_id = identity.clone();
                missing_id.unchecked = true;
                let base = PhysicalInterface {
                    format_version: FORMAT_VERSION,
                    semantics_version: SEMANTICS_VERSION,
                    identity: MessageField::some(missing_id),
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
            } else {
                let base = PhysicalInterface {
                    format_version: FORMAT_VERSION,
                    semantics_version: SEMANTICS_VERSION,
                    identity: MessageField::some(identity.clone()),
                    outline: MessageField::some(proto_rect(bounds)),
                    port_groups: expected_groups,
                    ports: expected_ports,
                    ..Default::default()
                };
                let candidate = match normalize(&base) {
                    Ok(norm) => norm,
                    Err(err) => {
                        entries.push(violated_entry(
                            "structure:normalize",
                            InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                            "structure",
                            err.to_string(),
                        ));
                        base
                    }
                };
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
