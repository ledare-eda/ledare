// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The guidelines of the PDK's that only a limit of the block's spec can
//! hold (`spec_held_lines`), a line each in the Guidelines part, of a block
//! whose circuit has what the guideline is of: "Resistor size for accuracy"
//! of a block with resistors, held by each limit that states
//! `holds=RESISTOR_SIZE` on a spread of Monte Carlo samples that vary them
//! (`_resistor_size_line`), and "Top metal for supply and ground" of a block
//! with ports of supply or ground, held by each limit after layout that
//! states `holds=SUPPLY_WIRING` (`_supply_wiring_line`); OK where such a limit
//! holds it and is met, Not followed where it falls short, its test errs or
//! the spec states it at only some of its evaluations, Unchecked where none
//! does (decisions/signoff.md, "A guideline of the PDK's that only a
//! limit of the block's spec can hold ...").
//!
//! Each line sets its own basis and its purposes, as table.py's functions
//! do, not the dispatcher's hazard loop. The spec's words are the crate
//! `reading`'s, as in the spec's line (spec.rs), whose merge, listing and
//! resting words it reuses; where table.py raises, the line is refused in
//! the words of Python's exception, in table.py's order.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use buffa::Enumeration;
use circuit_rust_proto::ledare::__buffa::oneof::{device::Kind as DeviceKind, module::Body};
use circuit_rust_proto::ledare::Package;
use circuit_rust_proto::ledare::port::Role;
use holds_rust_proto::ledare::Holds;
use reading::words::{describe_condition, describe_run_only, item, reduced_wiring};
use signoff_rust_proto::ledare::SpecHeldGuideline;
use signoff_table_rust_proto::ledare::signoff::table::{
    Acceptance, AcceptedItem, Basis, CheckedBy, EstimateNote, Family, Item, Line, Note, Rating,
    Resting, Sentence, Source, estimate_note, note::Kind as NoteKind, resting,
};
use simulator_facts_rust_proto::ledare::SimulatorFacts;
use spec_report_rust_proto::ledare::spec_report::Netlist;
use spec_report_rust_proto::ledare::{ChosenMismatch, PostlayoutSubset, SpecReport, pex};

use crate::accepts::KNOWN_VIOLATION;
use crate::inputs::Listed;
use crate::spec::{
    faulted, known, merged, postlayout_subset_groups, postlayout_subset_resting, resting_clauses,
    unsimulated,
};
use crate::spec_listing::POSTLAYOUT;
use crate::words::{and, code, line, note, purposes, sentence, single};

#[cfg(test)]
#[path = "spec_held_tests.rs"]
mod tests;

/// The spec's checks, before and after layout, as the lines name their
/// reports (`_BEFORE`, `_AFTER`).
pub const BEFORE: &str = "before layout";
pub const AFTER: &str = "after layout";

/// The deepest that the circuit's modules nest where the walk of its
/// resistors follows them: a refusal, in Python's words, where Python's
/// recursion would refuse near 1,000 levels, in a band that no circuit
/// nests (proposals/done/signoff_table_in_rust.md, "Parity hazards").
const DEPTH: usize = 300;

