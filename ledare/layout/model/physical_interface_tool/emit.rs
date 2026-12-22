// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `emit`: writes a block's candidate interface and its report, also where a check
//! fails.

use std::collections::BTreeSet;

use buffa::{EnumValue, Message, MessageField};
use cell_box::bbox;
use cell_tree::Tree;
use circuit_rust_proto::ledare::{Module, Package};
use declarations_rust_proto::ledare::procedural::SchematicBindings;
use external_wiring::{ExternalWiringInput, PlacedChildInput, check_external_wiring};
use geometry::Rect;
use pdk_rust_proto::ledare::Pdk;
use physical_interface::drawing_bindings::bind_authored_sites_to_drawing_bindings;
use physical_interface::{
    FORMAT_VERSION, PdkInterfaceRules, PlacedChildInstances, SEMANTICS_VERSION, interface_digest,
    normalize, placed_child_instances, project_external_gds, proto_rect, sha256_hex,
    tree_fingerprints, validate_drawing_bindings, validate_pdk_descriptor_rules,
    validate_structure,
};
use physical_interface_rust_proto::ledare::{
    ChildInterfaceDigest, DrawingBindings, InterfaceCheckEntry, InterfaceCheckEntryKind,
    InterfaceCheckStatus, InterfaceDiagnostic, InterfaceIdentity, InterfacePort, InterfaceReport,
    PhysicalInterface, PortGroup,
};

use crate::children::BoundChildren;
use crate::circuit::{
    CircuitInstances, build_ports_and_groups, check_and_fill_authored_boundary, find_top_module,
};
use crate::declarations::{canonical_bindings_bytes, compute_declarations_digest, fill_versions};
use crate::emit_children::{Occurrences, bind_children, validate_children};
use crate::entries::{Findings, violated_entry};
use crate::guarantees::check_local_guarantees;
use crate::inputs::{
    Arguments, AuthoredInput, check_library_pdk, decoded, read_authored, read_bytes, read_tree,
    write_bytes,
};
use crate::sites::{
    SiteMetalCoverage, SiteViolation, validate_site_and_origin_references,
    validate_site_metal_coverage,
};
use crate::whole_forwards::{resolve_whole_forward_connects, validate_whole_forwards};

const FLAGS: [&str; 11] = [
    "--cells",
    "--circuit",
    "--pdk-descriptor",
    "--target-label",
    "--pdk",
    "--bindings",
    "--drawing-bindings",
    "--bound-drawing-bindings",
    "--authored-interface",
    "--candidate",
    "--report",
];

/// What `emit` is given, read and decoded, with the digests of it.
pub(super) struct EmitInputs {
    arguments: Arguments,
    target_label: String,
    pub(super) pdk_name: String,
    candidate_path: String,
    report_path: String,
    pub(super) tree: Tree,
    package: Package,
    circuit_digest: String,
    pdk: Pdk,
    pub(super) pdk_rules: PdkInterfaceRules,
    pub(super) bindings: Option<SchematicBindings>,
    /// Empty without `--bindings`.
    bindings_digest: String,
    authored: AuthoredInput,
    declarations_digest: String,
    /// Whether the interface is checked: under `--checked`, or where it is
    /// authored.
    pub(super) checked: bool,
}

impl EmitInputs {
    fn read(args: &[String]) -> Result<Self, String> {
        let arguments = Arguments::parse("emit", &FLAGS, &["--checked", "--derive-outline"], args)?;
        let cells_path = arguments.required("--cells")?;
        let circuit_path = arguments.required("--circuit")?;
        let pdk_desc_path = arguments.required("--pdk-descriptor")?;
        let target_label = arguments.required("--target-label")?.to_string();
        let pdk_name = arguments.required("--pdk")?.to_string();
        let candidate_path = arguments.required("--candidate")?.to_string();
        let report_path = arguments.required("--report")?.to_string();

        let tree = read_tree(cells_path)?;
        check_library_pdk(&tree, cells_path, &pdk_name)?;
        let circuit_bytes = read_bytes(circuit_path)?;
        let package = decoded::<Package>(&circuit_bytes, circuit_path)?;
        let pdk_desc_bytes = read_bytes(pdk_desc_path)?;
        let pdk = decoded::<Pdk>(&pdk_desc_bytes, pdk_desc_path)?;
        let bindings = match arguments.optional("--bindings") {
            Some(path) => Some(decoded::<SchematicBindings>(
                &read_bytes(path)?,
                "--bindings",
            )?),
            None => None,
        };
        let authored = read_authored(&arguments)?;

        let canonical_bindings = bindings.as_ref().map(canonical_bindings_bytes);
        let pdk_rules = validate_pdk_descriptor_rules(&pdk_desc_bytes, &pdk_name)
            .map_err(|e| format!("{pdk_desc_path}: {e}"))?;
        Ok(EmitInputs {
            target_label,
            pdk_name,
            candidate_path,
            report_path,
            tree,
            package,
            circuit_digest: sha256_hex(&circuit_bytes),
            pdk,
            pdk_rules,
            bindings,
            bindings_digest: canonical_bindings
                .as_deref()
                .map(sha256_hex)
                .unwrap_or_default(),
            declarations_digest: compute_declarations_digest(
                canonical_bindings.as_deref(),
                &authored,
            ),
            checked: arguments.has_switch("--checked")
                || !matches!(authored, AuthoredInput::Absent),
            authored,
            arguments,
        })
    }
}

