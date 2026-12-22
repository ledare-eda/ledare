// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `validate`: publishes a candidate interface only where everything that it
//! says is checked anew against its inputs.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use buffa::{EnumValue, Message, MessageField};
use cell_box::bbox;
use cell_tree::Tree;
use circuit_rust_proto::ledare::{Module, Package};
use declarations_rust_proto::ledare::procedural::SchematicBindings;
use geometry::Rect;
use physical_interface::{
    PdkInterfaceRules, PlacedChildInstances, canonical_bytes, expected_identity_of, normalize,
    placed_child_instances, proto_rect, sha256_hex, tree_fingerprints, validate_for_publication,
    validate_pdk_descriptor_rules,
};
use physical_interface_rust_proto::ledare::{
    ChildInterfaceDigest, ExpectedInterfaceIdentity, InterfaceCheckStatus, InterfaceIdentity,
    InterfacePort, InterfaceReport, PhysicalInterface, PortGroup,
};

use crate::children::{BoundChildren, ValidatedChild, embedded_mismatches, validate_checked_child};
use crate::circuit::{
    CircuitInstances, build_ports_and_groups, check_and_fill_authored_boundary,
    check_bindings_match_circuit, find_top_module, group_members,
};
use crate::declarations::{canonical_bindings_bytes, compute_declarations_digest, fill_versions};
use crate::entries::first_message;
use crate::guarantees::check_local_guarantees;
use crate::inputs::{
    Arguments, AuthoredInput, check_library_pdk, decoded, read_authored, read_bytes, read_tree,
    write_bytes,
};
use crate::sites::{
    SiteMetalCoverage, validate_site_and_origin_references, validate_site_metal_coverage,
};
use crate::whole_forwards::{resolve_whole_forward_connects, validate_whole_forwards};

const FLAGS: [&str; 12] = [
    "--candidate",
    "--report",
    "--cells",
    "--circuit",
    "--pdk-descriptor",
    "--bindings",
    "--authored-interface",
    "--output",
    "--output-identity",
    "--expected-identity",
    "--target-label",
    "--pdk",
];

/// What `validate` is given, read and decoded, but for the circuit, which is
/// read once the placed children are checked.
struct ValidateInputs {
    arguments: Arguments,
    circuit_path: String,
    output_path: String,
    candidate: PhysicalInterface,
    report: InterfaceReport,
    tree: Tree,
    pdk_rules: PdkInterfaceRules,
    bindings: Option<SchematicBindings>,
    authored: AuthoredInput,
    expected_identity: Option<ExpectedInterfaceIdentity>,
}

impl ValidateInputs {
    fn read(args: &[String]) -> Result<Self, String> {
        let arguments = Arguments::parse("validate", &FLAGS, &["--derive-outline"], args)?;
        let candidate_path = arguments.required("--candidate")?;
        let report_path = arguments.required("--report")?;
        let cells_path = arguments.required("--cells")?;
        let circuit_path = arguments.required("--circuit")?.to_string();
        let pdk_desc_path = arguments.required("--pdk-descriptor")?;
        let output_path = arguments.required("--output")?.to_string();

        let candidate = decoded::<PhysicalInterface>(&read_bytes(candidate_path)?, candidate_path)?;
        let report = decoded::<InterfaceReport>(&read_bytes(report_path)?, report_path)?;
        let tree = read_tree(cells_path)?;
        let pdk_desc_bytes = read_bytes(pdk_desc_path)?;
        let expected_pdk = arguments
            .optional("--pdk")
            .unwrap_or(tree.library().pdk.as_str());
        check_library_pdk(&tree, cells_path, expected_pdk)?;
        let pdk_rules = validate_pdk_descriptor_rules(&pdk_desc_bytes, expected_pdk)
            .map_err(|e| format!("{pdk_desc_path}: {e}"))?;

        let bindings = match arguments.optional("--bindings") {
            Some(path) => Some(decoded::<SchematicBindings>(&read_bytes(path)?, path)?),
            None => None,
        };
        let authored = read_authored(&arguments)?;
        if let AuthoredInput::Undecodable { error, .. } = &authored {
            return Err(format!(
                "cannot publish undecodable --authored-interface {error}"
            ));
        }
        let expected_identity = match arguments.optional("--expected-identity") {
            Some(path) => Some(decoded::<ExpectedInterfaceIdentity>(
                &read_bytes(path)?,
                path,
            )?),
            None => None,
        };
        Ok(ValidateInputs {
            circuit_path,
            output_path,
            candidate,
            report,
            tree,
            pdk_rules,
            bindings,
            authored,
            expected_identity,
            arguments,
        })
    }
}

