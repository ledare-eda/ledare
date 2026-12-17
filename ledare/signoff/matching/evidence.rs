// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A target's matching evidence (matching_evidence.proto): what its
//! matching report's action measured of its cell, the measurements alone,
//! which the action writes beside the report (`--evidence`,
//! matching_report.rs), for the matching reports of the blocks above it to
//! compare what they measure of its cell with (decisions/signoff.md, "A
//! matching report's action writes the target's matching evidence beside its
//! report, ...").
//!
//! The evidence is a projection of the same `Measurement` as the report
//! (`Measurement::evidence`): each group as measured, by its path and its
//! module's names, and each rule's value, limit, verdict and parts, the
//! quantities that its verdict depends on; none of the report's judgments,
//! whose a shortfall is, the waivers or the levels met. Beside them it says
//! what it is of, the target, the process and the cell by its fingerprint,
//! and what the measurement was made of beside the cell (`Provenance`),
//! each input a digest that a reader holding the same inputs derives again:
//! the circuit, bottom up by module (`circuit`), the PDK's descriptor and
//! matching configuration as the action read them (`digest`), and the
//! target's coverage (matching_scope.rs's `Scope::coverage`).

use std::collections::{HashMap, HashSet};

use buffa::{EnumValue, Message, MessageField};
use circuit_rust_proto::ledare::{Module, Package, module};
use matching_evidence_rust_proto::ledare::{
    MatchingCrossingEvidence, MatchingEvidence, MatchingGroupEvidence, MatchingPart,
    MatchingProvenance, MatchingRuleEvidence, matching_evidence, matching_part,
};
use matching_measures::Part;
use sha2::{Digest, Sha256};

use crate::{GroupResult, MeasuredRule, Measurement};

#[cfg(test)]
#[path = "evidence_tests.rs"]
mod tests;

/// Version both the encoding and measurement semantics. An older parent
/// may have remeasured a grandchild's wiring in the parent's network.
pub const FORMAT: u32 = 2;

/// What a measurement was made of beside the cell, each a SHA-256 digest in
/// lowercase hex (`MatchingProvenance`); each "" of a measurement that a
/// parent's report made again of a child's cell, which it checks against
/// nothing (report.rs's `reconstructed`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Provenance {
    /// The circuit of the cell's module and of each module that it places
    /// (`circuit`).
    pub circuit: String,
    /// The PDK's descriptor's bytes (`digest` of `DESCRIPTOR`).
    pub descriptor: String,
    /// The PDK's matching configuration's bytes, none where the action is
    /// given none (`digest` of `CONFIGURATION`).
    pub configuration: String,
    /// The target's coverage (`matching_scope::Scope::coverage`).
    pub coverage: String,
}

/// What evidence says that it is of beside what the measurement says: the
/// target by its repository-qualified label, the cell's fingerprint and
/// what the measurement was made of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub target: String,
    pub fingerprint: String,
    pub provenance: Provenance,
}

/// The kind of a digest of a PDK's descriptor.
pub const DESCRIPTOR: &str = "ledare.matching.descriptor";
/// The kind of a digest of a PDK's matching configuration.
pub const CONFIGURATION: &str = "ledare.matching.configuration";
/// The kind of a digest of a module and the modules that it places.
const MODULE: &str = "ledare.matching.module";

/// A SHA-256 digest of texts, each with its length before it, so that no
/// two sequences of texts run into the same bytes.
struct Digested(Sha256);

impl Digested {
    fn of(kind: &str) -> Digested {
        let mut digested = Digested(Sha256::new());
        digested.text(kind.as_bytes());
        digested.text(FORMAT.to_string().as_bytes());
        digested
    }

    fn text(&mut self, words: &[u8]) {
        self.0.update((words.len() as u64).to_le_bytes());
        self.0.update(words);
    }

    fn hex(self) -> String {
        (self.0.finalize().iter())
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }
}

/// The digest of `bytes`, of `kind` (`DESCRIPTOR`, `CONFIGURATION`), and of
/// the evidence's format.
pub fn digest(kind: &str, bytes: &[u8]) -> String {
    let mut digested = Digested::of(kind);
    digested.text(bytes);
    digested.hex()
}

/// The modules that `module` places, each once, in the order first placed.
fn placed(module: Option<&Module>) -> Vec<&str> {
    let Some(module::Body::Netlist(netlist)) = module.and_then(|m| m.body.as_ref()) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    (netlist.instances.iter())
        .map(|instance| instance.module.as_str())
        .filter(|name| seen.insert(*name))
        .collect()
}