/// A report of the spec's, by when it was checked.
type Checked = Vec<(&'static str, SpecReport)>;

/// What a line of the guidelines of `kind` says of no spec to state the
/// limit (`spec_held_lines`).
const NO_SPEC: &str = "None: it has no spec, which would state the limit that holds it";

/// The words of a note of a line of the guidelines of `kind`, of its
/// structure (`Note`), as table.py writes each: of the composer and of the
/// gate, which makes them again and compares them whole. None of a note of
/// no kind.
pub fn note_words(found: &Note, kind: Holds) -> Option<String> {
    let codes = |names: &[String]| -> String {
        let coded: Vec<String> = names.iter().map(|name| code(name)).collect();
        and(&coded)
    };
    let first = |names: &[String]| names.first().cloned().unwrap_or_default();
    let resistors = kind == Holds::RESISTOR_SIZE;
    Some(match found.kind.as_known()? {
        // A voltage row's, of no spec-held line.
        NoteKind::KIND_UNSPECIFIED | NoteKind::STALE_FORWARD_BIAS => return None,
        NoteKind::ERRS => {
            let at = found
                .of
                .first()
                .map_or(String::new(), |at| format!(" [{at}]"));
            format!(
                "{}{at} errs {}: {}",
                code(&first(&found.items)),
                first(&found.stages),
                found.why
            )
        }
        NoteKind::FALLS_SHORT => format!(
            "{} falls short {}",
            code(&first(&found.items)),
            first(&found.stages)
        ),
        NoteKind::HELD_BY if resistors => format!(
            "Held by {}, a spread of Monte Carlo samples that vary {}",
            codes(&found.items),
            codes(&found.of)
        ),
        NoteKind::HELD_BY => format!("Held by {}", codes(&found.items)),
        NoteKind::UNEVALUATED => format!(
            "{} isn't evaluated {}",
            code(&first(&found.items)),
            first(&found.stages)
        ),
        NoteKind::UNUSED => format!("{} varies none of its resistors", codes(&found.items)),
        NoteKind::NO_LIMIT if resistors => format!(
            "Its spec states no limit with {} on a spread of Monte Carlo samples that vary {}: \
             it could state one of the spread that their mismatch gives what its use requires, \
             as a divider's of its ratio",
            holds(kind),
            codes(&found.of)
        ),
        NoteKind::NO_LIMIT => {
            let named: Vec<String> = found.of.iter().map(|port| code(port)).collect();
            let names = match named.split_last() {
                Some((last, [])) => last.clone(),
                Some((last, others)) => format!("{} or {last}", others.join(", ")),
                None => String::new(),
            };
            format!(
                "Its spec states no limit with {} on a drop of {names}: it could state one from \
                 port to port, at the current that its use draws, as a power switch's of a supply \
                 that it passes on, but none yet of a drop within a net's wiring, which no bench \
                 measures",
                holds(kind)
            )
        }
        NoteKind::MIXED => {
            let at: Vec<String> = found
                .stages
                .iter()
                .zip(&found.how)
                .map(|(stage, how)| format!("{stage}, at {how}"))
                .collect();
            format!(
                "{} states {} at only some of its evaluations ({}), so it holds nothing: a spec \
                 states it with every evaluation of the limit",
                code(&first(&found.items)),
                holds(kind),
                at.join("; ")
            )
        }
        NoteKind::NO_SPEC => NO_SPEC.to_string(),
        NoteKind::WITHOUT_RESISTANCE => format!(
            "{} {} simulated without its wiring's resistance, by `pex = \"capacitance_only\"`",
            codes(&found.items),
            if found.items.len() > 1 { "were" } else { "was" }
        ),
        NoteKind::POSTLAYOUT_SUBSET => {
            let verb = if found.items.len() > 1 { "run" } else { "runs" };
            let reason = if found.why.is_empty() {
                String::new()
            } else {
                format!(": {}", found.why)
            };
            format!(
                "After layout, {} {verb} a subset of {}{reason}",
                codes(&found.items),
                first(&found.of),
            )
        }
    })
}

/// Structured `POSTLAYOUT_SUBSET` notes for holding tests that ran a
/// post-layout subset, verified word-for-word by `gate::consistent`.
fn subset_notes(subsets: &[&PostlayoutSubset], kind: Holds) -> Vec<Sentence> {
    postlayout_subset_groups(subsets)
        .into_iter()
        .map(|(items, scope, why)| {
            typed(
                Note {
                    kind: NoteKind::POSTLAYOUT_SUBSET.into(),
                    items,
                    of: vec![scope],
                    why,
                    ..Note::default()
                },
                kind,
            )
        })
        .collect()
}

/// The words of a decline on a line of the resistors' (`EstimateNote`'s
/// class, firmness and reason), as table.py writes it: "Its Monte Carlo
/// tests leave `poly_high` at nominal, as its exceptions file declines Ledare's
/// estimate: why", the reason's clause where it gives one; of the composer
/// and of the gate.
pub fn decline_words(declined: &EstimateNote) -> String {
    let mut words = format!(
        "Its Monte Carlo tests leave {} at nominal, as its exceptions file declines {}",
        code(&declined.device_class),
        pool_reading::estimate_firmness(&declined.firmness)
    );
    if !declined.why.is_empty() {
        words.push_str(&format!(": {}", declined.why));
    }
    words
}

/// A note of a line of the guidelines of `kind`, its words its structure's
/// (`note_words`).
fn typed(found: Note, kind: Holds) -> Sentence {
    let words = note_words(&found, kind).unwrap_or_default();
    sentence(words, found)
}

/// The names of `keys` as items name them, in the order that table.py's
/// `_held_by` sorts them.
fn named<'a>(keys: impl IntoIterator<Item = &'a Key>) -> Vec<String> {
    let mut keys: Vec<&Key> = keys.into_iter().collect();
    keys.sort();
    keys.iter().map(|(t, l)| item(t, l)).collect()
}