/// The block whose interface is published: its drawn cell, its circuit's top
/// module and its placed children.
struct Block<'a> {
    inputs: &'a ValidateInputs,
    identity: &'a InterfaceIdentity,
    bounds: Rect,
    placed: &'a PlacedChildInstances,
    children: &'a BoundChildren<'a>,
    module: &'a Module,
    circuit: &'a CircuitInstances<'a>,
    /// The port groups and ports of `module`, with a site for each drawn pin.
    groups: Vec<PortGroup>,
    ports: Vec<InterfacePort>,
}

pub(super) fn run_validate(args: &[String]) -> Result<(), String> {
    let inputs = ValidateInputs::read(args)?;
    let tree = &inputs.tree;
    let published = validate_for_publication(
        &inputs.candidate,
        &inputs.report,
        tree,
        &inputs.pdk_rules.digest,
        inputs.expected_identity.as_ref(),
    )
    .map_err(|e| e.to_string())?;
    let identity = published
        .identity
        .as_option()
        .ok_or_else(|| "published interface missing identity".to_string())?;
    check_requested_identity(&inputs, identity)?;

    // Compute cell fingerprints once and discover all placed non-subcell
    // child instances embedded in the parent's drawn Tree.
    let prints = tree_fingerprints(tree).map_err(|e| e.to_string())?;
    let placed = placed_child_instances(tree, &prints);
    if !placed.duplicates.is_empty() {
        return Err(format!(
            "drawn cell `{}` for {} places duplicate non-subcell instance(s): {:?}",
            tree.library().top,
            identity.target_label,
            placed.duplicates
        ));
    }
    check_reported_bindings(&inputs, identity, &placed)?;
    let field_by_instance = bound_fields(&inputs, &placed)?;
    let children = validated_children(&inputs, identity, field_by_instance)?;
    check_embedded_children(&placed, &children)?;

    let bounds = bbox(tree).map_err(|e| e.to_string())?;
    let package = read_circuit(&inputs, identity)?;
    let module = checked_top_module(&package, tree)?;
    let circuit = CircuitInstances::of(module);
    check_circuit_instances(module, &circuit, &children)?;
    check_declared_digests(&inputs, identity)?;

    let (groups, ports) = build_ports_and_groups(module, tree)?;
    let block = Block {
        inputs: &inputs,
        identity,
        bounds,
        placed: &placed,
        children: &children,
        module,
        circuit: &circuit,
        groups,
        ports,
    };
    let expected = authored_candidate(&block)?;
    check_published_boundary(&block, &published)?;
    check_published_declarations(&block, &published, expected)?;
    if let Some(bindings) = inputs.bindings.as_ref() {
        check_bindings(&block, bindings)?;
    }
    check_published_sites(&block, &published)?;

    let bytes = canonical_bytes(&published).map_err(|e| e.to_string())?;
    let published_identity = expected_identity_of(&published).map_err(|e| e.to_string())?;
    write_bytes(&inputs.output_path, &bytes)?;
    if let Some(identity_path) = inputs.arguments.optional("--output-identity") {
        write_bytes(identity_path, &published_identity.encode_to_vec())?;
    }
    Ok(())
}

