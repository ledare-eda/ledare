// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A row of the voltage check's lines, as table.py writes it
//! (`_voltages_line`, `_own_transients`; decisions/signoff.md, "The
//! voltage check has independent supply, gate and channel, junction,
//! passive and block-owned transient rows, ..."): of a report that holds
//! the row's findings alone, as the split of the report into rows gives it
//! (`voltages_lines`, the port's MR 11), its rating, what follows it, what
//! checked it and what came of it: the figures' sources and kind, the use's
//! supply or the quantities, the hooks and the conditions read, each
//! estimate that held its items with what the block takes of it, a
//! failure's problems, the worst ratio and the items at it, the items that
//! the block's own figure for their class's transients holds, the stated
//! junctions, what the block lists, the figures that it gives in place of
//! Ledare's estimates, the quantities left unchecked and why, and what the
//! spec refuses; and every finding of it, an item each.
//!
//! The row is composed of the report as its test holds and judges it: held
//! by what the block takes of Ledare's estimates and its own figures for
//! its classes' transients (the crate `voltages_reading`'s `hold`, whose
//! marks `apply_held` makes on a copy), its findings marked with what the
//! block lists (`known_issues`), and split into the row's.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use circuit_rust_proto::ledare::{Module, Netlist, Package, device, module};
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use listing::{Dict, Taken};
use pool_inheritance::{
    InheritedChildSummary, PoolInheritanceInputs, inherit_voltages, summarize_inherited,
};
use pool_reading::{CheckSection, Declared, OptOut, Section, opt_out_verdict_with_section};
use python_format::{format_g, format_general};
use signoff_table_rust_proto::ledare::signoff::table::{
    Acceptance, AcceptedItem, Bound, CheckedBy, Family, Figure, HeldEstimate, Item, LeftOut, Line,
    Note, Place, Rating, Resting, Sentence, Source, Worst as WorstData, held_estimate,
    left_out::Whose, note::Kind as NoteKind, resting, sentence::Of as Says,
};
use voltages_reading::{
    CHECK, CauseAt, List, NoKind, READS, Raised, SUBJECT, TransientFigure, applied_figure,
    apply_held, at, cause, coverage, figure_of, hold, judged, kind, known_issues_with_section,
    node_entry, percent,
};
use voltages_report_rust_proto::ledare::{VoltageFinding as Finding, VoltagesReport as Report};

use crate::accepts::{INHERITED, KNOWN_VIOLATION, absent, listing, opted_out};
use crate::arguments::Block;
use crate::estimates::{estimate, held, meeting, rests_on, taken as taken_of};
use crate::heading::OWN_TRANSIENTS;
use crate::inputs::Listed;
use crate::pool_shared::inherited_sentences;
use crate::words::{
    UNLISTED, and, code, fails, hooks, line, named, natural_set, natural_sorted, note, python_max,
    refusals, sentence, single, strip,
};
use crate::worst::{Of, Worst, at_worst, distinct, figure_holds, worst};

#[cfg(test)]
#[path = "voltages_tests.rs"]
mod tests;

/// The unit of the voltage check's figures, as its report states them.
const VOLTS: &str = "V";

/// The reader of Ledare's estimates whose listing the row takes them by,
/// as its `--estimate-reader` names it (`voltages_estimates_listing`).
const READER: &str = "voltages";

/// What the block states its forward-biased junctions with, as the
/// acceptance of those that a finding bears out names it, and as what
/// accepts such an item (`Item.accepted_by`): the schematic's
/// `ForwardBiased` statements. An entry of the exceptions file accepts an
/// item as every family's does (`KNOWN_VIOLATION`).
pub const FORWARD_BIAS: &str = "forward_bias";

/// What accepts an item that the block's own figure for its class's
/// transients holds and that meets it, in place of the figure that holds it
/// at DC (`Item.accepted_by`): a `transient_figure` entry in its exceptions
/// file.
pub const OWN_FIGURE: &str = "transient_figure";

/// The distinct `words`, in the order first found (`dict.fromkeys`).
fn ordered<'a>(words: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    let mut found: Vec<&str> = Vec::new();
    for word in words {
        if !found.contains(&word) {
            found.push(word);
        }
    }
    found
}

/// A finding's fraction of a period past its figure, 0 where the report
/// gives none, as Python reads an unset `past`.
fn fraction(finding: &Finding) -> f64 {
    finding.past.as_option().map_or(0.0, |past| past.fraction)
}

/// What the block's own figures for its classes' transients hold of `met`,
/// the items over their DC figures over the activities' periods that meet
/// them, a sentence a class, in the classes' order: how many, the figure,
/// the worst ratio to the DC figure, to three significant figures, and the
/// longest time past it, each naming its items, and why the block gives it
/// (`_own_transients`). Refused where `python_max` is.
pub fn own_transients(met: &[&Finding]) -> Result<Vec<Sentence>, String> {
    let mut by_class: Vec<(&str, Vec<&Finding>)> = Vec::new();
    for &finding in met {
        let class = finding.device_class.as_str();
        match by_class.iter_mut().find(|(found, _)| *found == class) {
            Some((_, found)) => found.push(finding),
            None => by_class.push((class, vec![finding])),
        }
    }
    by_class.sort_by(|a, b| a.0.cmp(b.0));
    let mut sentences = Vec::new();
    for (class, found) in by_class {
        let figure = found[0]
            .transient_figure
            .as_option()
            .cloned()
            .unwrap_or_default();
        let limits = distinct(found.iter().map(|f| f.limit_v));
        let of = match limits.as_slice() {
            [limit] => format!("{} V", format_g(*limit)),
            _ => "their DC figures".to_string(),
        };
        // To three significant figures, as two read "1.0" of an item past
        // 3.63 V by up to 4 % of it.
        let top = format_general(python_max(found.iter().map(|f| f.ratio))?, 3);
        let worst = natural_set(
            found
                .iter()
                .filter(|f| format_general(f.ratio, 3) == top)
                .map(|f| f.item.clone()),
        );
        let longest = python_max(found.iter().map(|f| fraction(f)))?;
        let at = natural_set(
            found
                .iter()
                .filter(|f| percent(fraction(f)) == percent(longest))
                .map(|f| f.item.clone()),
        );
        let s = if found.len() > 1 { "s" } else { "" };
        sentences.push(note(format!(
            "Its activities put {} item{s} past {of}, within the block's own figure for \
             `{class}`'s transients, at most {} of the figure that holds each at DC for at most \
             {} of a period: worst {top} of {of}, {}, and past it for at most {} of a period, {}. \
             A `transient_figure` entry in its exceptions file gives it in place of the DC \
             figure: {}",
            found.len(),
            format_g(figure.peak),
            percent(figure.duty),
            named(&worst, 3),
            percent(longest),
            named(&at, 3),
            figure.why
        )));
    }
    Ok(sentences)
}

/// The quantities of `findings` in words, in the order first found, plain
/// and as code, each of their figures' keys, as code, in their order, where
/// `classes` (`quantities_of`): "V_GB" and "`V_GB`", "V_GB of `core:
/// nmos`" and "`V_GB` of `core: nmos`".
fn quantities_of(findings: &[&Finding], classes: bool) -> (String, String) {
    let quantities = ordered(findings.iter().map(|f| f.quantity.as_str()));
    let mut label = and(&quantities);
    let coded: Vec<String> = quantities.iter().map(|q| code(q)).collect();
    let mut coded_label = and(&coded);
    if classes {
        let figures: BTreeSet<String> = findings.iter().map(|f| figure_of(f)).collect();
        let figures: Vec<String> = figures.iter().map(|figure| code(figure)).collect();
        let names = and(&figures);
        label = format!("{label} of {names}");
        coded_label = format!("{coded_label} of {names}");
    }
    (label, coded_label)
}

/// Every finding of the row's report, an item each, in the report's order:
/// the use's supply against each class, then the DC states', then the
/// activities', each with its value, figure and ratio in volts, where it
/// was worst, what accepts it (`accepted_by`) and why (`accepted`): the
/// block's statement of a forward-biased junction, `FORWARD_BIAS`, its own
/// figure for the class's transients that it meets, `OWN_FIGURE`, or the
/// entry of its exceptions file that the test marks it with,
/// `KNOWN_VIOLATION`, with the entry's bound as the row lists it, and the
/// entry's name where it isn't the item's own (`accepted_as`), where the
/// row lists that entry (`listed`): the test marks every finding of an item
/// that an entry accepts, as the split lists the entry on the rows of those
/// that it covers over their figures alone, so that what accepts an item on
/// a row is what the row lists; the estimate that holds it and why no
/// figure does, and the device and the nodes that a view shows it by.
/// Map from `(list, finding_index)` to `(direct_instance, child_target)` for
/// inherited voltage findings on a report or row.
type InheritedMap = HashMap<(List, usize), (String, String)>;

