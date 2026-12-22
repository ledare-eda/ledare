// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The placed children of the block that `emit` is run for: whether the circuit,
//! the [`SchematicBindings`] and the drawn cell agree on its instances, and
//! whether each is drawn as the checked child that it is bound to.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use buffa::EnumValue;
use declarations_rust_proto::ledare::procedural::SchematicBindings;
use physical_interface_rust_proto::ledare::{
    ChildInterfaceDigest, InterfaceCheckEntry, InterfaceCheckEntryKind, InterfaceCheckStatus,
    InterfaceDiagnostic,
};

use crate::children::{BoundChildren, ValidatedChild, embedded_mismatches, validate_checked_child};
use crate::circuit::check_bindings_match_circuit;
use crate::emit::{EmitInputs, Parent};
use crate::entries::Findings;
use crate::inputs::ChildInput;

/// Which child each instance is bound to, and which children are consumed.
#[derive(Default)]
pub(super) struct Occurrences<'a> {
    /// The child field of each bound instance of a checked block, also of those
    /// that only the circuit or only the drawn cell has.
    field_by_instance: BTreeMap<&'a str, &'a str>,
    /// The child fields of placed or bound occurrences. A declared child that
    /// is none of them neither fails emission nor enters `child_interfaces`.
    placed_fields: BTreeSet<&'a str>,
}

impl<'a> Occurrences<'a> {
    /// Finds them. On a checked block, checks the top cell and the instances'
    /// names, and holds the bindings to the circuit and all three, circuit,
    /// drawn cell and bindings, to the same instances.
    pub(super) fn find(
        inputs: &'a EmitInputs,
        parent: &Parent<'_>,
        children: &[&'a ChildInput],
        findings: &mut Findings,
    ) -> Self {
        let placed = &parent.placed;
        let mut out = Occurrences::default();
        match (inputs.checked, inputs.bindings.as_ref()) {
            (true, Some(b)) => {
                check_top_cell_and_names(inputs, parent, findings);
                findings.check(|entries| {
                    check_bindings_match_circuit(parent.module, &parent.groups, b, entries)
                });
                out.bind(b, inputs, parent, findings);
            }
            (true, None) => {
                check_top_cell_and_names(inputs, parent, findings);
                if !parent.circuit.all.is_empty()
                    || !placed.instances.is_empty()
                    || !placed.duplicates.is_empty()
                {
                    findings.violate_declaration(
                        "child:bindings_missing",
                        "child_bindings",
                        "checked hierarchical block requires --bindings to verify placed child \
                         instances"
                            .to_string(),
                    );
                }
            }
            (false, Some(b)) => {
                for ib in &b.instances {
                    if !ib.child_field.is_empty() && placed.instances.contains_key(ib.name.as_str())
                    {
                        out.placed_fields.insert(ib.child_field.as_str());
                    }
                }
            }
            (false, None) => {
                if !placed.instances.is_empty() {
                    out.placed_fields
                        .extend(children.iter().map(|c| c.field.as_str()));
                }
            }
        }
        out
    }

    /// Binds each instance of `bindings` that the circuit or the drawn cell has,
    /// and checks that all three have the same instances.
    fn bind(
        &mut self,
        bindings: &'a SchematicBindings,
        inputs: &EmitInputs,
        parent: &Parent<'_>,
        findings: &mut Findings,
    ) {
        let top = &inputs.tree.library().top;
        let mut bound_seen: BTreeSet<&str> = BTreeSet::new();
        for ib in &bindings.instances {
            if !bound_seen.insert(ib.name.as_str()) {
                findings.violate_occurrence(
                    format!("bindings:duplicate_instance:{}", ib.name),
                    "child_bindings",
                    format!("duplicate instance `{}` in SchematicBindings", ib.name),
                );
                continue;
            }
            let in_circuit = parent.circuit.module_by_name.contains_key(ib.name.as_str());
            if !in_circuit {
                findings.violate_occurrence(
                    format!("bindings:phantom_instance:{}", ib.name),
                    "child_bindings",
                    format!(
                        "SchematicBindings names phantom instance `{}` not present in circuit top \
                         module `{}`",
                        ib.name, parent.module.name
                    ),
                );
            }
            let in_tree = parent.placed.instances.contains_key(ib.name.as_str());
            if !in_tree {
                findings.violate_occurrence(
                    format!("child:unplaced:{}", ib.name),
                    "child_bindings",
                    format!(
                        "SchematicBindings instance `{}` is not placed as a non-subcell instance \
                         in drawn cell `{top}`",
                        ib.name
                    ),
                );
            }
            if ib.child_field.is_empty() {
                findings.violate_occurrence(
                    format!("child:instance:{}", ib.name),
                    "child_bindings",
                    format!(
                        "placed instance `{}` has an empty child_field in SchematicBindings",
                        ib.name
                    ),
                );
                continue;
            }
            if in_circuit || in_tree {
                self.field_by_instance
                    .insert(ib.name.as_str(), ib.child_field.as_str());
                self.placed_fields.insert(ib.child_field.as_str());
            }
        }
        for inst in parent.circuit.all {
            if !bound_seen.contains(inst.name.as_str()) {
                findings.violate_occurrence(
                    format!("child:unbound:{}", inst.name),
                    "child_bindings",
                    format!(
                        "circuit instance `{}` (module `{}`) is missing from SchematicBindings",
                        inst.name, inst.module
                    ),
                );
            }
        }
        for placed_name in parent.placed.instances.keys() {
            if !bound_seen.contains(placed_name.as_str()) {
                findings.violate_occurrence(
                    format!("child:unexpected_placed:{placed_name}"),
                    "child_bindings",
                    format!(
                        "drawn cell `{top}` places unexpected non-subcell instance \
                         `{placed_name}` not declared in SchematicBindings"
                    ),
                );
            }
        }
    }
}

/// Checks that the circuit's top module is the drawn top cell, and that neither
/// has two instances of one name.
fn check_top_cell_and_names(inputs: &EmitInputs, parent: &Parent<'_>, findings: &mut Findings) {
    let top = &inputs.tree.library().top;
    let module = &parent.module.name;
    if parent.package_top != top || module != top {
        findings.violate_declaration(
            "bindings:top_cell",
            "bindings",
            format!(
                "circuit top module {module:?} (package.top {:?}) does not match drawn cell \
                 library top {top:?}",
                parent.package_top
            ),
        );
    }
    for dup in parent.circuit.duplicates.iter().collect::<BTreeSet<_>>() {
        findings.violate_occurrence(
            format!("circuit:duplicate_instance:{dup}"),
            "child_bindings",
            format!("circuit top module `{module}` declares duplicate instance `{dup}`"),
        );
    }
    for dup in &parent.placed.duplicates {
        findings.violate_occurrence(
            format!("child:duplicate_placed:{dup}"),
            "child_bindings",
            format!("drawn cell `{top}` places duplicate non-subcell instance `{dup}`"),
        );
    }
}

/// Validates each consumed child of `children`, and returns the valid ones by
/// field with their digests in the order of `children`. One that isn't valid
/// fails a checked interface's report, and `emit` itself on an unchecked one.
pub(super) fn validate_children<'a>(
    inputs: &EmitInputs,
    children: &[&'a ChildInput],
    occurrences: &Occurrences<'_>,
    findings: &mut Findings,
) -> Result<(HashMap<&'a str, ValidatedChild>, Vec<ChildInterfaceDigest>), String> {
    let mut validated: HashMap<&str, ValidatedChild> = HashMap::new();
    let mut digests: Vec<ChildInterfaceDigest> = Vec::new();
    for &child in children {
        if !occurrences.placed_fields.contains(child.field.as_str()) {
            continue;
        }
        let entry = |status: InterfaceCheckStatus| InterfaceCheckEntry {
            key: format!("child:{}", child.field),
            kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE),
            status: EnumValue::from(status),
            occurrence_path: child.field.clone(),
            ..Default::default()
        };
        match validate_checked_child(child, &inputs.pdk_name, &inputs.pdk_rules.digest) {
            Ok((valid, digest)) => {
                validated.insert(child.field.as_str(), valid);
                if inputs.checked {
                    findings
                        .entries
                        .push(entry(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_PASSED));
                }
                digests.push(digest);
            }
            Err(err) if inputs.checked => {
                let mut failed = entry(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED);
                failed.diagnostics = vec![InterfaceDiagnostic {
                    message: err,
                    rule: "child_interface".to_string(),
                    ..Default::default()
                }];
                findings.violate(failed);
            }
            Err(err) => return Err(err),
        }
    }
    Ok((validated, digests))
}