/// An expectation, by its test and label.
type Key = (String, String);

/// A line of `guideline`'s for each that only a limit of a spec holds,
/// where the block's circuit, `circuit`, has what it is of: a resistor
/// (`RESISTOR_SIZE`), a port of supply or ground (`SUPPLY_WIRING`); of a
/// block without a spec (`spec`), Unchecked, as it has no spec to state the
/// limit (`spec_held_lines`). Refused where table.py raises, in its order:
/// the spec's reports merged and summarized first, then each guideline's.
pub fn spec_held_lines(
    guidelines: &[SpecHeldGuideline],
    circuit: &Package,
    facts: &SimulatorFacts,
    before: &[SpecReport],
    after: &[SpecReport],
    listed: &Listed,
    spec: bool,
) -> Result<Vec<Line>, String> {
    let mut checked: Checked = Vec::new();
    for (when, reports) in [(BEFORE, before), (AFTER, after)] {
        for report in merged(reports)? {
            checked.push((when, report));
        }
    }
    // What a reading's `run_only` marks narrowed a check to, of the first
    // that they narrow, before layout or after it.
    let narrowed: Option<String> = checked
        .iter()
        .find_map(|(when, report)| describe_run_only(report).map(|said| format!("{when}, {said}")));
    let mut found = Vec::new();
    for guideline in guidelines {
        let made = match guideline.holds.as_known() {
            Some(Holds::RESISTOR_SIZE) => {
                let classes = resistors(circuit)?;
                if classes.is_empty() {
                    continue;
                }
                resistor_size_line(guideline, &classes, facts, &checked, listed)?
            }
            Some(Holds::SUPPLY_WIRING) => {
                let ports = supplies(circuit)?;
                if ports.is_empty() {
                    continue;
                }
                supply_wiring_line(guideline, &ports, &checked, listed)?
            }
            Some(Holds::HOLDS_UNSPECIFIED) | None => {
                return Err(format!(
                    "{}: a guideline that nothing holds",
                    guideline.title
                ));
            }
        };
        let made = if spec {
            made
        } else {
            let kind = guideline.holds.as_known().unwrap_or_default();
            let said = typed(
                Note {
                    kind: NoteKind::NO_SPEC.into(),
                    ..Note::default()
                },
                kind,
            );
            Line {
                family: made.family,
                key: made.key.clone(),
                checked_by: made.checked_by.clone(),
                // No item: a block without a spec has no limit to show.
                ..single(&made.check, &made.by, said, Rating::UNCHECKED)
            }
        };
        // A check that the spec's `run_only` marks narrow judged part of
        // the spec, a reading's, so that what it met isn't held: the line
        // says so, Unchecked, where it would be OK.
        let made = match narrowed.as_deref() {
            Some(narrowed) if made.rating.as_known() == Some(Rating::OK) => Line {
                family: made.family,
                key: made.key.clone(),
                checked_by: made.checked_by.clone(),
                ..single(
                    &made.check,
                    &made.by,
                    note(format!(
                        "Unchecked while the spec marks tests run_only: {narrowed}"
                    )),
                    Rating::UNCHECKED,
                )
            },
            _ => made,
        };
        found.push(Line {
            basis: Basis::GUIDELINE.into(),
            ..made
        });
    }
    Ok(found)
}

/// How a spec states, with a limit, that it holds the guidelines of `kind`,
/// "`holds=RESISTOR_SIZE`" (`_holds`).
fn holds(kind: Holds) -> String {
    code(&format!("holds={}", kind.proto_name()))
}