fn items(report: &Report, listed: &Listed, row_inherited: &InheritedMap) -> Vec<Item> {
    let entries = listed.entries(CHECK);
    let mut found = Vec::with_capacity(
        report.supplies.len() + report.terminals.len() + report.transients.len(),
    );
    for list in [List::Supplies, List::Terminals, List::Transients] {
        for (idx, f) in voltages_reading::list(report, list).iter().enumerate() {
            let devices = if f.kind.is_empty() || f.device.is_empty() {
                Vec::new()
            } else {
                vec![f.device.clone()]
            };
            let nets: Vec<String> = ordered(f.causes.iter().map(|c| c.node.as_str()))
                .into_iter()
                .map(str::to_string)
                .collect();
            let met = f.transient_figure.as_option().filter(|t| t.met);
            let none = String::new;
            let inh = row_inherited.get(&(list, idx));
            let places = if let Some((instance, child)) = inh {
                vec![Place {
                    devices,
                    nets,
                    cell: instance.clone(),
                    child: child.clone(),
                    ..Place::default()
                }]
            } else if devices.is_empty() && nets.is_empty() {
                Vec::new()
            } else {
                vec![Place {
                    devices,
                    nets,
                    ..Place::default()
                }]
            };
            // Why the block accepts it, what accepts it, the entry's name
            // where it isn't the item's own, and the entry's bound.
            let (accepted, accepted_by, accepted_as, at_most) = if !f.stated.is_empty() {
                (f.stated.clone(), FORWARD_BIAS.to_string(), none(), None)
            } else if let Some(figure) = met {
                (figure.why.clone(), OWN_FIGURE.to_string(), none(), None)
            } else if inh.is_some() {
                (none(), INHERITED.to_string(), none(), None)
            } else if let Some(entry) = (!f.known_by.is_empty())
                .then(|| entries.get(&f.known_by))
                .flatten()
            {
                let named = if f.known_by == f.item {
                    none()
                } else {
                    f.known_by.clone()
                };
                (
                    f.known.clone(),
                    KNOWN_VIOLATION.to_string(),
                    named,
                    entry.at_most,
                )
            } else {
                (none(), none(), none(), None)
            };
            found.push(Item {
                item: f.item.clone(),
                quantity: f.quantity.clone(),
                held: figure_holds(&f.unchecked, f.limit_v),
                value: f.volts,
                limit: f.limit_v,
                ratio: f.ratio,
                unit: VOLTS.to_string(),
                over: f.over,
                state: f.state.clone(),
                condition: f.condition.clone(),
                time_s: f.time_s,
                accepted,
                accepted_by,
                accepted_as,
                at_most,
                estimate: f.estimate.clone(),
                unchecked: f.unchecked.clone(),
                places,
                ..Item::default()
            });
        }
    }
    found
}

/// The words of a stale statement of forward bias (`Note`'s
/// `STALE_FORWARD_BIAS`), of its item and the reason of the entry that
/// accepts it: "`M5: forward V_DB` stated forward-biased, for which the bench
/// gives no evidence, accepted: <why>"; of the composer and of the gate.
pub fn stale_words(stale: &Note) -> String {
    let item = stale.items.first().map_or("", String::as_str);
    let accepted = if stale.why.is_empty() {
        String::new()
    } else {
        format!(", accepted: {}", stale.why)
    };
    format!(
        "{} stated forward-biased, for which the bench gives no evidence{accepted}",
        code(item)
    )
}

/// Whether a judged item of a row is held to the row's figures, as the row
/// rates it and names its worst: held by a figure (`figure_holds`), and
/// neither stated forward-biased nor held by the block's own figure for
/// its class's transients; of the composer's rating and worst and of the
/// gate.
pub fn rated(item: &Item) -> bool {
    figure_holds(&item.unchecked, item.limit)
        && item.accepted_by != FORWARD_BIAS
        && item.accepted_by != OWN_FIGURE
}

/// Whether a row's judged items that its figures hold (`rated`) include
/// one over its figure, which rates the row Not OK; of the composer and of
/// the gate.
pub fn row_over(items: &[Item]) -> bool {
    judged_items(items).into_iter().any(|i| rated(i) && i.over)
}

/// Ledare's figures of `estimate` that `estimated` gives, by the figure's
/// key, of those that `figures` names, in the keys' order.
fn ledares(
    estimated: &BTreeMap<(String, String), f64>,
    estimate: &str,
    figures: impl Fn(&str) -> bool,
) -> Vec<(String, f64)> {
    estimated
        .iter()
        .filter(|((name, figure), _)| name == estimate && figures(figure))
        .map(|((_, figure), limit)| (figure.clone(), *limit))
        .collect()
}

/// A row's line, `Voltages: <part>`, of `report`, the row's findings as the
/// split of the voltage check's report gives them, judged already; what the
/// block lists of the check on the row, `listed`; what fails the row,
/// `problems`; and Ledare's estimated figure of each finding that an
/// estimate held, by its estimate and its figure's key, as the action held
/// it, `estimated` (`_voltages_line`). Refused, in Python's words, where
/// table.py raises: a figure of the block's own that it gives no reason
/// for (`given`), a ratio that doesn't round, and a bound of what the block
/// lists (`listing`).
pub fn voltages_line(
    report: &Report,
    block: &Block,
    listed: &Listed,
    part: &str,
    problems: &[String],
    estimated: &BTreeMap<(String, String), f64>,
) -> Result<Line, String> {
    voltages_line_with_inherited(
        report,
        block,
        listed,
        part,
        problems,
        estimated,
        &HashMap::new(),
        &[],
    )
}