/// The block whose interface is emitted, as drawn and as in the circuit.
pub(super) struct Parent<'a> {
    bounds: Rect,
    cell_fingerprint: String,
    pub(super) placed: PlacedChildInstances,
    pub(super) package_top: &'a str,
    pub(super) module: &'a Module,
    pub(super) circuit: CircuitInstances<'a>,
    /// The port groups and ports of `module`, with a site for each drawn pin.
    pub(super) groups: Vec<PortGroup>,
    ports: Vec<InterfacePort>,
}

impl<'a> Parent<'a> {
    fn of(inputs: &'a EmitInputs) -> Result<Self, String> {
        let tree = &inputs.tree;
        let bounds = bbox(tree).map_err(|e| e.to_string())?;
        let prints = tree_fingerprints(tree).map_err(|e| e.to_string())?;
        let cell_fingerprint = prints
            .first()
            .cloned()
            .ok_or_else(|| "tree has no top cell".to_string())?;
        let placed = placed_child_instances(tree, &prints);
        let module = find_top_module(&inputs.package)?;
        let (groups, ports) = build_ports_and_groups(module, tree)?;
        Ok(Parent {
            bounds,
            cell_fingerprint,
            placed,
            package_top: &inputs.package.top,
            module,
            circuit: CircuitInstances::of(module),
            groups,
            ports,
        })
    }

    /// The interface that the drawing and the circuit alone give, unchecked: a
    /// site for each drawn pin and no policy.
    fn unchecked_interface(&self, identity: &InterfaceIdentity) -> PhysicalInterface {
        let mut identity = identity.clone();
        identity.unchecked = true;
        PhysicalInterface {
            format_version: FORMAT_VERSION,
            semantics_version: SEMANTICS_VERSION,
            identity: MessageField::some(identity),
            outline: MessageField::some(proto_rect(self.bounds)),
            port_groups: self.groups.clone(),
            ports: self.ports.clone(),
            ..Default::default()
        }
    }
}

/// All that a candidate is checked against but its drawing bindings.
#[derive(Clone, Copy)]
struct Block<'a> {
    inputs: &'a EmitInputs,
    parent: &'a Parent<'a>,
    children: &'a BoundChildren<'a>,
}

/// `--drawing-bindings`: its bytes, and what they decode to where that fits the
/// drawn cell.
struct RawDrawingBindings {
    bytes: Vec<u8>,
    valid: Option<DrawingBindings>,
}