/// The expectations whose limits hold the guidelines of `kind`, as their
/// measurements in `checked` record what the spec states (`expect`'s
/// `holds`): those that state it at every evaluation; and what keeps each
/// that states it at only some from holding (`_holding`).
fn holding(holds_it: Holds, checked: &Checked) -> (BTreeSet<Key>, Vec<Sentence>) {
    let kind = holds_it.to_i32();
    let mut stated: BTreeMap<Key, Vec<(&str, BTreeSet<i32>)>> = BTreeMap::new();
    for (when, report) in checked {
        for measurement in &report.measurements {
            let stages = stated
                .entry((measurement.test.clone(), measurement.label.clone()))
                .or_default();
            let at = match stages.iter().position(|(found, _)| found == when) {
                Some(at) => at,
                None => {
                    stages.push((when, BTreeSet::new()));
                    stages.len() - 1
                }
            };
            stages[at].1.insert(measurement.holds.to_i32());
        }
    }
    let mut held = BTreeSet::new();
    let mut mixed = Vec::new();
    for (key, stages) in stated {
        let kinds: BTreeSet<i32> = stages.iter().flat_map(|(_, s)| s.iter().copied()).collect();
        if kinds.len() == 1 && kinds.contains(&kind) {
            held.insert(key);
        } else if kinds.contains(&kind) {
            let how: Vec<String> = stages
                .iter()
                .map(|(_, found)| {
                    if found.len() == 1 && found.contains(&kind) {
                        "every one"
                    } else if found.contains(&kind) {
                        "some"
                    } else {
                        "none"
                    }
                    .to_string()
                })
                .collect();
            mixed.push(typed(
                Note {
                    kind: NoteKind::MIXED.into(),
                    items: vec![item(&key.0, &key.1)],
                    stages: stages.iter().map(|(when, _)| when.to_string()).collect(),
                    how,
                    ..Note::default()
                },
                holds_it,
            ));
        }
    }
    (held, mixed)
}

/// The classes of the resistors of the circuit `package`, its top module
/// the block's, and of the modules that it places at every level, each
/// with its cell, the last that the walk meets, in the order of the
/// classes' names (`_resistors`). A module of cards has none. Each
/// module's are found once, as the last of its walk's are its own walk's
/// last, with how deep its walk nests, so that a module found again counts
/// its nesting where it is placed again, as Python's walk, which walks it
/// again, nests; refused, in Python's words, of a module that the package
/// lacks (its `KeyError`) and of modules nested past `DEPTH` from the top,
/// as Python's recursion is.
fn resistors(package: &Package) -> Result<BTreeMap<String, String>, String> {
    let mut modules = HashMap::new();
    for module in &package.modules {
        modules.insert(module.name.as_str(), module);
    }
    let mut memo: Memo = HashMap::new();
    let (found, _) = walk(&package.top, &modules, &mut memo, 0)?;
    let mut classes = BTreeMap::new();
    for (class, cell) in found {
        classes.insert(class, cell);
    }
    Ok(classes)
}

/// Each module walked, by name: its walk's writes, and how many levels its
/// walk nests, itself one.
type Memo = HashMap<String, (Vec<(String, String)>, usize)>;

/// The writes, class by cell, of the walk of `name` at `depth` below the
/// top, each class's last alone, in the order of their last writes, and
/// how many levels the walk nests; refused where it would nest `DEPTH`
/// levels below the top, of a module walked before too, by the levels that
/// its walk nests.
fn walk(
    name: &str,
    modules: &HashMap<&str, &circuit_rust_proto::ledare::Module>,
    memo: &mut Memo,
    depth: usize,
) -> Result<(Vec<(String, String)>, usize), String> {
    let deep = || Err("maximum recursion depth exceeded".to_string());
    if depth >= DEPTH {
        return deep();
    }
    if let Some((found, levels)) = memo.get(name) {
        if depth + levels > DEPTH {
            return deep();
        }
        return Ok((found.clone(), *levels));
    }
    let module = modules
        .get(name)
        .ok_or_else(|| ledare_literals::quoted(name))?;
    let mut found: Vec<(String, String)> = Vec::new();
    let mut levels = 1;
    if let Some(Body::Netlist(netlist)) = &module.body {
        for device in &netlist.devices {
            if let Some(DeviceKind::PdkResistor(resistor)) = &device.kind {
                write(&mut found, &resistor.device_class, &resistor.cell);
            }
        }
        for instance in &netlist.instances {
            let (below, nested) = walk(&instance.module, modules, memo, depth + 1)?;
            levels = levels.max(nested + 1);
            for (class, cell) in below {
                write(&mut found, &class, &cell);
            }
        }
    }
    memo.insert(name.to_string(), (found.clone(), levels));
    Ok((found, levels))
}

/// A write of `class`'s cell, `cell`, the last of its class.
fn write(found: &mut Vec<(String, String)>, class: &str, cell: &str) {
    found.retain(|(c, _)| c != class);
    found.push((class.to_string(), cell.to_string()));
}

/// The ports of supply or ground of the circuit `package`'s top module, in
/// its order (`_supplies`); refused, in Python's words, where the package
/// has other than one module of the top's name.
fn supplies(package: &Package) -> Result<Vec<String>, String> {
    let tops: Vec<_> = package
        .modules
        .iter()
        .filter(|module| module.name == package.top)
        .collect();
    let top = match tops.as_slice() {
        [top] => top,
        [] => return Err("not enough values to unpack (expected 1, got 0)".to_string()),
        _ => return Err("too many values to unpack (expected 1)".to_string()),
    };
    Ok(top
        .ports
        .iter()
        .filter(|port| matches!(port.role.as_known(), Some(Role::SUPPLY | Role::GROUND)))
        .map(|port| port.name.clone())
        .collect())
}