#[allow(clippy::too_many_arguments)]
fn voltages_line_with_inherited(
    report: &Report,
    block: &Block,
    listed: &Listed,
    part: &str,
    problems: &[String],
    estimated: &BTreeMap<(String, String), f64>,
    row_inherited: &InheritedMap,
    row_inherited_children: &[InheritedChildSummary],
) -> Result<Line, String> {
    let name = format!("Voltages: {part}");
    let taken = taken_of(listed, block, READER, &report.pdk, "");
    let mut by = String::new();
    let mut checked = CheckedBy::default();
    let findings: Vec<&Finding> = report
        .supplies
        .iter()
        .chain(&report.terminals)
        .chain(&report.transients)
        .collect();
    if report.unchecked.is_empty() && report.error.is_empty() {
        let sources = ordered(
            findings
                .iter()
                .filter(|f| f.estimate.is_empty() && f.unchecked.is_empty())
                .flat_map(|f| f.sources.iter().map(String::as_str)),
        );
        if !sources.is_empty() {
            let kind = kind(report.kind.to_i32());
            by = format!("{} ({kind})", sources.join("; "));
            checked.sources = sources
                .iter()
                .map(|source| Source {
                    words: source.to_string(),
                    ..Source::default()
                })
                .collect();
            checked.kind = kind.to_string();
        }
        let evidence = if part == "supply" {
            let evidence = format!(
                "the use's highest supply, {} V, against each class",
                format_general(report.supply_v, 4)
            );
            checked.measured = evidence.clone();
            evidence
        } else {
            let quantities: Vec<String> = ordered(findings.iter().map(|f| f.quantity.as_str()))
                .into_iter()
                .map(code)
                .collect();
            let mut evidence = and(&quantities);
            checked.measured = evidence.clone();
            let hooks = hooks(&report.states, &report.activities, &mut checked);
            if !hooks.is_empty() {
                evidence = format!("{evidence} at {hooks}, at {}", report.conditions);
                checked.conditions = report.conditions.clone();
            }
            evidence
        };
        if !evidence.is_empty() {
            by = if by.is_empty() {
                evidence
            } else {
                format!("{by}: {evidence}")
            };
        }
    }
    let found: Vec<&Finding> = report.terminals.iter().chain(&report.transients).collect();
    let mut held_by: Vec<(&str, &EstimatedFigure)> = Vec::new();
    for e in &report.estimated {
        if e.held != 0 && !held_by.iter().any(|(name, _)| *name == e.estimate) {
            held_by.push((&e.estimate, e));
        }
    }
    // An override is per class/polarity figure. An estimate can still hold
    // another class on this row, or on another row, at its original figure;
    // and a figure that the block gives and the holding refused, the
    // estimate's own, holds nothing (`own_figure` unset), so that the row
    // says and structures it as the estimate's, beside one that is applied.
    let mut row_figures: Dict<Dict<f64>> = Dict::new();
    for (estimate, figures) in &taken.figures.items {
        let mut held_here = Dict::new();
        for (figure, value) in &figures.items {
            if found
                .iter()
                .any(|f| f.estimate == *estimate && figure_of(f) == *figure && f.own_figure)
            {
                held_here.set(figure, *value);
            }
        }
        row_figures.set(estimate, held_here);
    }
    let mut row = Taken {
        declined: taken.declined.clone(),
        ..Taken::default()
    };
    for (name, why) in &taken.overridden.items {
        if row_figures
            .get(name)
            .is_some_and(|figures| !figures.is_empty())
        {
            row.overridden.set(name, why.clone());
        }
    }
    for (name, figures) in &row_figures.items {
        if !figures.is_empty() {
            row.figures.set(name, figures.clone());
        }
    }
    let original = Taken {
        declined: taken.declined.clone(),
        ..Taken::default()
    };
    let short_of = |given: bool| -> HashSet<&str> {
        found
            .iter()
            .filter(|f| {
                !f.estimate.is_empty() && f.over && applied_figure(f, &row).is_some() == given
            })
            .map(|f| f.estimate.as_str())
            .collect()
    };
    let short = short_of(false);
    let overridden_short = short_of(true);

    // Each estimate that held an item of the row: at its own figures, where
    // the block takes it, and at the block's own figures in their place.
    let mut held_estimates: Vec<(String, String, &EstimatedFigure)> = Vec::new();
    let mut overridden_estimates: Vec<(String, &EstimatedFigure)> = Vec::new();
    let mut given_sentences: Vec<Sentence> = Vec::new();
    let joined = |by: &mut String, what: String| {
        *by = if by.is_empty() {
            what
        } else {
            format!("{by}; {what}")
        };
    };
    for &(name, e) in &held_by {
        let (ours, theirs): (Vec<&Finding>, Vec<&Finding>) = found
            .iter()
            .copied()
            .filter(|f| f.estimate == name)
            .partition(|f| applied_figure(f, &row).is_some());
        let declined = row.declined.contains(name);
        if !theirs.is_empty() && !declined {
            let (label, coded) = quantities_of(&theirs, !ours.is_empty());
            joined(&mut by, format!("{coded} by {}", estimate(e)));
            let keys: BTreeSet<String> = theirs.iter().map(|f| figure_of(f)).collect();
            checked.estimates.push(HeldEstimate {
                ledares: figures(&ledares(estimated, name, |figure| keys.contains(figure))),
                unit: VOLTS.to_string(),
                short: short.contains(name),
                ..held(e, &label, &original)
            });
            held_estimates.push((label, coded, e));
        } else if declined {
            let of: Vec<&Finding> = found
                .iter()
                .copied()
                .filter(|f| f.estimate == name)
                .collect();
            let (label, _) = quantities_of(&of, false);
            checked.estimates.push(HeldEstimate {
                unit: VOLTS.to_string(),
                ..held(e, &label, &original)
            });
        }
        if !ours.is_empty() {
            let (label, coded) = quantities_of(&ours, !theirs.is_empty());
            joined(
                &mut by,
                format!(
                    "{coded} by the block's own figure, in place of {}",
                    estimate(e)
                ),
            );
            let own = row.figures.get(name);
            let given_here = ledares(estimated, name, |figure| {
                own.is_some_and(|own| own.contains(figure))
            });
            let pairs: Vec<(&str, f64)> = given_here
                .iter()
                .map(|(figure, limit)| (figure.as_str(), *limit))
                .collect();
            given_sentences.push(crate::estimates::given(e, &row, &pairs, VOLTS)?);
            checked.estimates.push(HeldEstimate {
                ledares: figures(&given_here),
                unit: VOLTS.to_string(),
                short: overridden_short.contains(name),
                ..held(e, &label, &row)
            });
            overridden_estimates.push((label, e));
        }
    }
    // Each estimate that the block declines of a finding of the row's, as
    // declined, where the report counts none that it held, so that what the
    // row leaves unchecked says whose reason it is of its structure.
    for f in &found {
        if f.estimate.is_empty()
            || !row.declined.contains(&f.estimate)
            || checked.estimates.iter().any(|e| e.estimate == f.estimate)
        {
            continue;
        }
        let of: Vec<&Finding> = found
            .iter()
            .copied()
            .filter(|g| g.estimate == f.estimate)
            .collect();
        let (label, _) = quantities_of(&of, false);
        let why = row.declined.get(&f.estimate).cloned().unwrap_or_default();
        checked.estimates.push(HeldEstimate {
            estimate: f.estimate.clone(),
            holds: label,
            taken: held_estimate::Taken::DECLINED.into(),
            why,
            unit: VOLTS.to_string(),
            ..HeldEstimate::default()
        });
    }
    // The block's own figures for its classes' transients that hold an
    // item, and whether one that they hold falls short of them.
    let owned: Vec<&Finding> = report
        .transients
        .iter()
        .filter(|f| f.transient_figure.is_set())
        .collect();
    let classes: BTreeSet<&str> = owned.iter().map(|f| f.device_class.as_str()).collect();
    for class in classes {
        by = format!(
            "{by}; the transients of `{class}` by the block's own figure, in place of the \
             figures that hold them at DC"
        );
    }
    let own_short = owned.iter().any(|f| {
        f.transient_figure
            .as_option()
            .is_some_and(|figure| !figure.met)
    });

    // What a line rated `rating` rests on: the estimates that it holds
    // (`rests_on`), and the block's own figures for its classes'
    // transients, of an OK line where they hold an item, of a Not OK one
    // where one that they hold falls short.
    let resting = |rating: Rating| -> (String, Vec<Resting>) {
        let theirs: Vec<(&str, &EstimatedFigure)> = held_estimates
            .iter()
            .map(|(label, _, e)| (label.as_str(), *e))
            .collect();
        let ours: Vec<(&str, &EstimatedFigure)> = overridden_estimates
            .iter()
            .map(|(label, e)| (label.as_str(), *e))
            .collect();
        let short: Vec<&str> = short.iter().copied().collect();
        let overridden_short: Vec<&str> = overridden_short.iter().copied().collect();
        let (_, mut clauses) = rests_on(&theirs, &original, rating, &short);
        clauses.extend(rests_on(&ours, &row, rating, &overridden_short).1);
        if !owned.is_empty() && (rating != Rating::NOT_OK || own_short) {
            clauses.push(Resting {
                words: OWN_TRANSIENTS.to_string(),
                kind: resting::Kind::OWN_TRANSIENTS.into(),
                ..Resting::default()
            });
        }
        let words: Vec<&str> = clauses.iter().map(|c| c.words.as_str()).collect();
        (words.join("; "), clauses)
    };
    let row_items = items(report, listed, row_inherited);
    let inh_sentences = inherited_sentences(block, row_inherited_children);
    let made = |line: Line, rating: Rating| -> Line {
        let (resting, rests_on) = resting(rating);
        Line {
            family: Family::VOLTAGES.into(),
            key: CHECK.to_string(),
            bound: Bound::RATIO.into(),
            part: part.to_string(),
            resting,
            rests_on,
            items: row_items.clone(),
            ..line
        }
    };

    if !problems.is_empty() {
        let failed = if inh_sentences.is_empty() {
            single(&name, &by, fails(problems), Rating::NOT_OK)
        } else {
            let mut parts = vec![fails(problems)];
            parts.extend(inh_sentences);
            line(&name, &by, parts, Rating::NOT_OK)
        };
        return Ok(made(
            Line {
                checked_by: checked.into(),
                ..failed
            },
            Rating::NOT_OK,
        ));
    }
    if !report.unchecked.is_empty() {
        let line = opted_out(&name, CHECK, listed, &report.unchecked);
        return Ok(Line {
            family: Family::VOLTAGES.into(),
            bound: Bound::RATIO.into(),
            part: part.to_string(),
            items: row_items,
            ..line
        });
    }
    if report.device_count == 0 {
        let line = absent(&name, "Circuit inventory: no device", "No device");
        return Ok(Line {
            family: Family::VOLTAGES.into(),
            key: CHECK.to_string(),
            bound: Bound::RATIO.into(),
            part: part.to_string(),
            items: row_items,
            ..line
        });
    }
    let judged: Vec<&Finding> = judged(report).into_iter().map(|k| at(report, k)).collect();
    let met: Vec<&Finding> = judged
        .iter()
        .copied()
        .filter(|f| f.transient_figure.as_option().is_some_and(|t| t.met))
        .collect();
    let held_findings: Vec<&Finding> = judged
        .iter()
        .copied()
        .filter(|f| {
            f.unchecked.is_empty()
                && f.stated.is_empty()
                && f.limit_v != 0.0
                && !met.iter().any(|m| std::ptr::eq(*m, *f))
        })
        .collect();
    let mut sentences: Vec<Sentence> = Vec::new();
    if let Some((worst, of)) = worst_of_items(&row_items)? {
        sentences.push(at_worst(&worst, &of));
    }
    sentences.extend(own_transients(&met)?);
    // The block's statements of its forward-biased junctions: those that a
    // finding bears out, which the layout marks and rings, and those for
    // which the bench gives no evidence, a shortfall, accepted with its
    // reason where listed.
    let stated = natural_set(
        judged
            .iter()
            .filter(|f| !f.stated.is_empty())
            .map(|f| f.item.clone()),
    );
    if !stated.is_empty() {
        sentences.push(sentence(
            format!(
                "{} stated forward-biased, marked and ringed",
                named(&stated, 3)
            ),
            Acceptance {
                statement: FORWARD_BIAS.to_string(),
                items: stated
                    .iter()
                    .map(|item| AcceptedItem {
                        item: item.clone(),
                        why: judged
                            .iter()
                            .find(|f| f.item == *item)
                            .map_or_else(String::new, |f| f.stated.clone()),
                        ..AcceptedItem::default()
                    })
                    .collect(),
                ..Acceptance::default()
            },
        ));
    }
    for statement in &report.stale_forward_bias {
        let stale = Note {
            kind: NoteKind::STALE_FORWARD_BIAS.into(),
            items: vec![statement.item.clone()],
            why: statement.known.clone(),
            ..Note::default()
        };
        sentences.push(sentence(stale_words(&stale), stale));
    }
    let beyond: Vec<&Finding> = judged
        .iter()
        .copied()
        .filter(|f| f.transient_figure.as_option().is_some_and(|t| !t.met))
        .collect();
    if !beyond.is_empty() {
        let items = natural_sorted(beyond.iter().map(|f| f.item.clone()).collect());
        let classes: BTreeSet<String> = beyond.iter().map(|f| code(&f.device_class)).collect();
        let classes: Vec<String> = classes.into_iter().collect();
        sentences.push(note(format!(
            "{} beyond the block's own figure for {}'s transients",
            named(&items, 3),
            and(&classes)
        )));
    }
    sentences.extend(listing(CHECK, listed, &HashMap::new(), false)?);
    sentences.extend(inh_sentences);
    sentences.extend(given_sentences);
    // The quantities that no figure holds, by why, each once, in the order
    // first found: the PDK's, or the block's where it declines the estimate
    // that would.
    let mut unchecked: Vec<(&str, Vec<String>, LeftOut)> = Vec::new();
    for finding in &judged {
        if finding.unchecked.is_empty() {
            continue;
        }
        let at = match unchecked
            .iter()
            .position(|(why, _, _)| *why == finding.unchecked)
        {
            Some(at) => at,
            None => {
                unchecked.push((
                    &finding.unchecked,
                    Vec::new(),
                    LeftOut {
                        why: finding.unchecked.clone(),
                        whose: Whose::REPORT.into(),
                        ..LeftOut::default()
                    },
                ));
                unchecked.len() - 1
            }
        };
        let (_, coded, left_out) = &mut unchecked[at];
        // The block's where a finding of the reason's carries an estimate
        // that it declines, as `left_out_problems` derives it.
        if findings.iter().any(|f| {
            f.unchecked == finding.unchecked
                && !f.estimate.is_empty()
                && row.declined.contains(&f.estimate)
        }) {
            left_out.whose = Whose::BLOCK.into();
        }
        let quantity = code(&finding.quantity);
        if !coded.contains(&quantity) {
            coded.push(quantity);
            left_out.what.push(finding.quantity.clone());
        }
    }
    for (why, coded, left_out) in unchecked {
        sentences.push(sentence(
            format!("{} unchecked: {why}", and(&coded)),
            left_out,
        ));
    }
    if part != "supply" {
        let no_operating_point = if part == "transients" {
            ""
        } else {
            report.no_operating_point.as_str()
        };
        sentences.extend(refusals(no_operating_point, &report.no_activity));
    }
    // Rated on what a figure holds: unlisted where none does, as the PDK
    // gives none; Unchecked where the block declines an estimate that held
    // some of it, as it leaves that part out.
    let declined = held_by.iter().any(|(name, _)| row.declined.contains(name));
    let rating = if row_over(&row_items) || !report.stale_forward_bias.is_empty() {
        Rating::NOT_OK
    } else if declined {
        Rating::UNCHECKED
    } else if !held_findings.is_empty() || !met.is_empty() || !stated.is_empty() {
        Rating::OK
    } else {
        UNLISTED
    };
    // An estimate's items that the block's own figure for their class's
    // transients holds meet that figure, not the estimate's.
    let own_held: HashSet<&str> = met
        .iter()
        .filter(|f| !f.estimate.is_empty())
        .map(|f| f.estimate.as_str())
        .collect();
    if rating == Rating::NOT_OK {
        for (_, coded, e) in &held_estimates {
            if short.contains(e.estimate.as_str()) {
                continue;
            }
            let mut met = meeting(e, coded, "item");
            if own_held.contains(e.estimate.as_str()) {
                met.words += ", or, in transients, the block's own figure";
            }
            sentences.push(met);
        }
    }
    Ok(made(
        Line {
            checked_by: checked.into(),
            ..line(&name, &by, sentences, rating)
        },
        rating,
    ))
}