pub(super) fn run_emit(args: &[String]) -> Result<(), String> {
    let inputs = EmitInputs::read(args)?;
    // External GDS top cell always produces an unchecked projection.
    if inputs.tree.external(0).is_some() {
        return emit_external_gds(&inputs);
    }
    let child_inputs = inputs.arguments.sorted_children()?;
    let parent = Parent::of(&inputs)?;
    let mut findings = Findings::new();

    let raw_db = read_drawing_bindings(&inputs, &mut findings)?;
    let occurrences = Occurrences::find(&inputs, &parent, &child_inputs, &mut findings);
    let (validated, child_digests) =
        validate_children(&inputs, &child_inputs, &occurrences, &mut findings)?;
    let children = bind_children(
        &parent,
        &child_inputs,
        occurrences,
        validated,
        &mut findings,
    );

    let identity = identity(&inputs, &parent, child_digests);
    let (candidate, passed) = match &inputs.authored {
        AuthoredInput::Decoded(authored) => {
            let candidate = checked_candidate(
                (**authored).clone(),
                &identity,
                &Block {
                    inputs: &inputs,
                    parent: &parent,
                    children: &children,
                },
                raw_db.as_ref().and_then(|db| db.valid.as_ref()),
                &mut findings,
            );
            (candidate, findings.ok)
        }
        _ if inputs.checked => (
            failed_candidate(&inputs, &parent, &identity, &mut findings),
            false,
        ),
        _ => (
            legacy_candidate(&inputs, &parent, &identity, &mut findings),
            false,
        ),
    };
    let summary = if passed {
        "checked physical interface passed"
    } else if inputs.checked {
        "checked physical interface failed; inspect report entries"
    } else {
        "unmigrated legacy projection (unchecked)"
    };

    let report = InterfaceReport {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        identity: candidate.identity.clone(),
        passed,
        checked: inputs.checked,
        summary: summary.to_string(),
        entries: findings.entries,
        candidate_digest: interface_digest(&candidate),
        bindings_digest: inputs.bindings_digest.clone(),
        ..Default::default()
    };
    write_candidate_and_report(&inputs, &candidate, &report)?;
    write_bound_drawing_bindings(&inputs, &candidate, raw_db.as_ref())
}

fn write_candidate_and_report(
    inputs: &EmitInputs,
    candidate: &PhysicalInterface,
    report: &InterfaceReport,
) -> Result<(), String> {
    write_bytes(&inputs.candidate_path, &candidate.encode_to_vec())?;
    write_bytes(&inputs.report_path, &report.encode_to_vec())
}

/// Emits an external GDS top cell's unchecked projection.
fn emit_external_gds(inputs: &EmitInputs) -> Result<(), String> {
    let (mut iface, mut report) =
        project_external_gds(&inputs.tree, &inputs.target_label, &inputs.pdk_name)
            .map_err(|e| e.to_string())?;
    for id in [
        iface.identity.as_option_mut(),
        report.identity.as_option_mut(),
    ]
    .into_iter()
    .flatten()
    {
        id.pdk_rules_digest = inputs.pdk_rules.digest.clone();
        id.circuit_digest = inputs.circuit_digest.clone();
        id.declarations_digest = inputs.declarations_digest.clone();
        id.bindings_digest = inputs.bindings_digest.clone();
    }
    report.candidate_digest = interface_digest(&iface);
    report.bindings_digest = inputs.bindings_digest.clone();
    write_candidate_and_report(inputs, &iface, &report)
}

/// Validates the optional `--drawing-bindings` sidecar against the drawn cell
/// tree without copying any drawing provenance into `PhysicalInterface`. One
/// that doesn't fit fails a checked interface's report, and `emit` itself on an
/// unchecked one.
fn read_drawing_bindings(
    inputs: &EmitInputs,
    findings: &mut Findings,
) -> Result<Option<RawDrawingBindings>, String> {
    let Some(path) = inputs.arguments.optional("--drawing-bindings") else {
        if inputs
            .arguments
            .optional("--bound-drawing-bindings")
            .is_some()
        {
            return Err("--bound-drawing-bindings requires --drawing-bindings".to_string());
        }
        return Ok(None);
    };
    let bytes = read_bytes(path)?;
    let validation = decoded::<DrawingBindings>(&bytes, path).and_then(|db| {
        validate_drawing_bindings(&db, &inputs.tree)
            .map(|()| db)
            .map_err(|e| e.to_string())
    });
    let valid = match validation {
        Ok(db) => Some(db),
        Err(err) if inputs.checked => {
            findings.violate_declaration(
                "drawing_bindings:validate",
                "drawing_bindings",
                format!("drawing bindings validation failed: {err}"),
            );
            None
        }
        Err(err) => return Err(format!("--drawing-bindings: {err}")),
    };
    Ok(Some(RawDrawingBindings { bytes, valid }))
}