/// What keeps the expectations `holding` from holding at each of `stages`,
/// by the reports of `checked`: each error of their tests there, at its
/// condition, and each expectation that a stage doesn't evaluate
/// (`_incomplete`).
fn incomplete(
    holding: &BTreeSet<Key>,
    checked: &Checked,
    stages: &[&str],
    kind: Holds,
) -> Result<(Vec<Sentence>, Vec<Sentence>), String> {
    let tests: HashSet<&str> = holding.iter().map(|(test, _)| test.as_str()).collect();
    let mut errors = Vec::new();
    let mut missing = Vec::new();
    for stage in stages {
        let reports: Vec<&SpecReport> = checked
            .iter()
            .filter(|(when, _)| when == stage)
            .map(|(_, report)| report)
            .collect();
        let evaluated: BTreeSet<Key> = reports
            .iter()
            .flat_map(|r| r.expectations.iter())
            .map(|s| (s.test.clone(), s.label.clone()))
            .collect();
        for error in reports.iter().flat_map(|r| r.errors.iter()) {
            if !tests.contains(error.test.as_str()) {
                continue;
            }
            let at = match error.condition.as_option() {
                Some(condition) => vec![describe_condition(condition).map_err(faulted)?],
                None => Vec::new(),
            };
            let test = error.test.strip_prefix("test_").unwrap_or(&error.test);
            errors.push(typed(
                Note {
                    kind: NoteKind::ERRS.into(),
                    items: vec![test.to_string()],
                    of: at,
                    stages: vec![stage.to_string()],
                    why: error.message.clone(),
                    ..Note::default()
                },
                kind,
            ));
        }
        for key in holding.difference(&evaluated) {
            missing.push(typed(
                Note {
                    kind: NoteKind::UNEVALUATED.into(),
                    items: vec![item(&key.0, &key.1)],
                    stages: vec![stage.to_string()],
                    ..Note::default()
                },
                kind,
            ));
        }
    }
    Ok((errors, missing))
}

/// The block's entries after layout, by the expectation that each names,
/// as the spec's test reads them (`expectations_of`, the last of a key's):
/// the entry's name as the block lists it and its bound.
fn listed_bounds(listed: &Listed) -> BTreeMap<Key, (String, Option<f64>)> {
    let mut found = BTreeMap::new();
    for (named, entry) in &listed.entries(POSTLAYOUT).items {
        if let Some((test, label)) = named.split_once(": ") {
            let key = (format!("test_{test}"), label.to_string());
            found.insert(key, (named.clone(), entry.at_most));
        }
    }
    found
}

