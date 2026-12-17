// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a parent's matching check compares the groups of a placed block's
//! cell with, and takes the rules that it can't change from (reuse.rs): the
//! child's own measurement of its cell by itself, as its matching evidence
//! (matching_evidence.proto), given (`--child-evidence`, matching_report.rs)
//! or made again (report.rs's `reconstructed`), both read here alike
//! (decisions/signoff.md, "A parent compares a placed block's groups with the
//! block's own matching evidence, ...").
//!
//! Given evidence is checked before anything is read of it, in this order:
//! each file by itself (`bound`: its format, its target, cell and
//! fingerprint, its process, an outcome that it states and what it was
//! measured of), two of one target that disagree, and each bound to its
//! target, a direct child of the report's, whose index names the cell that
//! it is of; then, of a target whose cell the report places, what it was
//! measured of against what the report derives of its own inputs (`fresh`),
//! before its outcome, so that stale evidence is refused even where it
//! failed; then its outcome, a failure being the report's (report.rs); and
//! last its groups against those that the report finds below the placement
//! (`baseline`), which a failed measurement can't hold whole, each along
//! the frame that the report derives of the child's scope.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use matching_evidence_rust_proto::ledare::{
    MatchingEvidence, MatchingGroupEvidence, matching_evidence, matching_part,
};
use matching_measures::{Part, Parts};
use matching_scope::Scope;

use crate::MeasuredRule;
use crate::evidence::{FORMAT, Provenance};

#[cfg(test)]
#[path = "baselines_tests.rs"]
mod tests;

/// A child's matching evidence as given, with where it came from, as the
/// refusals name it (a path).
#[derive(Clone, Debug, PartialEq)]
pub struct Imported {
    pub source: String,
    pub evidence: MatchingEvidence,
}

/// The digests of `found`'s provenance, None where it gives none.
fn provenance(found: &MatchingEvidence) -> Option<Provenance> {
    let given = found.provenance.as_option()?;
    Some(Provenance {
        circuit: given.circuit.clone(),
        descriptor: given.descriptor.clone(),
        configuration: given.configuration.clone(),
        coverage: given.coverage.clone(),
    })
}

/// Why `given` is no evidence that a report on `pdk` reads, or None: of
/// another format, as a file that is no evidence, a report among them,
/// decodes; of no target, or no cell by its name and fingerprint; of
/// another process; of no outcome, or of one that its error contradicts;
/// or without what it was measured of.
fn refused(pdk: &str, given: &Imported) -> Option<String> {
    let (source, found) = (&given.source, &given.evidence);
    if found.format != FORMAT {
        return Some(format!(
            "{source} is no matching evidence of format {FORMAT}: its format is {}",
            found.format
        ));
    }
    let target = &found.target;
    if target.is_empty() {
        return Some(format!("{source} is matching evidence of no target"));
    }
    if found.cell.is_empty() || found.fingerprint.is_empty() {
        return Some(format!(
            "{source} gives {target}'s matching evidence without its cell's name or its \
             fingerprint"
        ));
    }
    if found.pdk != pdk {
        return Some(format!(
            "{source} is {target}'s matching evidence on {}, not on {pdk}",
            found.pdk
        ));
    }
    let stated = match found.outcome.as_known() {
        Some(matching_evidence::Outcome::MEASURED) => found.error.is_empty(),
        Some(matching_evidence::Outcome::FAILED) => !found.error.is_empty(),
        Some(matching_evidence::Outcome::OUTCOME_UNSPECIFIED) | None => false,
    };
    if !stated {
        return Some(format!(
            "{source} is {target}'s matching evidence of no outcome: neither measured \
             without an error nor failed with one"
        ));
    }
    let digests = provenance(found);
    let whole = digests.as_ref().is_some_and(|d| {
        [&d.circuit, &d.descriptor, &d.configuration, &d.coverage]
            .iter()
            .all(|digest| !digest.is_empty())
    });
    if !whole {
        return Some(format!(
            "{source} gives {target}'s matching evidence without what it was measured of"
        ));
    }
    None
}