fn identity(
    inputs: &EmitInputs,
    parent: &Parent<'_>,
    child_interfaces: Vec<ChildInterfaceDigest>,
) -> InterfaceIdentity {
    InterfaceIdentity {
        target_label: inputs.target_label.clone(),
        pdk: inputs.pdk_name.clone(),
        pdk_rules_digest: inputs.pdk_rules.digest.clone(),
        circuit_digest: inputs.circuit_digest.clone(),
        top_cell: inputs.tree.library().top.clone(),
        cell_fingerprint: parent.cell_fingerprint.clone(),
        declarations_digest: inputs.declarations_digest.clone(),
        child_interfaces,
        unchecked: !inputs.checked,
        bindings_digest: inputs.bindings_digest.clone(),
        ..Default::default()
    }
}

/// The candidate of the authored interface `authored`, with every check of it.
fn checked_candidate(
    authored: PhysicalInterface,
    identity: &InterfaceIdentity,
    block: &Block<'_>,
    raw_db: Option<&DrawingBindings>,
    findings: &mut Findings,
) -> PhysicalInterface {
    let Block {
        inputs,
        parent,
        children,
    } = *block;
    let (mut candidate, structure_ok) = structured_candidate(authored, identity, parent, findings);
    // The external wiring is checked where all that it rests on is sound.
    let sound = findings.ok;

    check_child_references(&mut candidate, structure_ok, block, findings);
    let SiteMetalCoverage {
        violations: support_violations,
        support_by_site,
    } = validate_site_metal_coverage(
        &candidate,
        &inputs.tree,
        &parent.placed,
        &children.field_by_instance,
        &children.validated,
        Some(&parent.circuit.connections),
    );
    violate_sites(findings, "site_metal_support", support_violations);
    findings.check(|entries| {
        check_local_guarantees(
            &candidate,
            &inputs.tree,
            parent.bounds,
            &support_by_site,
            &inputs.pdk_rules,
            entries,
        )
    });
    if let Some(raw_db) = raw_db
        && sound
    {
        findings.check(|entries| run_external_wiring_gate(&mut candidate, block, raw_db, entries));
    }
    candidate
}