/// The voltages' rows, in their order (`_VOLTAGE_PARTS`): the voltage check
/// keeps one listing key, `voltages`; only its presentation is split.
pub const PARTS: [&str; 5] = [
    "supply",
    "gate and channel",
    "junctions",
    "passives",
    "transients",
];

/// The row of a measured quantity, or of an unmeasured listed item
/// (`_voltage_part`).
pub fn voltage_part(quantity: &str) -> &'static str {
    if quantity == "supply" {
        return "supply";
    }
    if quantity.starts_with("forward ")
        || quantity.starts_with("reverse ")
        || ["V_AC", "forward_bias", "reverse_bias"].contains(&quantity)
    {
        return "junctions";
    }
    if quantity == "V_AB" || quantity == "across" {
        return "passives";
    }
    "gate and channel"
}

/// How many levels below the top a module may stand in the walk of the
/// circuit's inventory, as the sign-off's walks of a circuit bound theirs
/// (symmetry/names.rs's `LEVELS`, 300): Python's recursion, near 1,000
/// frames, raised past a depth that its callers' frames moved, where this
/// refuses the same depth from every caller, as no circuit nests so deep.
pub const LEVELS: usize = 300;

/// Python's RecursionError's words, of a module that places itself, or of
/// one `LEVELS` deep.
const RECURSION: &str = "maximum recursion depth exceeded";

/// The rows of the supply, the junctions and the passives that a device of
/// `kind` is a subject of, where the check couldn't measure
/// (`_voltage_inventory`'s `subjects`): an arm of every kind, none a
/// wildcard, so that a new kind stops the compiler here until it is given
/// its rows (decisions/schematics.md, "Code that branches on a device's
/// kind matches every kind"). Gate and channel, the MOSFETs' alone, is a
/// comparison with one kind, which the walk makes apart, as that decision
/// leaves a filter of MOSFETs.
fn rows_of(kind: &device::Kind) -> &'static [&'static str] {
    match kind {
        device::Kind::Mosfet(_) => &["supply", "junctions"],
        device::Kind::PdkResistor(_) => &["supply", "passives"],
        device::Kind::PdkCapacitor(_) => &["supply", "passives"],
        device::Kind::PdkDiode(_) => &["supply", "junctions"],
        // The ideal elements, of testbenches alone, which no row is of.
        device::Kind::IdealResistor(_)
        | device::Kind::IdealCapacitor(_)
        | device::Kind::IdealInductor(_)
        | device::Kind::VoltageSource(_)
        | device::Kind::CurrentSource(_)
        | device::Kind::Vcvs(_)
        | device::Kind::Vccs(_)
        | device::Kind::Switch(_) => &[],
    }
}

/// The rows that apply where the check couldn't measure, from the circuit
/// that its action read (`_voltage_inventory`): each part of `PARTS` but
/// Transients that a device of the circuit, at any level, is of
/// (`rows_of`). No figure is judged from it. Refused where table.py raises,
/// in its words, the first refusal that its walk meets, depth first: a
/// module that the circuit places but doesn't have, its KeyError, and a
/// module that places itself, its RecursionError. A walk past `LEVELS` is
/// refused too, as that RecursionError, where table.py walks on to its
/// recursion's limit, near 1,000 frames. Each module is walked once, its
/// height kept, so that a module met again lower down than where it was
/// walked refuses where its walk would have gone past `LEVELS`, before the
/// walk goes on. So the limit can change which refusal is said, not only
/// add one: where a module met again would go past `LEVELS` and a missing
/// module follows it, table.py walks the module again, within its limit,
/// and raises the missing one's KeyError, where this says the
/// RecursionError.
pub fn voltage_inventory(package: &Package) -> Result<BTreeSet<&'static str>, String> {
    let modules: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|module| (module.name.as_str(), module))
        .collect();
    let mut found = BTreeSet::new();
    // Each module walked, by name, with its height: the levels that its walk
    // goes down, itself among them.
    let mut heights: HashMap<&str, usize> = HashMap::new();
    // The walk's path: each module's name, the next of its instances to walk
    // and the height below it found so far.
    let mut path: Vec<(&str, usize, usize)> = Vec::new();
    let mut enter = |name: &str,
                     path: &mut Vec<(&str, usize, usize)>,
                     heights: &HashMap<&str, usize>|
     -> Result<Option<usize>, String> {
        let level = path.len();
        let Some(module) = modules.get(name) else {
            return Err(ledare_literals::quoted(name));
        };
        if level >= LEVELS || path.iter().any(|(on, _, _)| *on == name) {
            return Err(RECURSION.to_string());
        }
        if let Some(&height) = heights.get(name) {
            if level + height > LEVELS {
                return Err(RECURSION.to_string());
            }
            return Ok(Some(height));
        }
        if let Some(netlist) = netlist(module) {
            for kind in netlist.devices.iter().filter_map(|d| d.kind.as_ref()) {
                found.extend(rows_of(kind));
                // A filter of MOSFETs, a comparison with one kind, which a
                // new kind is none of.
                if matches!(kind, device::Kind::Mosfet(_)) {
                    found.insert("gate and channel");
                }
            }
        }
        Ok(None)
    };
    let top = package.top.as_str();
    let top_name = modules.get_key_value(top).map_or(top, |(name, _)| *name);
    if enter(top_name, &mut path, &heights)?.is_none() {
        path.push((top_name, 0, 1));
    }
    while let Some(&(name, next, below)) = path.last() {
        let module = modules[name];
        let instances = netlist(module).map_or(&[][..], |n| n.instances.as_slice());
        if let Some(instance) = instances.get(next) {
            path.last_mut().expect("a module on the path").1 += 1;
            let child = instance.module.as_str();
            let child = modules
                .get_key_value(child)
                .map_or(child, |(name, _)| *name);
            match enter(child, &mut path, &heights)? {
                Some(height) => {
                    let parent = path.last_mut().expect("a module on the path");
                    parent.2 = parent.2.max(height + 1);
                }
                None => path.push((child, 0, 1)),
            }
            continue;
        }
        path.pop();
        heights.insert(name, below);
        if let Some(parent) = path.last_mut() {
            parent.2 = parent.2.max(below + 1);
        }
    }
    Ok(found)
}

