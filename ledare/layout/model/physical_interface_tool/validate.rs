// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `validate`: publishes a candidate interface only where everything that it
//! says is checked anew against its inputs.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use buffa::{EnumValue, Message, MessageField};
use cell_box::bbox;
use cell_tree::Tree;
use circuit_rust_proto::ledare::{Package, module};
use declarations_rust_proto::ledare::procedural::SchematicBindings;
use physical_interface::{
    FORMAT_VERSION, SEMANTICS_VERSION, canonical_bytes, expected_identity_of, normalize,
    placed_child_instances, proto_rect, sha256_hex, tree_fingerprints, validate_for_publication,
    validate_pdk_descriptor_rules,
};
use physical_interface_rust_proto::ledare::{
    ChildInterfaceDigest, ExpectedInterfaceIdentity, InterfaceCheckStatus, InterfacePort,
    InterfaceReport, PhysicalInterface,
};

use crate::children::{ValidatedChild, validate_checked_child};
use crate::circuit::{
    build_ports_and_groups, check_and_fill_authored_boundary, check_bindings_match_circuit,
    find_top_module,
};
use crate::declarations::{canonical_bindings_bytes, compute_declarations_digest};
use crate::guarantees::check_local_guarantees;
use crate::inputs::{AuthoredInput, ChildInput, parse_child_arg, read_bytes, write_bytes};
use crate::sites::{
    SiteMetalCoverage, validate_site_and_origin_references, validate_site_metal_coverage,
};
use crate::whole_forwards::{resolve_whole_forward_connects, validate_whole_forwards};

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

pub(super) fn run_validate(args: &[String]) -> Result<(), String> {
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
            return Err(
                "cannot publish checked physical interface without --authored-interface"
                    .to_string(),
            );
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