/// `authored` with `identity`, the drawn outline and the circuit's groups where
/// it leaves them out, normalized, and whether its structure is valid.
fn structured_candidate(
    mut authored: PhysicalInterface,
    identity: &InterfaceIdentity,
    parent: &Parent<'_>,
    findings: &mut Findings,
) -> (PhysicalInterface, bool) {
    let unsupported = fill_versions(&mut authored);
    let version_ok = unsupported.is_empty();
    if !version_ok {
        findings.violate(InterfaceCheckEntry {
            key: "structure:version".to_string(),
            kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION),
            status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
            diagnostics: unsupported
                .into_iter()
                .map(|message| InterfaceDiagnostic {
                    message,
                    rule: "version".to_string(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        });
    }

    authored.identity = MessageField::some(identity.clone());
    findings.check(|entries| {
        check_and_fill_authored_boundary(
            &mut authored,
            parent.bounds,
            &parent.groups,
            &parent.ports,
            entries,
        )
    });
    let candidate = match normalize(&authored) {
        Ok(norm) => norm,
        Err(err) => {
            findings.violate_declaration("structure:normalize", "structure", err.to_string());
            return (authored, false);
        }
    };
    if !version_ok {
        return (candidate, false);
    }
    match validate_structure(&candidate) {
        Ok(()) => (candidate, true),
        Err(err) => {
            findings.violate_declaration("structure:validate", "structure", err.to_string());
            (candidate, false)
        }
    }
}

/// Checks what the candidate says of the placed children, its ports that forward
/// a child's whole, and the origins of its sites and requirements, and fills in
/// the `connect` choices that it inherits where the former and its structure are
/// valid.
fn check_child_references(
    candidate: &mut PhysicalInterface,
    structure_ok: bool,
    block: &Block<'_>,
    findings: &mut Findings,
) {
    let Block {
        inputs,
        parent,
        children,
    } = *block;
    let whole_forward_violations = validate_whole_forwards(
        candidate,
        &parent.placed,
        &children.field_by_instance,
        &children.validated,
        Some(&parent.circuit.connections),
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
        findings.violate(entry);
    }
    if whole_forwards_ok && structure_ok {
        resolve_whole_forward_connects(candidate, &children.field_by_instance, &children.validated);
    }
    let valid_metals: BTreeSet<&str> = inputs.pdk_rules.metals.iter().map(String::as_str).collect();
    let ref_violations = validate_site_and_origin_references(
        candidate,
        &valid_metals,
        &parent.placed,
        &children.field_by_instance,
        &children.validated,
        Some(&parent.circuit.connections),
    );
    violate_sites(findings, "reference", ref_violations);
}

/// Fails the report with an entry for each of `violations`, by the rule `rule`.
fn violate_sites(findings: &mut Findings, rule: &str, violations: Vec<SiteViolation>) {
    for (key, port, site_key, msg) in violations {
        let mut entry = violated_entry(
            key,
            InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
            rule,
            msg,
        );
        entry.port = port;
        entry.site_key = site_key;
        findings.violate(entry);
    }
}

/// Runs the external wiring component graph, attachment checks, `connect`
/// policy coverage gate, `can_leave_open` derivation, and `no_connect()`
/// enforcement, applying derived `can_leave_open` values to `candidate.ports`
/// and appending deterministic entries to `entries`.
fn run_external_wiring_gate(
    candidate: &mut PhysicalInterface,
    block: &Block<'_>,
    raw_db: &DrawingBindings,
    entries: &mut Vec<InterfaceCheckEntry>,
) -> bool {
    let Block {
        inputs,
        parent,
        children,
    } = *block;
    let mut open_pins: BTreeSet<(String, String)> = BTreeSet::new();
    if let Some(b) = inputs.bindings.as_ref() {
        for ib in &b.instances {
            for open in &ib.open_pins {
                open_pins.insert((ib.name.clone(), open.pin.clone()));
            }
        }
    }
    let mut placed_children: Vec<PlacedChildInput<'_>> = Vec::new();
    for (&inst_name, &child_field) in &children.field_by_instance {
        if let (Some(embedded), Some(validated)) = (
            parent.placed.instances.get(inst_name),
            children.validated.get(child_field),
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
        tree: &inputs.tree,
        pdk: &inputs.pdk,
        drawing_bindings: raw_db,
        top_module: parent.module,
        open_pins: &open_pins,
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

/// The candidate of a checked interface whose authored one is missing or
/// doesn't decode: what the drawing and the circuit give, marked unchecked.
fn failed_candidate(
    inputs: &EmitInputs,
    parent: &Parent<'_>,
    identity: &InterfaceIdentity,
    findings: &mut Findings,
) -> PhysicalInterface {
    if let AuthoredInput::Undecodable { error, .. } = &inputs.authored {
        findings.violate_declaration(
            "structure:decode",
            "decode",
            format!("failed to decode authored physical interface: {error}"),
        );
    } else {
        findings.violate_declaration(
            "structure:authored",
            "authored",
            "checked physical interface requires --authored-interface".to_string(),
        );
    }
    let base = parent.unchecked_interface(identity);
    normalize(&base).unwrap_or(base)
}

/// The candidate of a block that is neither checked nor authored: what the
/// drawing and the circuit give.
fn legacy_candidate(
    inputs: &EmitInputs,
    parent: &Parent<'_>,
    identity: &InterfaceIdentity,
    findings: &mut Findings,
) -> PhysicalInterface {
    let base = parent.unchecked_interface(identity);
    let candidate = match normalize(&base) {
        Ok(norm) => norm,
        Err(err) => {
            findings.violate_declaration("structure:normalize", "structure", err.to_string());
            base
        }
    };
    findings.entries.push(InterfaceCheckEntry {
        key: format!("legacy:{}", inputs.tree.library().top),
        kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION),
        status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_UNCHECKED),
        ..Default::default()
    });
    candidate
}

/// Writes `--bound-drawing-bindings`, if asked for: the drawing bindings with
/// the candidate's authored sites on a checked interface, and as given on an
/// unchecked one or where they don't fit the drawn cell.
fn write_bound_drawing_bindings(
    inputs: &EmitInputs,
    candidate: &PhysicalInterface,
    raw_db: Option<&RawDrawingBindings>,
) -> Result<(), String> {
    let (Some(bound_path), Some(raw_db)) = (
        inputs.arguments.optional("--bound-drawing-bindings"),
        raw_db,
    ) else {
        return Ok(());
    };
    let Some(valid) = &raw_db.valid else {
        return write_bytes(bound_path, &raw_db.bytes);
    };
    let bound_db = if inputs.checked {
        bind_authored_sites_to_drawing_bindings(valid, candidate, &inputs.tree)
    } else {
        valid.clone()
    };
    write_bytes(bound_path, &bound_db.encode_to_vec())
}