/// A module's netlist, None of one of another body.
fn netlist(module: &Module) -> Option<&Netlist> {
    match &module.body {
        Some(module::Body::Netlist(netlist)) => Some(netlist.as_ref()),
        _ => None,
    }
}

/// The words of what the voltage test's crate raised, as Python's
/// exception says them (`str` of it).
fn raised(raised: Raised) -> String {
    match raised {
        Raised::Key(key) => ledare_literals::quoted(&key),
        Raised::Value(words) | Raised::Overflow(words) => words.to_string(),
        Raised::ZeroDivision => "float division by zero".to_string(),
    }
}

/// The report's opt-out's fields, as `pool_reading` reads them.
fn declared(report: &Report) -> Declared {
    Declared {
        cell: report.cell.clone(),
        declared: report.declared.clone(),
        no_operating_point: report.no_operating_point.clone(),
        no_activity: report.no_activity.clone(),
        pdk: report.pdk.clone(),
        unchecked: report.unchecked.clone(),
    }
}

/// The voltage check's rows, of its report, `report`, as the action wrote it
/// (`voltages_lines`): the report held by what the block takes of Ledare's
/// estimates and by its own figures for its classes' transients (`hold`,
/// whose marks `apply_held` makes on a copy, which leaves `report` as the
/// action wrote it), judged by what the block lists, its listing validated
/// and its nodes' coverage taken whole; then each finding, accepted entry
/// and issue on the row of its quantity, but the findings that a block's
/// own figure for their class's transients holds, on Transients; a row in
/// each of `PARTS`' order, `voltages_line`'s of the row's report, or
/// Unlisted where it has nothing, as the table's other absent lines. Where
/// the check couldn't measure, the rows that apply are the circuit's
/// (`voltage_inventory`), or, of a caller without one, the first three where
/// the block has a device. Refused, in table.py's words and order: what
/// `hold` and `known_issues` raise, a forward bias of a device of neither
/// polarity, an estimate's issue that no row holds, the inventory's, and
/// each row's.
pub fn voltages_lines(
    report: &Report,
    block: &Block,
    listed: &Listed,
    circuit: Option<&Package>,
) -> Result<Vec<Line>, String> {
    voltages_lines_with_inheritance(
        report,
        block,
        listed,
        circuit,
        &PoolInheritanceInputs::default(),
    )
}

/// Like [`voltages_lines`], applying verified direct-child inheritance via
/// `pool_inheritance::inherit_voltages` and splitting inherited findings onto
/// the same voltage rows as their quantities.
pub fn voltages_lines_with_inheritance(
    report: &Report,
    block: &Block,
    listed: &Listed,
    circuit: Option<&Package>,
    inheritance: &PoolInheritanceInputs<'_, Report>,
) -> Result<Vec<Line>, String> {
    voltages_lines_with_section(report, block, listed, circuit, inheritance, &|_| {
        Section::KnownViolations
    })
}