/// Each expectation of `holding` that falls short in a report of `checked`,
/// by when it was checked, a sentence each, with why the block accepts it
/// where its exceptions file lists it after layout (`_short`): an
/// acceptance of the entry, of its name and bound, which its words don't
/// say; and every expectation of `holding` that the reports summarize, an
/// item each, by when, whether it falls short and what accepts it.
fn short(
    holding: &BTreeSet<Key>,
    checked: &[&(&'static str, SpecReport)],
    listed: &Listed,
    kind: Holds,
) -> Result<(Vec<Sentence>, Vec<Item>), String> {
    let known = known(listed)?;
    let bounds = listed_bounds(listed);
    let mut found = Vec::new();
    let mut items = Vec::new();
    for (when, report) in checked.iter().map(|c| (c.0, &c.1)) {
        let after = report.netlist.as_known() == Some(Netlist::EXTRACTED);
        for summary in &report.expectations {
            let key = (summary.test.clone(), summary.label.clone());
            if !holding.contains(&key) {
                continue;
            }
            // What the block's exceptions file accepts of it after layout,
            // of a shortfall, as the spec's test takes its entries.
            let entry = if after {
                known.get(&key).cloned()
            } else {
                None
            };
            let why = entry.clone().unwrap_or_default();
            let accepted = !summary.passed && entry.is_some();
            let named = item(&summary.test, &summary.label);
            let (listed_as, at_most) = match bounds.get(&key) {
                Some((listed_as, at_most)) if accepted => (listed_as.clone(), *at_most),
                _ => (String::new(), None),
            };
            items.push(Item {
                item: named.clone(),
                state: when.to_string(),
                over: !summary.passed,
                accepted: if accepted { why.clone() } else { String::new() },
                accepted_by: if accepted {
                    KNOWN_VIOLATION.to_string()
                } else {
                    String::new()
                },
                accepted_as: if listed_as != named {
                    listed_as.clone()
                } else {
                    String::new()
                },
                at_most,
                ..Item::default()
            });
            if summary.passed {
                continue;
            }
            // A shortfall that no entry accepts, which no entry gives a
            // reason, is a note of its own words.
            let falls = Note {
                kind: NoteKind::FALLS_SHORT.into(),
                items: vec![named.clone()],
                stages: vec![when.to_string()],
                ..Note::default()
            };
            let mut words = note_words(&falls, kind).unwrap_or_default();
            if !why.is_empty() {
                words.push_str(&format!(", which its exceptions file accepts: {why}"));
            }
            found.push(if accepted {
                sentence(
                    words,
                    Acceptance {
                        statement: KNOWN_VIOLATION.to_string(),
                        why,
                        items: vec![AcceptedItem {
                            item: listed_as,
                            at_most,
                            ..AcceptedItem::default()
                        }],
                        ..Acceptance::default()
                    },
                )
            } else {
                sentence(words, falls)
            });
        }
    }
    Ok((found, items))
}

/// What checked a line of the guidelines of `kind`: the spec's limits
/// that state it, the guideline's source, `source`, and its purposes'
/// words, `purpose`, of the composer and of the gate.
pub fn by_words(kind: Holds, source: &str, purpose: &str) -> String {
    if kind == Holds::SUPPLY_WIRING {
        format!(
            "Its spec's limit, after layout, that states {}, on a drop of its supply or ground \
             from port to port, which its wiring's extracted resistance adds to; {source}, a \
             guideline; for {purpose}",
            holds(kind)
        )
    } else {
        format!(
            "Its spec's limits that state {}, on a spread of Monte Carlo samples that vary its \
             resistors, before and after layout; {source}, a guideline; for {purpose}",
            holds(kind)
        )
    }
}

/// The line's family, key, basis and what checked it: the guideline's
/// source and its purposes.
fn guideline_line(
    guideline: &SpecHeldGuideline,
    kind: Holds,
    purposes: Vec<signoff_table_rust_proto::ledare::signoff::table::Purpose>,
    line: Line,
) -> Line {
    Line {
        family: Family::SPEC_HELD.into(),
        key: kind.proto_name().to_string(),
        basis: Basis::GUIDELINE.into(),
        checked_by: buffa::MessageField::some(CheckedBy {
            sources: vec![Source {
                words: guideline.source.clone(),
                guideline: true,
                ..Source::default()
            }],
            purposes,
            ..CheckedBy::default()
        }),
        ..line
    }
}

/// Post-layout subsets recorded on tests that hold a guideline (`held`).
fn held_subsets<'a>(held: &BTreeSet<Key>, checked: &'a Checked) -> Vec<&'a PostlayoutSubset> {
    let tests: HashSet<&str> = held.iter().map(|(test, _)| test.as_str()).collect();
    checked
        .iter()
        .filter(|(when, _)| *when == AFTER)
        .flat_map(|(_, report)| report.postlayout_subsets.iter())
        .filter(|subset| tests.contains(subset.test.as_str()))
        .collect()
}

/// What a guideline that `held` holds rests on of its checks after layout:
/// their extracted wiring, where the block's `pex` reduced it, whose
/// resistance a supply's drop is of; and their subsets of conditions.
fn postlayout_resting(
    held: &BTreeSet<Key>,
    checked: &Checked,
    subsets: &[&PostlayoutSubset],
) -> Vec<Resting> {
    let wiring = checked
        .iter()
        .filter(|(when, _)| *when == AFTER && !held.is_empty())
        .find_map(|(_, report)| reduced_wiring(report))
        .map(|wiring| Resting {
            words: format!("{AFTER}, with its {wiring}"),
            kind: resting::Kind::NETLIST.into(),
            ..Resting::default()
        });
    wiring
        .into_iter()
        .chain(postlayout_subset_resting(subsets))
        .collect()
}