/// Checks that the candidate is of the `--target-label` and `--pdk` asked for.
fn check_requested_identity(
    inputs: &ValidateInputs,
    identity: &InterfaceIdentity,
) -> Result<(), String> {
    if let Some(target_label) = inputs.arguments.optional("--target-label")
        && identity.target_label != target_label
    {
        return Err(format!(
            "candidate target_label {:?} does not match --target-label {:?}",
            identity.target_label, target_label
        ));
    }
    if let Some(pdk) = inputs.arguments.optional("--pdk")
        && identity.pdk != pdk
    {
        return Err(format!(
            "candidate pdk {:?} does not match --pdk {:?}",
            identity.pdk, pdk
        ));
    }
    Ok(())
}

/// The digest of `--bindings`, or none without them.
fn bindings_digest(inputs: &ValidateInputs) -> Option<String> {
    inputs
        .bindings
        .as_ref()
        .map(|b| sha256_hex(&canonical_bindings_bytes(b)))
}

/// Verifies `report.bindings_digest` against `--bindings`, which a block with
/// placed children must be given.
fn check_reported_bindings(
    inputs: &ValidateInputs,
    identity: &InterfaceIdentity,
    placed: &PlacedChildInstances,
) -> Result<(), String> {
    let reported = &inputs.report.bindings_digest;
    let target_label = &identity.target_label;
    match bindings_digest(inputs) {
        Some(actual) => {
            if reported.is_empty() {
                return Err(format!(
                    "--bindings was supplied for {target_label}, but report has empty \
                     bindings_digest"
                ));
            }
            if *reported != actual {
                return Err(format!(
                    "report bindings_digest {reported} for {target_label} does not match supplied \
                     --bindings digest {actual}"
                ));
            }
        }
        None => {
            if !reported.is_empty() {
                return Err(format!(
                    "report for {target_label} records bindings_digest {reported}, so --bindings \
                     is required"
                ));
            }
            if !placed.instances.is_empty() {
                return Err(format!(
                    "drawn cell `{}` for {target_label} places non-subcell child instance(s), so \
                     --bindings is required",
                    inputs.tree.library().top
                ));
            }
        }
    }
    Ok(())
}

/// Verifies `SchematicBindings.instances` 1-to-1 against the drawn cell's placed
/// non-subcell instances and returns the child field of each.
fn bound_fields<'a>(
    inputs: &'a ValidateInputs,
    placed: &PlacedChildInstances,
) -> Result<BTreeMap<&'a str, &'a str>, String> {
    let mut field_by_instance: BTreeMap<&str, &str> = BTreeMap::new();
    let Some(b) = inputs.bindings.as_ref() else {
        return Ok(field_by_instance);
    };
    let top = &inputs.tree.library().top;
    if b.module != *top {
        return Err(format!(
            "SchematicBindings module {:?} does not match drawn cell library top {top:?}",
            b.module
        ));
    }
    for ib in &b.instances {
        if field_by_instance.contains_key(ib.name.as_str()) {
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
        if !placed.instances.contains_key(ib.name.as_str()) {
            return Err(format!(
                "SchematicBindings instance `{}` is not placed as a non-subcell instance in drawn \
                 cell `{top}`",
                ib.name
            ));
        }
        field_by_instance.insert(ib.name.as_str(), ib.child_field.as_str());
    }
    for placed_name in placed.instances.keys() {
        if !field_by_instance.contains_key(placed_name.as_str()) {
            return Err(format!(
                "drawn cell `{top}` places unexpected non-subcell instance `{placed_name}` not \
                 declared in SchematicBindings"
            ));
        }
    }
    Ok(field_by_instance)
}

/// Validates each consumed child, and cross-checks the candidate's
/// `child_interfaces` with them. An unused `--child` is only refused where
/// another has its field.
fn validated_children<'a>(
    inputs: &'a ValidateInputs,
    identity: &InterfaceIdentity,
    field_by_instance: BTreeMap<&'a str, &'a str>,
) -> Result<BoundChildren<'a>, String> {
    let supplied = inputs.arguments.sorted_children()?;
    let supplied_fields: BTreeSet<&str> = supplied.iter().map(|c| c.field.as_str()).collect();
    for (&inst_name, &child_field) in &field_by_instance {
        if !supplied_fields.contains(child_field) {
            return Err(format!(
                "placed instance `{inst_name}` requires child field `{child_field}`, which was \
                 omitted from validate inputs"
            ));
        }
    }

    let placed_fields: BTreeSet<&str> = field_by_instance.values().copied().collect();
    let mut expected_children: Vec<ChildInterfaceDigest> = Vec::with_capacity(placed_fields.len());
    let mut validated: HashMap<&str, ValidatedChild> = HashMap::new();
    for child in supplied {
        if !placed_fields.contains(child.field.as_str()) {
            continue;
        }
        let (valid, digest) =
            validate_checked_child(child, &identity.pdk, &inputs.pdk_rules.digest)?;
        validated.insert(child.field.as_str(), valid);
        expected_children.push(digest);
    }
    if identity.child_interfaces != expected_children {
        return Err(format!(
            "candidate child_interfaces for {} do not match validated child inputs",
            identity.target_label
        ));
    }
    Ok(BoundChildren {
        field_by_instance,
        validated,
    })
}