/// Like [`voltages_lines_with_inheritance`], naming each item's exceptions
/// section via `section` (`Section::listed` against `PdkList`).
pub fn voltages_lines_with_section(
    report: &Report,
    block: &Block,
    listed: &Listed,
    circuit: Option<&Package>,
    inheritance: &PoolInheritanceInputs<'_, Report>,
    section: &CheckSection<'_>,
) -> Result<Vec<Line>, String> {
    let taken = taken_of(listed, block, READER, &report.pdk, "");
    let mut estimated: BTreeMap<(String, String), f64> = BTreeMap::new();
    for f in report.terminals.iter().chain(&report.transients) {
        if !f.estimate.is_empty() && f.unchecked.is_empty() {
            estimated.insert((f.estimate.clone(), figure_of(f)), f.limit_v);
        }
    }
    let mut figures: Dict<TransientFigure> = Dict::new();
    for (class, figure) in &listed.transient_figures.items {
        figures.set(
            class,
            TransientFigure {
                peak: figure.peak,
                duty: figure.duty,
                why: figure.why.clone(),
            },
        );
    }
    let holding = hold(report, &taken, &figures);
    let mut held = report.clone();
    apply_held(&mut held, &holding.events);
    if let Some(kind) = &holding.refused {
        return Err(ledare_literals::quoted(kind));
    }
    let known = listed.entries(CHECK);
    let mut common: Vec<String> = Vec::new();
    let no_check = listed.why_unchecked(CHECK);
    let target = block.label.as_str();
    // The opt-out's verdict of the entries `entries`, as the test gives
    // it, marking the report unchecked for the opt-out's reason.
    let opt_out = |held: &mut Report, entries: &[&str]| -> Option<Vec<String>> {
        let absent = if held.device_count != 0 { "" } else { SUBJECT };
        let given = OptOut {
            target,
            no_check,
            absent,
            unanswered: held.unanswered,
        };
        let (verdict, unchecked) =
            opt_out_verdict_with_section(&declared(held), CHECK, READS, given, entries, section);
        if let Some(why) = unchecked {
            held.unchecked = why;
        }
        verdict
    };
    let mut items: Vec<&str> = known.items.iter().map(|(item, _)| item.as_str()).collect();
    items.sort();
    let (issues, inherited_map, residual_report): (Vec<(String, String)>, InheritedMap, Report) =
        if let Some(verdict) = opt_out(&mut held, &[]) {
            common.extend(verdict);
            // An invalid whole-check opt-out is shared. A stale entry beside a
            // valid opt-out still belongs only to its own quantity's row.
            let mut found = Vec::new();
            for item in items {
                for message in opt_out(&mut held, &[item]).unwrap_or_default() {
                    if !common.contains(&message) {
                        found.push((item.to_string(), message));
                    }
                }
            }
            (found, HashMap::new(), held.clone())
        } else if !held.error.is_empty() {
            common.push(held.error.clone());
            (Vec::new(), HashMap::new(), held.clone())
        } else {
            let entries: Vec<(String, pool_reading::Listed)> = known
                .items
                .iter()
                .map(|(item, entry)| {
                    (
                        item.clone(),
                        pool_reading::Listed {
                            why: entry.why.clone(),
                            at_most: entry.at_most,
                        },
                    )
                })
                .collect();
            let mut outcome = inherit_voltages(&held, inheritance);
            let notes = outcome.notes();
            let found = known_issues_with_section(
                &mut outcome.residual,
                &entries,
                &notes,
                &mut Vec::new(),
                section,
            )
            .map_err(raised)?;
            held.stale_forward_bias = outcome.residual.stale_forward_bias.clone();
            let inh_map: HashMap<(List, usize), (String, String)> = outcome
                .inherited
                .into_iter()
                .map(|inh| ((inh.list, inh.index), (inh.instance, inh.child)))
                .collect();
            for (dst, src) in held.supplies.iter_mut().zip(&outcome.residual.supplies) {
                dst.known = src.known.clone();
                dst.at_most = src.at_most;
                dst.known_by = src.known_by.clone();
            }
            let mut res_t = outcome.residual.terminals.iter();
            for (idx, dst) in held.terminals.iter_mut().enumerate() {
                if !inh_map.contains_key(&(List::Terminals, idx))
                    && let Some(src) = res_t.next()
                {
                    dst.known = src.known.clone();
                    dst.at_most = src.at_most;
                    dst.known_by = src.known_by.clone();
                }
            }
            let mut res_tr = outcome.residual.transients.iter();
            for (idx, dst) in held.transients.iter_mut().enumerate() {
                if !inh_map.contains_key(&(List::Transients, idx))
                    && let Some(src) = res_tr.next()
                {
                    dst.known = src.known.clone();
                    dst.at_most = src.at_most;
                    dst.known_by = src.known_by.clone();
                }
            }
            (found, inh_map, outcome.residual)
        };

    let mut rows: Vec<Report> = PARTS
        .iter()
        .map(|_| Report {
            supplies: Vec::new(),
            terminals: Vec::new(),
            transients: Vec::new(),
            estimated: Vec::new(),
            junction_diodes: Vec::new(),
            forward_biased: Vec::new(),
            stale_forward_bias: Vec::new(),
            ..held.clone()
        })
        .collect();
    let mut row_inherited: Vec<HashMap<(List, usize), (String, String)>> =
        PARTS.iter().map(|_| HashMap::new()).collect();
    let at = |part: &str| PARTS.iter().position(|p| *p == part).expect("a part");
    let mut by_item: HashMap<String, BTreeSet<&str>> = HashMap::new();
    let mut by_entry: HashMap<String, BTreeSet<&str>> = HashMap::new();
    let mut inherited_by_entry: HashMap<String, BTreeSet<&str>> = HashMap::new();
    let mut residual_over_by_item: HashMap<String, BTreeSet<&str>> = HashMap::new();
    let mut over_by_item: HashMap<String, BTreeSet<&str>> = HashMap::new();
    let residual_covers: HashMap<String, Vec<CauseAt>> =
        coverage(&residual_report).into_iter().collect();
    let held_covers: HashMap<String, Vec<CauseAt>> = coverage(&held).into_iter().collect();
    for list in [List::Supplies, List::Terminals, List::Transients] {
        for (idx, finding) in voltages_reading::list(&held, list).iter().enumerate() {
            let part = if finding.transient_figure.is_set() {
                "transients"
            } else if list == List::Supplies {
                "supply"
            } else {
                voltage_part(&finding.quantity)
            };
            let row_idx = at(part);
            let row = &mut rows[row_idx];
            let pushed_idx = match list {
                List::Supplies => {
                    let i = row.supplies.len();
                    row.supplies.push(finding.clone());
                    i
                }
                List::Terminals => {
                    let i = row.terminals.len();
                    row.terminals.push(finding.clone());
                    i
                }
                List::Transients => {
                    let i = row.transients.len();
                    row.transients.push(finding.clone());
                    i
                }
            };
            let is_inherited = inherited_map.get(&(list, idx));
            if let Some(inh) = is_inherited {
                row_inherited[row_idx].insert((list, pushed_idx), inh.clone());
            }
            by_item
                .entry(finding.item.clone())
                .or_default()
                .insert(part);
            // A node can cover several quantities on different rows. Keep its
            // live acceptance strictly on rows of residual findings using
            // `residual_covers` (and `finding.known_by`), without letting an
            // inherited finding's cause node pollute a residual row when both
            // share `finding.item`. Track inherited findings separately in
            // `inherited_by_entry` using `held_covers` (matching `inherit_voltages`
            // and the judge), so stale listings that covered only inherited
            // findings — including when a passing DC finding on the same item
            // supplied the covering node cause — route strictly to the row
            // holding those inherited findings.
            if finding.over {
                over_by_item
                    .entry(finding.item.clone())
                    .or_default()
                    .insert(part);
                if is_inherited.is_none() {
                    residual_over_by_item
                        .entry(finding.item.clone())
                        .or_default()
                        .insert(part);
                    if !finding.known_by.is_empty() {
                        by_entry
                            .entry(finding.known_by.clone())
                            .or_default()
                            .insert(part);
                    }
                    let mut names = Vec::new();
                    for &(l, k, c) in residual_covers
                        .get(&finding.item)
                        .map_or(&[][..], Vec::as_slice)
                    {
                        let what = cause(finding)
                            .map_err(|NoKind(kind)| ledare_literals::quoted(&kind))?;
                        let node = &voltages_reading::list(&residual_report, l)[k].causes[c].node;
                        names.push(signoff_checks::item_keys::format_voltage_node_cause(
                            node, what,
                        ));
                    }
                    if names.is_empty() {
                        names.push(finding.item.clone());
                    }
                    for name in names {
                        by_entry.entry(name).or_default().insert(part);
                    }
                } else {
                    let mut names = Vec::new();
                    for &(l, k, c) in held_covers
                        .get(&finding.item)
                        .map_or(&[][..], Vec::as_slice)
                    {
                        let what = cause(finding)
                            .map_err(|NoKind(kind)| ledare_literals::quoted(&kind))?;
                        let node = &voltages_reading::list(&held, l)[k].causes[c].node;
                        names.push(signoff_checks::item_keys::format_voltage_node_cause(
                            node, what,
                        ));
                    }
                    if names.is_empty() {
                        names.push(finding.item.clone());
                    }
                    for name in names {
                        inherited_by_entry.entry(name).or_default().insert(part);
                    }
                }
            }
        }
    }
    let junctions = &mut rows[at("junctions")];
    junctions.forward_biased = held.forward_biased.clone();
    junctions.stale_forward_bias = held.stale_forward_bias.clone();
    for statement in &held.forward_biased {
        by_item
            .entry(statement.item.clone())
            .or_default()
            .insert("junctions");
    }
    for (name, _) in &known.items {
        if by_entry.contains_key(name) {
            continue;
        }
        let parts = match residual_over_by_item.get(name) {
            Some(parts) if !parts.is_empty() => parts.clone(),
            _ => match inherited_by_entry.get(name) {
                Some(parts) if !parts.is_empty() => parts.clone(),
                _ => match by_item.get(name) {
                    Some(parts) if !parts.is_empty() => parts.clone(),
                    _ => {
                        let node = node_entry(name);
                        let part = if node.is_some_and(|(_, what)| {
                            what != signoff_checks::item_keys::VOLTAGE_CAUSE_OVERSHOOT
                        }) {
                            "junctions"
                        } else {
                            voltage_part(name.rsplit_once(": ").map_or(name.as_str(), |(_, q)| q))
                        };
                        BTreeSet::from([part])
                    }
                },
            },
        };
        by_entry.insert(name.clone(), parts);
    }
    let mut problems: Vec<Vec<String>> = PARTS.iter().map(|_| Vec::new()).collect();
    problems[at("transients")].extend(holding.figure_problems.iter().cloned());
    for issue in &holding.issues {
        let estimate = issue.estimate.as_str();
        let figure = issue.figure.as_str();
        let mut affected: BTreeSet<&str> = BTreeSet::new();
        for (part, row) in PARTS.iter().zip(&rows) {
            if row.terminals.iter().chain(&row.transients).any(|f| {
                f.estimate == estimate
                    && (figure.is_empty() || figure_of(f) == figure)
                    && (issue.quantity.is_empty() || f.quantity == issue.quantity)
            }) {
                affected.insert(part);
            }
        }
        if affected.is_empty() {
            // Unheld estimates still carry their quantity/class metadata
            // from measurement, even if the check could not run.
            affected = held
                .estimated
                .iter()
                .filter(|e| e.estimate == estimate && (figure.is_empty() || e.figure == figure))
                .map(|e| voltage_part(&e.field))
                .collect();
        }
        if affected.is_empty() {
            affected = held
                .estimated
                .iter()
                .filter(|e| e.estimate == estimate)
                .map(|e| voltage_part(&e.field))
                .collect();
        }
        if affected.is_empty() {
            return Err(format!("voltage report has no scope for {estimate}"));
        }
        for part in affected {
            problems[at(part)].push(issue.message.clone());
        }
    }
    for (item, message) in &issues {
        let parts = by_entry
            .get(item)
            .or_else(|| residual_over_by_item.get(item))
            .or_else(|| over_by_item.get(item))
            .or_else(|| by_item.get(item));
        match parts {
            Some(parts) => {
                for part in parts {
                    problems[at(part)].push(message.clone());
                }
            }
            None => problems[at("supply")].push(message.clone()),
        }
    }
    let mut applicable: BTreeSet<&str> = BTreeSet::new();
    if !held.unchecked.is_empty() || !held.error.is_empty() || !common.is_empty() {
        // Reports that stop before measurement have no quantity inventory.
        // Production callers supply the circuit; a report-only caller can
        // still show the three basic rows when its inventory is unknown.
        applicable = match circuit {
            Some(circuit) => voltage_inventory(circuit)?,
            None if held.device_count != 0 => PARTS[..3].iter().copied().collect(),
            None => BTreeSet::new(),
        };
    }
    if !common.is_empty() && applicable.is_empty() {
        applicable.insert("supply");
    }
    if !listed.transient_figures.is_empty() {
        applicable.insert("transients");
    }
    let mut found = Vec::new();
    for (((part, mut row), problems), row_inh) in
        PARTS.iter().zip(rows).zip(problems).zip(row_inherited)
    {
        let here: HashSet<(String, String)> = row
            .supplies
            .iter()
            .chain(&row.terminals)
            .chain(&row.transients)
            .map(|f| (f.estimate.clone(), figure_of(f)))
            .collect();
        row.estimated = held
            .estimated
            .iter()
            .filter(|e| here.contains(&(e.estimate.clone(), e.figure.clone())))
            .cloned()
            .collect();
        let mut entries = Dict::new();
        for (item, entry) in &known.items {
            if by_entry[item].contains(part) {
                entries.set(item, entry.clone());
            }
        }
        let empty =
            row.supplies.is_empty() && row.terminals.is_empty() && row.transients.is_empty();
        if empty
            && row.forward_biased.is_empty()
            && entries.is_empty()
            && !applicable.contains(part)
            && problems.is_empty()
        {
            found.push(Line {
                family: Family::VOLTAGES.into(),
                key: CHECK.to_string(),
                bound: Bound::RATIO.into(),
                part: part.to_string(),
                check: format!("Voltages: {part}"),
                rating: UNLISTED.into(),
                ..Line::default()
            });
            continue;
        }
        // The row describes only the evidence it retained. In particular,
        // a Transients row has no DC states, even in a spec with both hooks.
        if row.terminals.is_empty() {
            row.states.clear();
        }
        if row.transients.is_empty() {
            row.activities.clear();
        }
        let mut listed_entries = Dict::new();
        listed_entries.set(CHECK, entries);
        let row_listed = Listed {
            listed_entries,
            ..listed.clone()
        };
        let mut failing: Vec<String> = Vec::new();
        for message in common.iter().chain(&problems) {
            if !failing.contains(message) {
                failing.push(message.clone());
            }
        }
        let row_inh_children = summarize_inherited(
            row_inh
                .values()
                .map(|(instance, child)| (child.as_str(), instance.as_str())),
        );
        found.push(voltages_line_with_inherited(
            &row,
            block,
            &row_listed,
            part,
            &failing,
            &estimated,
            &row_inh,
            &row_inh_children,
        )?);
    }
    Ok(found)
}