/// "Resistor size for accuracy" (`_resistor_size_line`): of a block whose
/// resistors are of `classes`, each with its cell, held by each limit of
/// `checked` that states `holds=RESISTOR_SIZE` and whose test's samples
/// vary a class, those that the reports' `chosen` names where Ledare deals
/// its mismatch, and every test where the PDK's models draw it
/// (`facts`' `mismatch_cells`, what Ledare's planning reads of the PDK's
/// simulator);
/// complete before and after layout, or
/// the line says why not.
fn resistor_size_line(
    guideline: &SpecHeldGuideline,
    classes: &BTreeMap<String, String>,
    facts: &SimulatorFacts,
    checked: &Checked,
    listed: &Listed,
) -> Result<Line, String> {
    let kind = Holds::RESISTOR_SIZE;
    let title = guideline.title.as_str();
    let (purpose, purposes_of) = purposes(&guideline.purposes)?;
    let by = by_words(kind, &guideline.source, &purpose);
    let made = |line: Line| guideline_line(guideline, kind, purposes_of.clone(), line);
    let left_out = listed.left_out()?;
    if let Some((_, why)) = left_out.iter().find(|(k, _)| k == "monte_carlo") {
        let said = unsimulated(&[("monte_carlo".to_string(), why.clone())])?;
        return Ok(made(line(title, &by, said, Rating::UNCHECKED)));
    }
    let mut chosen: HashMap<&str, &ChosenMismatch> = HashMap::new();
    for (_, report) in checked {
        for found in &report.chosen {
            chosen.insert(found.cell.as_str(), found);
        }
    }
    let drawn: HashSet<&str> = facts.mismatch_cells.iter().map(String::as_str).collect();
    let (spreads, mixed) = holding(kind, checked);
    let mut holding_of: Vec<(&str, BTreeSet<Key>)> = Vec::new();
    let mut declined: Vec<&ChosenMismatch> = Vec::new();
    for (class, cell) in classes {
        let found = chosen.get(cell.as_str()).copied();
        if let Some(found) = found
            && found.declined
        {
            declined.push(found);
            continue;
        }
        let tests: HashSet<&str> = found
            .map(|f| f.tests.iter().map(String::as_str).collect())
            .unwrap_or_default();
        let keys = spreads
            .iter()
            .filter(|key| drawn.contains(cell.as_str()) || tests.contains(key.0.as_str()))
            .cloned()
            .collect();
        holding_of.push((class, keys));
    }
    let held: BTreeSet<Key> = holding_of
        .iter()
        .flat_map(|(_, keys)| keys.iter().cloned())
        .collect();
    let (errors, missing) = incomplete(&held, checked, &[BEFORE, AFTER], kind)?;
    // What a limit that holds a class rests on, and what the block declines.
    let resting_of: Vec<&ChosenMismatch> = classes
        .iter()
        .filter_map(|(class, cell)| {
            let found = chosen.get(cell.as_str()).copied()?;
            let holds_it = holding_of
                .iter()
                .find(|(c, _)| c == class)
                .is_some_and(|(_, keys)| !keys.is_empty());
            (holds_it || found.declined).then_some(found)
        })
        .collect();
    let subsets = held_subsets(&held, checked);
    let mut rests_on = resting_clauses(&resting_of);
    rests_on.extend(postlayout_resting(&held, checked, &subsets));
    let resting = rests_on
        .iter()
        .map(|r| r.words.as_str())
        .collect::<Vec<_>>()
        .join("; ");
    let every: Vec<&(&'static str, SpecReport)> = checked.iter().collect();
    let (falls, items) = short(&held, &every, listed, kind)?;
    let rested = |line: Line| Line {
        resting: resting.clone(),
        rests_on: rests_on.clone(),
        items: items.clone(),
        ..made(line)
    };
    let mut said: Vec<Sentence> = mixed.into_iter().chain(falls).chain(errors).collect();
    if !said.is_empty() {
        said.extend(subset_notes(&subsets, kind));
        return Ok(rested(line(title, &by, said, Rating::NOT_FOLLOWED)));
    }
    let mut by_keys: Vec<(Vec<Key>, Vec<String>)> = Vec::new();
    for (class, keys) in &holding_of {
        let keys: Vec<Key> = keys.iter().cloned().collect();
        match by_keys.iter_mut().find(|(k, _)| *k == keys) {
            Some((_, names)) => names.push(class.to_string()),
            None => by_keys.push((keys, vec![class.to_string()])),
        }
    }
    let empty = by_keys
        .iter()
        .position(|(keys, _)| keys.is_empty())
        .map(|at| by_keys.remove(at).1)
        .unwrap_or_default();
    let mut parts: Vec<Sentence> = by_keys
        .iter()
        .map(|(keys, classes)| {
            typed(
                Note {
                    kind: NoteKind::HELD_BY.into(),
                    items: named(keys),
                    of: classes.clone(),
                    ..Note::default()
                },
                kind,
            )
        })
        .collect();
    parts.extend(missing.iter().cloned());
    if !empty.is_empty() {
        parts.push(typed(
            Note {
                kind: NoteKind::NO_LIMIT.into(),
                of: empty.clone(),
                ..Note::default()
            },
            kind,
        ));
    }
    let unused: Vec<&Key> = spreads.difference(&held).collect();
    if !unused.is_empty() {
        parts.push(typed(
            Note {
                kind: NoteKind::UNUSED.into(),
                items: named(unused),
                ..Note::default()
            },
            kind,
        ));
    }
    for found in &declined {
        let why = listed
            .estimates
            .get(&found.estimate)
            .cloned()
            .unwrap_or_default();
        let declined = EstimateNote {
            estimate: found.estimate.clone(),
            kind: estimate_note::Kind::DECLINED.into(),
            device_class: found.device_class.clone(),
            firmness: pool_reading::estimate_firmness(&found.firmness).to_string(),
            why,
            ..EstimateNote::default()
        };
        parts.push(sentence(decline_words(&declined), declined));
    }
    parts.extend(subset_notes(&subsets, kind));
    let rating = if !empty.is_empty() || !declined.is_empty() || !missing.is_empty() {
        Rating::UNCHECKED
    } else {
        Rating::OK
    };
    Ok(rested(line(title, &by, parts, rating)))
}

/// "Top metal for supply and ground" (`_supply_wiring_line`): of a block
/// whose ports of supply or ground are `ports`, held by each limit of
/// `checked` that states `holds=SUPPLY_WIRING`, after layout, which
/// simulates the wiring's extracted resistance, where it is complete there,
/// or the line says why not: of a `pex` that leaves the resistance out, that
/// it is Unchecked.
fn supply_wiring_line(
    guideline: &SpecHeldGuideline,
    ports: &[String],
    checked: &Checked,
    listed: &Listed,
) -> Result<Line, String> {
    let kind = Holds::SUPPLY_WIRING;
    let title = guideline.title.as_str();
    let (purpose, purposes_of) = purposes(&guideline.purposes)?;
    let by = by_words(kind, &guideline.source, &purpose);
    let (held, mixed) = holding(kind, checked);
    let after: Vec<&(&'static str, SpecReport)> =
        checked.iter().filter(|(when, _)| *when == AFTER).collect();
    let (errors, mut missing) = incomplete(&held, checked, &[AFTER], kind)?;
    let (falls, items) = short(&held, &after, listed, kind)?;
    let subsets = held_subsets(&held, checked);
    let rests_on = postlayout_resting(&held, checked, &subsets);
    let resting = rests_on
        .iter()
        .map(|r| r.words.as_str())
        .collect::<Vec<_>>()
        .join("; ");
    let made = |line: Line| Line {
        resting: resting.clone(),
        rests_on: rests_on.clone(),
        items: items.clone(),
        ..guideline_line(guideline, kind, purposes_of.clone(), line)
    };
    let mut said: Vec<Sentence> = mixed.into_iter().chain(falls).chain(errors).collect();
    if !said.is_empty() {
        said.extend(subset_notes(&subsets, kind));
        return Ok(made(line(title, &by, said, Rating::NOT_FOLLOWED)));
    }
    if !missing.is_empty() {
        missing.extend(subset_notes(&subsets, kind));
        return Ok(made(line(title, &by, missing, Rating::UNCHECKED)));
    }
    if !held.is_empty() {
        let without_resistance = after.iter().any(|(_, report)| {
            (report.pex.as_option()).is_some_and(|pex| pex.used == pex::Level::CAPACITANCE_ONLY)
        });
        let (note, rating) = if without_resistance {
            (NoteKind::WITHOUT_RESISTANCE, Rating::UNCHECKED)
        } else {
            (NoteKind::HELD_BY, Rating::OK)
        };
        let mut parts = vec![typed(
            Note {
                kind: note.into(),
                items: named(&held),
                ..Note::default()
            },
            kind,
        )];
        parts.extend(subset_notes(&subsets, kind));
        return Ok(made(line(title, &by, parts, rating)));
    }
    // A block without ports of supply or ground has no line.
    let said = typed(
        Note {
            kind: NoteKind::NO_LIMIT.into(),
            of: ports.to_vec(),
            ..Note::default()
        },
        kind,
    );
    Ok(made(single(title, &by, said, Rating::UNCHECKED)))
}