/// The digest follows schematic instances, while matching looks up modules
/// by drawn cell name. Check each definition once so that a placement cannot
/// introduce a measurement input outside the digested module tree.
pub fn check_placements(tree: &cell_tree::Tree, package: &Package) -> Result<(), String> {
    let modules = crate::modules_of(package);
    for (at, cell) in tree.cells().iter().enumerate() {
        if cell.instances.is_empty() {
            continue;
        }
        let parent = tree.name(at);
        let instances: HashMap<_, _> = modules
            .get(parent)
            .and_then(|module| crate::netlist(module))
            .into_iter()
            .flat_map(|netlist| &netlist.instances)
            .map(|instance| (instance.name.as_str(), instance.module.as_str()))
            .collect();
        for placement in &cell.instances {
            let drawn = tree.name(placement.cell);
            if instances.get(placement.name.as_str()).copied() != Some(drawn) {
                return Err(format!(
                    "the drawing places {drawn} at {parent}/{}, but the circuit does not",
                    placement.name
                ));
            }
        }
    }
    Ok(())
}

/// The digest of the module `top` of `package` and of the modules that it
/// places, at any depth, bottom up: of each module, its message, its ports,
/// nets, devices with their classes, sizes and terminals' nets, instances
/// with their connections, and intents, and, for each module that it places,
/// that module's name and digest, in the order first placed; a module that
/// the package lacks by its name alone. A module of a name is the package's
/// last, as the check reads it. So two packages that hold one module tree
/// alike give it one digest, whatever else they hold, and a change of any
/// module below changes it. Walked on a stack of its own; a module below
/// itself is refused, as no circuit is.
pub fn circuit(package: &Package, top: &str) -> Result<String, String> {
    let modules: HashMap<&str, &Module> = (package.modules.iter())
        .map(|m| (m.name.as_str(), m))
        .collect();
    let mut below: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut done: HashMap<&str, String> = HashMap::new();
    let mut walking: HashSet<&str> = HashSet::from([top]);
    let mut stack: Vec<(&str, usize)> = vec![(top, 0)];
    while let Some((name, next)) = stack.pop() {
        let module = modules.get(name).copied();
        let children = below.entry(name).or_insert_with(|| placed(module));
        if let Some(&child) = children.get(next) {
            stack.push((name, next + 1));
            if done.contains_key(child) {
                continue;
            }
            if !walking.insert(child) {
                return Err(format!("the module {child} is placed below itself"));
            }
            stack.push((child, 0));
            continue;
        }
        let mut digested = Digested::of(MODULE);
        match module {
            None => {
                digested.text(b"absent");
                digested.text(name.as_bytes());
            }
            Some(module) => {
                digested.text(b"module");
                digested.text(&module.encode_to_vec());
            }
        }
        digested.text(children.len().to_string().as_bytes());
        for child in children.iter() {
            digested.text(child.as_bytes());
            digested.text(done[child].as_bytes());
        }
        walking.remove(name);
        done.insert(name, digested.hex());
    }
    Ok(done.remove(top).unwrap_or_default())
}

impl Measurement {
    /// The evidence of it, of the target and cell that `identity` names.
    pub fn evidence(&self, identity: &Identity) -> MatchingEvidence {
        let outcome = if self.error.is_empty() {
            matching_evidence::Outcome::MEASURED
        } else {
            matching_evidence::Outcome::FAILED
        };
        let provenance = &identity.provenance;
        MatchingEvidence {
            format: FORMAT,
            target: identity.target.clone(),
            pdk: self.pdk.clone(),
            cell: self.cell.clone(),
            fingerprint: identity.fingerprint.clone(),
            provenance: MessageField::some(MatchingProvenance {
                circuit: provenance.circuit.clone(),
                descriptor: provenance.descriptor.clone(),
                configuration: provenance.configuration.clone(),
                coverage: provenance.coverage.clone(),
                ..Default::default()
            }),
            outcome: EnumValue::from(outcome),
            error: self.error.clone(),
            groups: self.groups.iter().map(group).collect(),
            ..Default::default()
        }
    }
}

fn group(found: &GroupResult) -> MatchingGroupEvidence {
    MatchingGroupEvidence {
        path: found.path.clone(),
        module: found.module.clone(),
        level: found.level.clone(),
        members: found.members.clone(),
        unchecked: found.unchecked.clone(),
        frame: found.frame.clone(),
        rules: (found.rules.iter()).map(|r| rule(&r.measured)).collect(),
        ..Default::default()
    }
}

fn rule(found: &MeasuredRule) -> MatchingRuleEvidence {
    MatchingRuleEvidence {
        rule: found.rule.clone(),
        inapplicable: found.inapplicable.clone(),
        value: found.value,
        unit: found.unit.clone(),
        limit: found.limit,
        estimate: found.estimate.clone(),
        passed: found.passed,
        parts: (found.parts.iter())
            .map(|(name, part)| MatchingPart {
                name: name.clone(),
                amount: Some(match *part {
                    Part::Float(value) => matching_part::Amount::FloatValue(value),
                    Part::Int(value) => matching_part::Amount::IntValue(value),
                }),
                ..Default::default()
            })
            .collect(),
        crossings: (found.crossings.iter())
            .map(|(drawing, percent)| MatchingCrossingEvidence {
                drawing: drawing.clone(),
                percent: *percent,
                ..Default::default()
            })
            .collect(),
        detail: found.detail.clone(),
        namespace: found.namespace.clone(),
        ..Default::default()
    }
}