/// The evidence of `target`'s direct children in `scope`, each by its
/// target's label, of `given`, the files as the report is given them, on
/// `pdk`; or why one is refused, in the order given: one that is no
/// evidence (`refused`); two of one target that disagree (alike, they are
/// one); evidence of a target that isn't a direct child of `target`, which
/// a target without a layout between them makes none (its parents' reports
/// reach the targets below it for the untested check alone), or of a child
/// without a layout; and stale evidence, of another cell than the one that
/// its target's index names. A child whose cell isn't placed is otherwise
/// left alone: its evidence measures nothing that the report places.
pub fn bound(
    pdk: &str,
    scope: &Scope,
    target: &str,
    given: &[Imported],
) -> Result<HashMap<String, Rc<Imported>>, String> {
    for found in given {
        if let Some(why) = refused(pdk, found) {
            return Err(why);
        }
    }
    let mut found: HashMap<String, Rc<Imported>> = HashMap::new();
    for next in given {
        let label = &next.evidence.target;
        match found.get(label) {
            Some(known) if known.evidence == next.evidence => {}
            Some(known) => {
                return Err(format!(
                    "{} and {} are two matching evidences of {label} that disagree",
                    known.source, next.source
                ));
            }
            None => {
                found.insert(label.clone(), Rc::new(next.clone()));
            }
        }
    }
    let Some(own) = scope.target(target) else {
        return Err(format!("{target} has no matching index"));
    };
    let children: HashSet<&str> = own.children.iter().map(String::as_str).collect();
    for next in given {
        let (source, label) = (&next.source, &next.evidence.target);
        if !children.contains(label.as_str()) {
            return Err(format!(
                "{source} is the matching evidence of {label}, which isn't a direct child \
                 of {target}"
            ));
        }
        let child = scope.target(label).expect("a child of the scope");
        let Some(cell) = &child.cell else {
            return Err(format!(
                "{source} is matching evidence of {label}, whose matching index names no \
                 layout"
            ));
        };
        let evidence = &next.evidence;
        if evidence.cell != cell.name || evidence.fingerprint != cell.fingerprint {
            return Err(format!(
                "{source} is stale: {label}'s matching evidence is of the cell {} drawn as {}, \
                 but its matching index names {} drawn as {}",
                evidence.cell, evidence.fingerprint, cell.name, cell.fingerprint
            ));
        }
    }
    Ok(found)
}

/// Whether `given`, evidence of a target whose cell the report places, was
/// measured of what the report derives of its own inputs for that cell,
/// `expected`: the circuit of the cell's module, the PDK's descriptor and
/// matching configuration, and the target's coverage; why not, naming the
/// first input that differs.
pub fn fresh(given: &Imported, expected: &Provenance) -> Result<(), String> {
    let found = provenance(&given.evidence).unwrap_or(Provenance {
        circuit: String::new(),
        descriptor: String::new(),
        configuration: String::new(),
        coverage: String::new(),
    });
    let inputs = [
        ("circuit", &found.circuit, &expected.circuit),
        ("descriptor", &found.descriptor, &expected.descriptor),
        (
            "matching configuration",
            &found.configuration,
            &expected.configuration,
        ),
        ("coverage", &found.coverage, &expected.coverage),
    ];
    match inputs.iter().find(|(_, found, expected)| found != expected) {
        None => Ok(()),
        Some((input, _, _)) => Err(format!(
            "{} is stale: {}'s matching evidence was measured of another {input} than this \
             report's",
            given.source, given.evidence.target
        )),
    }
}

/// The error that `found` stopped at, None where it measured every group.
pub fn failed(found: &MatchingEvidence) -> Option<&str> {
    (found.outcome.as_known() == Some(matching_evidence::Outcome::FAILED))
        .then_some(found.error.as_str())
}