/// Each item's worst finding, as the test holds the item by it
/// (`voltages_reading::judged`), of the row's items, which are the report's
/// findings in its order: the first of a name, or one over its figure where
/// the first isn't, or of a greater ratio, in the order of the names' first.
fn judged_items(items: &[Item]) -> Vec<&Item> {
    let mut judged: Vec<&Item> = Vec::new();
    let mut index: HashMap<&str, usize> = HashMap::new();
    for item in items {
        match index.get(item.item.as_str()) {
            None => {
                index.insert(&item.item, judged.len());
                judged.push(item);
            }
            Some(&at) => {
                let first = judged[at];
                let worse = if item.over != first.over {
                    item.over && !first.over
                } else {
                    item.ratio != first.ratio && item.ratio > first.ratio
                };
                if worse {
                    judged[at] = item;
                }
            }
        }
    }
    judged
}

/// The worst of a row's items, as its line names it, and the figure that
/// it is of (`_voltages_line`'s `held` and `_worst`): of each item its
/// worst finding, the first, or one over its figure where the first isn't,
/// or of a greater ratio (`voltages_reading::judged`, in the items' order,
/// which is the report's); of those that a figure holds, that neither the
/// block's statement nor its own figure for the class's transients
/// accepts, the worst ratio and the items at it (`worst`); and of them, one
/// figure in volts, or "their figures". The row's composer writes its worst
/// of it, and `inconsistent` derives it again of the items alone. Refused
/// where `worst` is.
pub fn worst_of_items(items: &[Item]) -> Result<Option<(Worst, Of)>, String> {
    let held: Vec<&Item> = judged_items(items)
        .into_iter()
        .filter(|i| rated(i))
        .collect();
    let found = worst(
        &held
            .iter()
            .map(|i| (i.item.as_str(), i.ratio, i.over))
            .collect::<Vec<_>>(),
    )?;
    Ok(found.map(|worst| {
        let limits = distinct(
            held.iter()
                .filter(|i| worst.items.contains(&i.item))
                .map(|i| i.limit),
        );
        let of = match limits.as_slice() {
            [limit] => Of::figure(format!("{} V", format_g(*limit)), *limit, VOLTS),
            _ => Of::words("their figures"),
        };
        (worst, of)
    }))
}

/// What checked a row, in words, of its structure, as `voltages_line`
/// begins its "What checked it": the figures' sources and their kind, what
/// it measured, and the hooks and the conditions that it read.
fn evidence_of(by: &CheckedBy) -> String {
    let sources: Vec<&str> = by.sources.iter().map(|s| s.words.as_str()).collect();
    let mut words = if sources.is_empty() {
        String::new()
    } else {
        format!("{} ({})", sources.join("; "), by.kind)
    };
    let mut evidence = by.measured.clone();
    let hooks = hooks(&by.states, &by.activities, &mut CheckedBy::default());
    if !hooks.is_empty() {
        evidence = format!("{evidence} at {hooks}, at {}", by.conditions);
    }
    if !evidence.is_empty() {
        words = if words.is_empty() {
            evidence
        } else {
            format!("{words}: {evidence}")
        };
    }
    words
}

/// What is inconsistent in a voltage row's structure, beside what
/// `gate::consistent` holds of every line: its check its part's; what
/// checked it beginning with its sources, their kind, what it measured, and
/// the hooks and the conditions that it read, as its structure says them
/// (`evidence_of`); the junctions that the block states forward-biased, as
/// their acceptance names them; each estimate that what follows its rating
/// rests on among those that checked it; its items' figures, its worst,
/// what accepts each item, with its reason and bound (`items_problems`);
/// each clause of what follows its rating its kind's (`resting_problems`);
/// and what it leaves unchecked, and whose reason that is
/// (`left_out_problems`).
pub fn inconsistent(line: &Line) -> Vec<String> {
    let mut found = Vec::new();
    if line
        .check
        .strip_suffix(&format!(": {}", line.part))
        .is_none_or(|prefix| prefix.is_empty())
    {
        found.push("its check isn't its part's".to_string());
    }
    if !line.by.starts_with(&evidence_of(&line.checked_by)) {
        found.push("what checked it isn't its structure's".to_string());
    }
    let stated = line.sentences.iter().any(|s| match &s.of {
        Some(Says::Acceptance(acceptance)) if acceptance.statement == FORWARD_BIAS => {
            let items: Vec<&str> = acceptance.items.iter().map(|i| i.item.as_str()).collect();
            s.words
                != format!(
                    "{} stated forward-biased, marked and ringed",
                    named(&items, 3)
                )
        }
        _ => false,
    });
    if stated {
        found.push("its stated junctions' words aren't their acceptance's".to_string());
    }
    let checked: HashSet<&str> = line
        .checked_by
        .estimates
        .iter()
        .map(|e| e.estimate.as_str())
        .collect();
    if line
        .rests_on
        .iter()
        .any(|r| !r.estimate.is_empty() && !checked.contains(r.estimate.as_str()))
    {
        found.push("what follows its rating names an estimate that didn't check it".to_string());
    }
    found.extend(items_problems(line));
    found.extend(resting_problems(line));
    found.extend(left_out_problems(line));
    found
}

/// Whether a line is composed of its findings, a row's that neither fails,
/// nor opts out, nor has nothing at risk.
fn composed(line: &Line) -> bool {
    line.checked_by.inventory.is_empty()
        && !line.sentences.iter().any(|s| match &s.of {
            Some(Says::Failure(_)) => true,
            Some(Says::LeftOut(left_out)) => left_out.what == [CHECK],
            _ => false,
        })
}