/// Checks that each placed instance is drawn as the child that it is bound to.
fn check_embedded_children(
    placed: &PlacedChildInstances,
    children: &BoundChildren<'_>,
) -> Result<(), String> {
    for (inst_name, embedded) in &placed.instances {
        let child_field = children
            .field_by_instance
            .get(inst_name.as_str())
            .ok_or_else(|| {
                format!("placed instance `{inst_name}` is not bound in SchematicBindings")
            })?;
        let validated_child = children.validated.get(child_field).ok_or_else(|| {
            format!("placed instance `{inst_name}` requires validated field `{child_field}`")
        })?;
        let mismatches = embedded_mismatches(inst_name, child_field, embedded, validated_child);
        if let Some((_, message)) = mismatches.into_iter().next() {
            return Err(message);
        }
    }
    Ok(())
}

/// Reads `--circuit`, which must be the one that the candidate was emitted from.
fn read_circuit(inputs: &ValidateInputs, identity: &InterfaceIdentity) -> Result<Package, String> {
    let circuit_bytes = read_bytes(&inputs.circuit_path)?;
    let actual_circuit_digest = sha256_hex(&circuit_bytes);
    if actual_circuit_digest != identity.circuit_digest {
        return Err(format!(
            "candidate circuit_digest {} for {} does not match --circuit digest \
             {actual_circuit_digest}",
            identity.circuit_digest, identity.target_label
        ));
    }
    decoded::<Package>(&circuit_bytes, &inputs.circuit_path)
}

/// The circuit's top module, which must be the drawn top cell.
fn checked_top_module<'a>(package: &'a Package, tree: &Tree) -> Result<&'a Module, String> {
    let module = find_top_module(package)?;
    let top = &tree.library().top;
    if package.top != *top || module.name != *top {
        return Err(format!(
            "circuit top module {:?} (package.top {:?}) does not match drawn cell library top \
             {top:?}",
            module.name, package.top
        ));
    }
    Ok(module)
}