/// A group that the report finds below a placement of a child's cell, as
/// the child's own measurement of its cell is to hold it: by its path in
/// the cell, its module, level and members by the module's names, why it
/// isn't checked, the rules that it asks for in their order (the
/// non-minimum size where the PDK states its figure), those of them that
/// don't apply to its kind of device, and the estimate whose figure is the
/// non-minimum size's limit, "" where none; and the frame that the child's
/// measurement gives it, by its path in the cell, None where the report
/// can't derive it (`Coverage::Flat`), any frame that holds the group then
/// taken.
#[derive(Clone, Debug, PartialEq)]
pub struct Expected<'a> {
    pub path: String,
    pub module: &'a str,
    pub level: &'a str,
    pub members: &'a [String],
    pub unchecked: &'a str,
    pub rules: Vec<&'static str>,
    pub inapplicable: Vec<&'static str>,
    pub estimate: &'a str,
    pub size_limit: Option<f64>,
    pub frame: Option<String>,
}

/// A group of a child's measurement: the cell whose axes the child measured
/// it along, by its path in the child's cell, and its rules each by its
/// rule, the last of a rule, as the parent's measures are: each as the
/// child measured it, by the child's paths, which the parent compares with
/// what it measures of the group (report.rs's `adds`) or takes as it
/// stands, its namespace and crossings then placed
/// (`MeasuredRule::placed`; reuse.rs).
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub frame: String,
    pub rules: HashMap<String, MeasuredRule>,
}

/// Whether `inner` is "" or an instance path that holds `path`, the path
/// of a group in the cell measured: itself, or one of its ancestors.
fn holds(inner: &str, path: &str) -> bool {
    inner.is_empty()
        || inner == path
        || (path.starts_with(inner) && path.as_bytes().get(inner.len()) == Some(&b'/'))
}

/// A group, for people: its path, its members in their order and its
/// module.
fn named(path: &str, module: &str, members: &[String]) -> String {
    let joined = members.join("+");
    if path.is_empty() {
        format!("{joined} of {module}")
    } else {
        format!("{path}/{joined} of {module}")
    }
}