/// What is inconsistent in a row's items, which it builds of its report's
/// findings: each figure a most, in volts, held where it has one and no
/// reason it hasn't (`held`, the composer's), over as its report says; its worst,
/// where the row is composed of its items, theirs as `worst_of_items`
/// derives it, every field; each item that an entry of the block's accepts,
/// its own name's or another's (`accepted_as`), its bound the entry's, to
/// the bit, as the row lists it, and its reason the acceptance's; and each
/// that a statement or the block's own figure accepts, with a reason and no
/// bound.
fn items_problems(line: &Line) -> Vec<String> {
    let mut found = Vec::new();
    if line.items.iter().any(|i| i.least || i.unit != VOLTS) {
        found.push("an item's figure isn't a most in volts".to_string());
    }
    if line
        .items
        .iter()
        .any(|i| i.held != figure_holds(&i.unchecked, i.limit))
    {
        found.push("an item is held where no figure holds it, or not where one does".to_string());
    }
    // Whether it is over is its report's (`Finding.over`), as the composer
    // and the voltage check's test take it, not its ratio's, which a NaN, an
    // infinity or a figure of the block's own makes other. What the row's
    // words decide of it, of a row that its test doesn't fail: no judged
    // item over and accepted by nothing, which the test would fail; and its
    // rating Not OK (or Not followed for a guideline) exactly where a judged
    // item that its figures hold is over (`row_over`) or a statement of
    // forward bias is stale.
    if composed(line) {
        if judged_items(&line.items)
            .iter()
            .any(|i| i.over && i.accepted_by.is_empty())
        {
            found.push(
                "an item is over its figure and accepted by nothing, on a row that doesn't fail"
                    .to_string(),
            );
        }
        let stale = line.sentences.iter().any(|s| {
            matches!(&s.of, Some(Says::Note(note)) if note.kind.as_known() == Some(NoteKind::STALE_FORWARD_BIAS))
        });
        if row_over(&line.items) || stale {
            let expected = crate::pool_shared::rated(line, Rating::NOT_OK);
            if !crate::pool_shared::rating_matches(line, expected) {
                found.push(
                    "its rating isn't what its items over their figures and its stale statements say"
                        .to_string(),
                );
            }
        } else if matches!(
            line.rating.as_known(),
            Some(Rating::NOT_OK | Rating::NOT_FOLLOWED)
        ) {
            found.push(
                "its rating isn't what its items over their figures and its stale statements say"
                    .to_string(),
            );
        }
    } else if line
        .sentences
        .iter()
        .any(|s| matches!(s.of, Some(Says::Failure(_))))
    {
        let expected = crate::pool_shared::rated(line, Rating::NOT_OK);
        if !crate::pool_shared::rating_matches(line, expected) {
            found.push(
                "its rating isn't what its items over their figures and its stale statements say"
                    .to_string(),
            );
        }
    }
    for s in &line.sentences {
        if let Some(Says::Note(note)) = &s.of
            && note.kind.as_known() == Some(NoteKind::STALE_FORWARD_BIAS)
            && (note.items.len() != 1
                || !note.of.is_empty()
                || !note.stages.is_empty()
                || !note.how.is_empty()
                || stale_words(note) != s.words)
        {
            found.push(format!("{:?} isn't its stale statement's words", s.words));
        }
    }
    let worsts: Vec<&WorstData> = line
        .sentences
        .iter()
        .filter_map(|s| match &s.of {
            Some(Says::Worst(worst)) => Some(worst.as_ref()),
            _ => None,
        })
        .collect();
    if composed(line) {
        let said = match worst_of_items(&line.items) {
            Ok(Some((worst, of))) => {
                worsts.len() == 1 && {
                    let w = worsts[0];
                    w.items == worst.items
                        && w.within == worst.within
                        && w.ratio.to_bits() == worst.value.to_bits()
                        && w.ratio_words == worst.top
                        && w.figure_words == of.words
                        && w.figure.to_bits() == of.figure.to_bits()
                        && w.unit == of.unit
                        && w.least == of.least
                }
            }
            Ok(None) => worsts.is_empty(),
            Err(_) => false,
        };
        if !said {
            found.push("its worst isn't its items'".to_string());
        }
    }
    let mut stated: BTreeSet<&str> = BTreeSet::new();
    for sentence in &line.sentences {
        let Some(Says::Acceptance(acceptance)) = &sentence.of else {
            continue;
        };
        let statement = acceptance.statement.as_str();
        for entry in &acceptance.items {
            // The items that it accepts: of a statement, its junction's; of
            // an entry, its own name's and those of another name that name
            // it (`accepted_as`).
            let (why, bound) = if statement == FORWARD_BIAS {
                stated.insert(&entry.item);
                (entry.why.as_str(), None)
            } else if statement == KNOWN_VIOLATION {
                (acceptance.why.as_str(), entry.at_most.map(f64::to_bits))
            } else {
                continue;
            };
            let marked = line.items.iter().filter(|i| {
                if statement == FORWARD_BIAS {
                    i.accepted_by == FORWARD_BIAS && i.item == entry.item
                } else {
                    i.accepted_by == KNOWN_VIOLATION
                        && (i.accepted_as == entry.item
                            || i.accepted_as.is_empty() && i.item == entry.item)
                }
            });
            if marked
                .clone()
                .any(|i| i.accepted != why || i.at_most.map(f64::to_bits) != bound)
            {
                found.push(format!(
                    "an item that `{}` accepts isn't of its reason and bound",
                    entry.item
                ));
            }
            if statement == FORWARD_BIAS && marked.count() == 0 {
                found.push(format!(
                    "its stated junction `{}` isn't an item's of its reason",
                    entry.item
                ));
            }
        }
    }
    // Each item that a bound or another name's entry accepts is accepted by
    // an entry of the row's listing, of a row composed of its findings,
    // which says what it accepts: its own name's, or the one that
    // `accepted_by` names, whose bound the cross-check above holds.
    if composed(line) {
        let entries: BTreeSet<&str> = line
            .sentences
            .iter()
            .filter_map(|s| match &s.of {
                Some(Says::Acceptance(a)) if a.statement == KNOWN_VIOLATION => Some(a),
                _ => None,
            })
            .flat_map(|a| a.items.iter().map(|i| i.item.as_str()))
            .collect();
        for i in &line.items {
            if i.accepted_by != KNOWN_VIOLATION {
                continue;
            }
            let name = if i.accepted_as.is_empty() {
                i.item.as_str()
            } else {
                i.accepted_as.as_str()
            };
            if !entries.contains(name) {
                found.push(format!(
                    "an item's bound is no entry's of the row, `{}`'s",
                    i.item
                ));
            }
        }
    }
    // Of each item its judged finding's, as the row names them.
    let accepted: BTreeSet<&str> = judged_items(&line.items)
        .into_iter()
        .filter(|i| i.accepted_by == FORWARD_BIAS)
        .map(|i| i.item.as_str())
        .collect();
    if composed(line) && accepted != stated {
        found.push("its stated junctions' items aren't their acceptance's".to_string());
    }
    if line
        .items
        .iter()
        .any(|i| i.accepted_by == INHERITED && crate::accepts::accepting(line, i).is_none())
    {
        found.push("an inherited item is named by no inheritance sentence".to_string());
    }
    // Each kind's shape: accepted by an entry, a statement, the block's
    // own figure, or inheritance from a verified child alone; a reason only
    // where a non-inherited acceptance applies, the source's, which may be
    // empty, as a report may carry one though the listings and the circuit's
    // validation refuse it; a bound and another name of an entry's alone, that
    // name another item's; and an item that meets the block's own figure no
    // longer over it.
    if line.items.iter().any(|i| {
        let by = i.accepted_by.as_str();
        let entry = by == KNOWN_VIOLATION;
        !["", KNOWN_VIOLATION, FORWARD_BIAS, OWN_FIGURE, INHERITED].contains(&by)
            || ((by.is_empty() || by == INHERITED) && !i.accepted.is_empty())
            || (!entry && (i.at_most.is_some() || !i.accepted_as.is_empty()))
            || (!i.accepted_as.is_empty() && i.accepted_as == i.item)
            || (by == OWN_FIGURE && i.over)
    }) {
        found.push("an item's acceptance isn't of its kind".to_string());
    }
    found
}

/// What is inconsistent in what follows a row's rating: each clause's words
/// its kind's, of its estimate as that checked the row, "<holds> against
/// <its firmness>" of Ledare's figures (`AS_LEDARES`), "<holds> against the
/// block's own figure, in place of Ledare's estimate" of the block's
/// (`OVERRIDDEN`), and the block's own figures for its classes' transients.
fn resting_problems(line: &Line) -> Vec<String> {
    let mut found = Vec::new();
    for clause in &line.rests_on {
        let taken = |kind: held_estimate::Taken| {
            line.checked_by.estimates.iter().find(|e| {
                e.estimate == clause.estimate && e.holds == clause.holds && e.taken == kind
            })
        };
        let said = match clause.kind.as_known() {
            Some(resting::Kind::OWN_TRANSIENTS) => clause
                .estimate
                .is_empty()
                .then(|| OWN_TRANSIENTS.to_string()),
            Some(resting::Kind::AGAINST_ESTIMATE) => taken(held_estimate::Taken::AS_LEDARES)
                .map(|e| strip(&format!("{} against {}", clause.holds, e.firmness)).to_string()),
            Some(resting::Kind::AGAINST_OWN_FIGURE) => {
                taken(held_estimate::Taken::OVERRIDDEN).map(|_| {
                    strip(&format!(
                        "{} against the block's own figure, in place of the PDK package's estimate",
                        clause.holds
                    ))
                    .to_string()
                })
            }
            _ => None,
        };
        if said.as_deref() != Some(clause.words.as_str()) {
            found.push(format!(
                "what follows its rating, `{}`, isn't its kind's",
                clause.words
            ));
        }
    }
    found
}

/// What is inconsistent in what a row leaves unchecked: each quantity that
/// no figure holds "<quantities> unchecked: <why>", the report's reason, or
/// the block's where an item of the reason carries an estimate that the
/// block declines, as what checked the row says it (`HeldEstimate`'s
/// `DECLINED`).
fn left_out_problems(line: &Line) -> Vec<String> {
    let mut found = Vec::new();
    for sentence in &line.sentences {
        let Some(Says::LeftOut(left_out)) = &sentence.of else {
            continue;
        };
        let whose = left_out.whose.as_known();
        // The spec's refusals are `gate::consistent`'s, and the check's
        // opt-out, of the check, `accepts::opted_out`'s.
        if whose == Some(Whose::SPEC) || left_out.what == [CHECK] {
            continue;
        }
        let coded: Vec<String> = left_out.what.iter().map(|q| code(q)).collect();
        if sentence.words != format!("{} unchecked: {}", and(&coded), left_out.why) {
            found.push("what it leaves unchecked isn't its structure's".to_string());
        }
        let declined: BTreeSet<&str> = line
            .checked_by
            .estimates
            .iter()
            .filter(|e| e.taken.as_known() == Some(held_estimate::Taken::DECLINED))
            .map(|e| e.estimate.as_str())
            .collect();
        let declined = line.items.iter().any(|i| {
            i.unchecked == left_out.why
                && !i.estimate.is_empty()
                && declined.contains(i.estimate.as_str())
        });
        let expected = if declined {
            Whose::BLOCK
        } else {
            Whose::REPORT
        };
        if whose != Some(expected) {
            found.push(format!("`{}` unchecked isn't {expected:?}'s", and(&coded)));
        }
    }
    found
}

/// Figures by name, as the proto keeps them.
fn figures(found: &[(String, f64)]) -> Vec<Figure> {
    found
        .iter()
        .map(|(name, value)| Figure {
            name: name.clone(),
            value: *value,
            ..Figure::default()
        })
        .collect()
}