/// Checks that the circuit has the bound instances, each once and of its child's
/// module, and no others.
fn check_circuit_instances(
    module: &Module,
    circuit: &CircuitInstances<'_>,
    children: &BoundChildren<'_>,
) -> Result<(), String> {
    if let Some(dup) = circuit.duplicates.first() {
        return Err(format!(
            "circuit top module `{}` declares duplicate instance `{dup}`",
            module.name
        ));
    }
    for inst in circuit.all {
        let Some(&child_field) = children.field_by_instance.get(inst.name.as_str()) else {
            return Err(format!(
                "circuit instance `{}` (module `{}`) is missing from SchematicBindings",
                inst.name, inst.module
            ));
        };
        if let Some(validated_child) = children.validated.get(child_field)
            && validated_child.top_cell != inst.module
        {
            return Err(format!(
                "placed instance `{}` (module `{}`) is bound to child field `{child_field}` whose \
                 drawn top cell is `{}`",
                inst.name, inst.module, validated_child.top_cell
            ));
        }
    }
    for &inst_name in children.field_by_instance.keys() {
        if !circuit.module_by_name.contains_key(inst_name) {
            return Err(format!(
                "SchematicBindings names phantom instance `{inst_name}` not present in circuit \
                 top module `{}`",
                module.name
            ));
        }
    }
    Ok(())
}

/// Recomputes `declarations_digest` independently from `--bindings` and
/// `--authored-interface` so swapped bindings or stale authored inputs cannot
/// evade publication even if `report.bindings_digest` is tampered with.
fn check_declared_digests(
    inputs: &ValidateInputs,
    identity: &InterfaceIdentity,
) -> Result<(), String> {
    let canonical_bindings = inputs.bindings.as_ref().map(canonical_bindings_bytes);
    let actual_decl_digest =
        compute_declarations_digest(canonical_bindings.as_deref(), &inputs.authored);
    if actual_decl_digest != identity.declarations_digest {
        return Err(format!(
            "candidate declarations_digest {} for {} does not match current declarations/bindings \
             digest {actual_decl_digest}",
            identity.declarations_digest, identity.target_label
        ));
    }
    let expected_bindings_digest = bindings_digest(inputs).unwrap_or_default();
    if identity.bindings_digest != expected_bindings_digest {
        return Err(format!(
            "candidate bindings_digest {:?} for {} does not match supplied --bindings digest {:?}",
            identity.bindings_digest, identity.target_label, expected_bindings_digest
        ));
    }
    Ok(())
}