fn group(
    source: &str,
    found: &MatchingGroupEvidence,
    expected: &Expected,
) -> Result<Group, String> {
    let name = named(&found.path, &found.module, &found.members);
    let wanted = named(&expected.path, expected.module, expected.members);
    if found.path != expected.path
        || found.module != expected.module
        || found.members != expected.members
        || found.level != expected.level
        || found.unchecked != expected.unchecked
    {
        return Err(format!(
            "{source} doesn't hold the groups of the cell placed: it has {name} ({}{}) where \
             the cell has {wanted} ({}{})",
            found.level,
            if found.unchecked.is_empty() {
                ""
            } else {
                ", unchecked"
            },
            expected.level,
            if expected.unchecked.is_empty() {
                ""
            } else {
                ", unchecked"
            },
        ));
    }
    match &expected.frame {
        Some(frame) if found.frame != *frame => {
            let axes = |frame: &str| match frame {
                "" => "its cell".to_string(),
                frame => frame.to_string(),
            };
            return Err(format!(
                "{source} measures {name} along the axes of {}, where its block's own test \
                 measures it along those of {}",
                axes(&found.frame),
                axes(frame)
            ));
        }
        None if !holds(&found.frame, &found.path) => {
            return Err(format!(
                "{source} measures {name} along the axes of {}, which doesn't hold it",
                found.frame
            ));
        }
        Some(_) | None => {}
    }
    let asked: &[&str] = if expected.unchecked.is_empty() {
        &expected.rules
    } else {
        &[]
    };
    let rules: Vec<&str> = found.rules.iter().map(|r| r.rule.as_str()).collect();
    if rules != asked {
        return Err(format!(
            "{source} measures {name} by the rules {}, not by {}",
            rules.join(", "),
            asked.join(", ")
        ));
    }
    let mut out = Group {
        frame: found.frame.clone(),
        rules: HashMap::new(),
    };
    for rule in &found.rules {
        let word = &rule.rule;
        if !holds(&rule.namespace, &found.path) {
            return Err(format!(
                "{source} names {name}'s {word} in {}, which doesn't hold it",
                rule.namespace
            ));
        }
        let estimate = if word == crate::NON_MINIMUM {
            expected.estimate
        } else {
            ""
        };
        if rule.estimate != estimate {
            return Err(format!(
                "{source} holds {name}'s {word} to the estimate {:?}, not {estimate:?}",
                rule.estimate
            ));
        }
        if word == crate::NON_MINIMUM && Some(rule.limit) != expected.size_limit {
            return Err(format!(
                "{source} gives {name}'s {word} a different size limit"
            ));
        }
        let inapplicable = expected.inapplicable.contains(&word.as_str());
        if rule.inapplicable.is_empty() == inapplicable || (inapplicable && !rule.passed) {
            return Err(format!(
                "{source} {} {name}'s {word}, which {} to its devices",
                if inapplicable {
                    "measures"
                } else {
                    "doesn't measure"
                },
                if inapplicable {
                    "doesn't apply"
                } else {
                    "applies"
                }
            ));
        }
        let mut parts: Parts = Vec::with_capacity(rule.parts.len());
        let mut seen: HashSet<&str> = HashSet::new();
        for part in &rule.parts {
            if part.name.is_empty() || !seen.insert(part.name.as_str()) {
                return Err(format!(
                    "{source} names a part of {name}'s {word} {}",
                    if part.name.is_empty() {
                        "by nothing".to_string()
                    } else {
                        format!("{} twice", part.name)
                    }
                ));
            }
            let amount = match &part.amount {
                Some(matching_part::Amount::FloatValue(value)) => Part::Float(*value),
                Some(matching_part::Amount::IntValue(value)) => Part::Int(*value),
                None => {
                    return Err(format!(
                        "{source} gives {name}'s {word} the part {} of no amount",
                        part.name
                    ));
                }
            };
            parts.push((part.name.clone(), amount));
        }
        // A missing component would make adds() compare it against zero.
        // Metal layers depend on the layout, and some shared nets have no
        // comparison node, so only check the parts actually measured there.
        use matching_measures::{
            COMPACTNESS, METALS, NO_MIM, NO_UNRELATED, SAME_CONTACTS, SAME_METAL, SAME_WIRING,
        };
        let floats = || parts.iter().all(|(_, v)| matches!(v, Part::Float(_)));
        let pair = |quantity: &str, count: &str| {
            parts.len() == 2
                && parts
                    .iter()
                    .any(|(n, v)| n == quantity && matches!(v, Part::Float(_)))
                && parts
                    .iter()
                    .any(|(n, v)| n == count && matches!(v, Part::Int(_)))
        };
        let valid = match word.as_str() {
            SAME_CONTACTS if !inapplicable => pair("value", "count"),
            COMPACTNESS => pair("gap", "others"),
            NO_MIM | NO_UNRELATED if !inapplicable => {
                floats()
                    && seen.len() == expected.members.len()
                    && expected.members.iter().all(|m| seen.contains(m.as_str()))
            }
            SAME_METAL => floats() && seen.iter().all(|layer| METALS.contains(layer)),
            SAME_WIRING => floats(),
            _ => floats() && parts.len() == 1 && seen.contains("value"),
        };
        if !valid {
            return Err(format!(
                "{source} gives {name}'s {word} invalid comparison parts"
            ));
        }
        out.rules.insert(
            word.clone(),
            MeasuredRule {
                rule: word.clone(),
                value: rule.value,
                limit: rule.limit,
                unit: rule.unit.clone(),
                passed: rule.passed,
                detail: rule.detail.clone(),
                namespace: rule.namespace.clone(),
                inapplicable: rule.inapplicable.clone(),
                crossings: (rule.crossings.iter())
                    .map(|crossing| (crossing.drawing.clone(), crossing.percent))
                    .collect(),
                estimate: rule.estimate.clone(),
                parts,
            },
        );
    }
    Ok(out)
}

/// The groups of `found`, a child's measurement of its cell by itself that
/// measured every group, named `source`, each as `expected` has it, in its
/// order: the groups that the report finds below a placement of the cell,
/// by their paths in it; or why `found` doesn't hold them.
pub fn baseline(
    source: &str,
    found: &MatchingEvidence,
    expected: &[Expected],
) -> Result<Vec<Group>, String> {
    if found.groups.len() != expected.len() {
        return Err(format!(
            "{source} holds {} groups, where the cell placed holds {}",
            found.groups.len(),
            expected.len()
        ));
    }
    (found.groups.iter())
        .zip(expected)
        .map(|(found, expected)| group(source, found, expected))
        .collect()
}