/// Checks each bound instance against the child of its field, and binds those
/// that the drawn cell places.
pub(super) fn bind_children<'a>(
    parent: &Parent<'_>,
    children: &[&ChildInput],
    occurrences: Occurrences<'a>,
    validated: HashMap<&'a str, ValidatedChild>,
    findings: &mut Findings,
) -> BoundChildren<'a> {
    let supplied_fields: BTreeSet<&str> = children.iter().map(|c| c.field.as_str()).collect();
    let mut missing_fields_reported: BTreeSet<&str> = BTreeSet::new();
    let mut field_by_instance = occurrences.field_by_instance;
    for (&inst_name, &child_field) in &field_by_instance {
        if !supplied_fields.contains(child_field) {
            if missing_fields_reported.insert(child_field) {
                findings.violate_occurrence(
                    format!("child:missing:{child_field}"),
                    "child_bindings",
                    format!(
                        "placed instance `{inst_name}` requires child field `{child_field}`, \
                         which was not supplied as a checked child binding"
                    ),
                );
            }
            continue;
        }
        let Some(validated_child) = validated.get(child_field) else {
            // Child validation already failed and recorded `child:<field>`.
            continue;
        };
        let expected_top_cell = &validated_child.top_cell;
        if let Some(&expected_mod) = parent.circuit.module_by_name.get(inst_name)
            && expected_top_cell != expected_mod
        {
            findings.violate_occurrence(
                format!("child:module:{inst_name}"),
                "child_bindings",
                format!(
                    "placed instance `{inst_name}` (module `{expected_mod}`) is bound to child \
                     field `{child_field}` whose drawn top cell is `{expected_top_cell}`"
                ),
            );
        }
        if let Some(embedded) = parent.placed.instances.get(inst_name) {
            for (kind, message) in
                embedded_mismatches(inst_name, child_field, embedded, validated_child)
            {
                findings.violate_occurrence(
                    format!("child:{kind}:{inst_name}"),
                    "child_embedded",
                    message,
                );
            }
        }
    }
    field_by_instance.retain(|&inst, _| parent.placed.instances.contains_key(inst));
    BoundChildren {
        field_by_instance,
        validated,
    }
}