/// The candidate that the authored interface alone gives on the drawn cell and
/// the circuit, without what the checks of its children and its wiring add.
fn authored_candidate(block: &Block<'_>) -> Result<PhysicalInterface, String> {
    let mut expected = match &block.inputs.authored {
        AuthoredInput::Decoded(authored) => (**authored).clone(),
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
    if let Some(unsupported) = fill_versions(&mut expected).into_iter().next() {
        return Err(unsupported);
    }
    expected.identity = MessageField::some(block.identity.clone());
    let mut boundary_entries = Vec::new();
    if !check_and_fill_authored_boundary(
        &mut expected,
        block.bounds,
        &block.groups,
        &block.ports,
        &mut boundary_entries,
    ) {
        return Err(first_message(
            boundary_entries,
            "authored physical interface does not match cell bounds or circuit",
        ));
    }
    normalize(&expected)
        .map_err(|e| format!("authored physical interface failed normalization: {e}"))
}

/// Independently re-verifies the published outline, ports and port groups
/// against the drawn cell bounds and the circuit's top module.
fn check_published_boundary(
    block: &Block<'_>,
    published: &PhysicalInterface,
) -> Result<(), String> {
    let bounds = block.bounds;
    if published.outline.as_option() != Some(&proto_rect(bounds)) {
        return Err(format!(
            "published outline {:?} does not match drawn cell bounding box {bounds}",
            published.outline.as_option()
        ));
    }
    let actual_port_names: Vec<&str> = published.ports.iter().map(|p| p.name.as_str()).collect();
    let expected_port_names: Vec<&str> = block.ports.iter().map(|p| p.name.as_str()).collect();
    if actual_port_names != expected_port_names {
        return Err(format!(
            "published ports {actual_port_names:?} do not match schematic ports \
             {expected_port_names:?}"
        ));
    }
    for (p, exp) in published.ports.iter().zip(&block.ports) {
        if p.group != exp.group {
            return Err(format!(
                "published port `{}` group {:?} does not match schematic group {:?}",
                p.name, p.group, exp.group
            ));
        }
    }
    let actual_groups = group_members(&published.port_groups);
    let expected_groups = group_members(&block.groups);
    if actual_groups != expected_groups {
        return Err(format!(
            "published port_groups {actual_groups:?} do not match schematic port_groups \
             {expected_groups:?}"
        ));
    }
    Ok(())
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

/// Checks that the published interface is `expected`, the authored one, with the
/// `can_leave_open`s that the report derives and the `connect` choices that its
/// whole forwards inherit.
fn check_published_declarations(
    block: &Block<'_>,
    published: &PhysicalInterface,
    mut expected: PhysicalInterface,
) -> Result<(), String> {
    if let Some(derived_open) =
        extract_derived_can_leave_open(&block.inputs.report, &expected.ports)?
    {
        for port in &mut expected.ports {
            if let Some(&val) = derived_open.get(port.name.as_str()) {
                port.can_leave_open = val;
            }
        }
    }
    resolve_whole_forward_connects(
        &mut expected,
        &block.children.field_by_instance,
        &block.children.validated,
    );
    if canonical_bytes(published).map_err(|e| e.to_string())?
        != canonical_bytes(&expected).map_err(|e| e.to_string())?
    {
        return Err(format!(
            "published interface for {} does not match normalized authored declarations",
            block.identity.target_label
        ));
    }
    Ok(())
}

/// Checks the bindings' ports and open pins against the circuit, and that each
/// child's port left open via `no_connect()` may be.
fn check_bindings(block: &Block<'_>, bindings: &SchematicBindings) -> Result<(), String> {
    let mut binding_entries = Vec::new();
    if !check_bindings_match_circuit(block.module, &block.groups, bindings, &mut binding_entries) {
        return Err(first_message(
            binding_entries,
            "SchematicBindings do not match circuit top module",
        ));
    }
    let children = block.children;
    for ib in &bindings.instances {
        if ib.open_pins.is_empty() || !block.placed.instances.contains_key(ib.name.as_str()) {
            continue;
        }
        if let Some(&child_field) = children.field_by_instance.get(ib.name.as_str())
            && let Some(vc) = children.validated.get(child_field)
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
    Ok(())
}

/// Checks the published whole forwards, sites and guarantees against the placed
/// children and the drawn metal.
fn check_published_sites(block: &Block<'_>, published: &PhysicalInterface) -> Result<(), String> {
    let Block {
        inputs,
        placed,
        children,
        circuit,
        ..
    } = *block;
    let whole_forward_violations = validate_whole_forwards(
        published,
        placed,
        &children.field_by_instance,
        &children.validated,
        Some(&circuit.connections),
        true,
    );
    if let Some((_, first_err)) = whole_forward_violations.into_iter().next() {
        return Err(first_err);
    }
    let valid_metals: BTreeSet<&str> = inputs.pdk_rules.metals.iter().map(String::as_str).collect();
    let ref_violations = validate_site_and_origin_references(
        published,
        &valid_metals,
        placed,
        &children.field_by_instance,
        &children.validated,
        Some(&circuit.connections),
    );
    if let Some((_, _, _, first_err)) = ref_violations.into_iter().next() {
        return Err(first_err);
    }
    let SiteMetalCoverage {
        violations: support_violations,
        support_by_site,
    } = validate_site_metal_coverage(
        published,
        &inputs.tree,
        placed,
        &children.field_by_instance,
        &children.validated,
        Some(&circuit.connections),
    );
    if let Some((_, _, _, first_err)) = support_violations.into_iter().next() {
        return Err(first_err);
    }
    let mut check_entries = Vec::new();
    if !check_local_guarantees(
        published,
        &inputs.tree,
        block.bounds,
        &support_by_site,
        &inputs.pdk_rules,
        &mut check_entries,
    ) {
        let violated = EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED);
        return Err(first_message(
            check_entries.into_iter().filter(|e| e.status == violated),
            "published guarantee failed verification",
        ));
    }
    Ok(())
}
