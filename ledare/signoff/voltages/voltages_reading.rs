// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The voltage test's verdict on its check's report, from the report alone
//! (voltages_reading.py; proposals/done/layout_in_rust.md, step 16i):
//! the report as its target holds it before the test judges it (`hold`),
//! by what it takes of Ledare's estimates (`as_taken`), by its own figures
//! for its devices' transients (`own_figures`), and by its statements of
//! its forward-biased junctions (`held_statements`); and the verdict's words
//! (voltages_words.rs), with Python's sort of keys that may hold a NaN
//! (signoff/python_sort.rs, a crate of its own). A judge's crate (decisions/signoff.md, "No
//! action's program contains a test's judging code"), which the tests'
//! program and the sign-off table link; its binding went with
//! voltages_reading.py, which gave it (16i-15j).
//!
//! `hold` holds a copy of the report, as the Python held one: here, and
//! each mark of the copy, in the Python's order (`Event`), which
//! `apply_held` makes on a Rust caller's copy alike. Every str that a
//! caller gives is UTF-8, as pool_reading.rs takes it.

use std::collections::HashSet;

use listing::{Dict, Taken};
use pool_reading::first_upper;
use python_format::format_general;
use voltages_report_rust_proto::ledare::{
    ForwardBiasStatement, OwnTransientFigure, VoltageFinding as Finding, VoltagesReport as Report,
};

/// The key that names the check in `known_violations` and `unchecked`.
pub const CHECK: &str = "voltages";

/// A list of a report's findings, by its field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum List {
    Supplies,
    Terminals,
    Transients,
}

impl List {
    /// The list's field of `VoltagesReport`.
    pub fn field(self) -> &'static str {
        match self {
            List::Supplies => "supplies",
            List::Terminals => "terminals",
            List::Transients => "transients",
        }
    }
}

pub use python_sort;

#[path = "voltages_words.rs"]
mod words;
pub use words::*;

/// A mark of `hold`'s on the copy of the report, in the order that the
/// Python made it.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A finding whose estimate the target declines: unchecked for `why`,
    /// its figure and ratio nought, and not over.
    Declined { list: List, at: usize, why: String },
    /// A finding held again to the target's own figure: its limit, ratio and
    /// verdict, marked as held to the block's own figure (`own_figure`).
    Held {
        list: List,
        at: usize,
        limit: f64,
        ratio: f64,
        over: bool,
    },
    /// A transient marked with its class's own figure, and no longer over
    /// where it meets it.
    Transient {
        at: usize,
        peak: f64,
        duty: f64,
        why: String,
        met: bool,
    },
    /// The stale statements cleared.
    StaleCleared,
    /// A finding of a stated junction no longer over, the statement's.
    Stated { list: List, at: usize, why: String },
    /// A stated junction that nothing puts over its figure.
    Stale { item: String, why: String },
}

/// An invalid decline or override (`EstimateIssue`): its estimate, its
/// words, and, where known, its figure and quantity.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Issue {
    pub estimate: String,
    pub message: String,
    pub figure: String,
    pub quantity: String,
}

/// A target's own figure for its devices' transients of a class
/// (`listing.TransientFigure`).
#[derive(Clone, Debug, PartialEq)]
pub struct TransientFigure {
    pub peak: f64,
    pub duty: f64,
    pub why: String,
}

/// What `hold` gives: what is wrong with what the target takes of the
/// estimates, and with its own figures, and how it marked the copy; and the
/// KeyError's key, a device's kind, where `cause` raised it, after the
/// marks before it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Held {
    pub issues: Vec<Issue>,
    pub figure_problems: Vec<String>,
    pub events: Vec<Event>,
    pub refused: Option<String>,
}

/// A kind of device that `FORWARD_BIAS` has no cause of, whose KeyError
/// `cause` raises.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoKind(pub String);

fn volts(value: f64) -> String {
    format!("{} V", format_general(value, 4))
}

fn plural(count: usize, noun: &str) -> String {
    format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
}

/// The key of the figure that holds `finding` within its estimate, as an
/// override names it (`figure_of`): "core: pmos", or a passive's class.
pub fn figure_of(finding: &Finding) -> String {
    if finding.kind == "nmos" || finding.kind == "pmos" {
        format!("{}: {}", finding.device_class, finding.kind)
    } else {
        finding.device_class.clone()
    }
}

/// What a finding whose estimate the target declines says of it
/// (`declined`).
pub fn declined(firmness: &str, why: &str) -> String {
    format!(
        "{} declined, as its exceptions file lists: {why}",
        first_upper(pool_reading::estimate_firmness(firmness)),
    )
}

/// The block's own figure that `taken` gives in place of the estimate that
/// holds `finding` (`given_figure`).
pub fn given_figure(finding: &Finding, taken: &Taken) -> Option<f64> {
    if finding.estimate.is_empty() {
        return None;
    }
    taken
        .figures
        .get(&finding.estimate)?
        .get(&figure_of(finding))
        .copied()
}

/// The block's own figure that holds `finding` in place of its estimate's,
/// as `as_taken` applied it to a held report (`applied_figure`): none of a
/// figure that `taken` gives and `as_taken` refused, the estimate's own,
/// which holds nothing, so that the finding stays the estimate's for every
/// reader, the transients' figures and the sign-off table among them.
pub fn applied_figure(finding: &Finding, taken: &Taken) -> Option<f64> {
    given_figure(finding, taken).filter(|_| finding.own_figure)
}

/// What puts `finding` over its figure (`cause`): a junction's forward
/// bias, by its device's polarity, or "overshoot"; `NoKind` of a forward
/// bias of another kind, whose KeyError the Python raised.
pub fn cause(finding: &Finding) -> Result<&'static str, NoKind> {
    if finding.quantity.starts_with("forward") {
        return match finding.kind.as_str() {
            "nmos" => Ok(signoff_checks::item_keys::VOLTAGE_CAUSE_NMOS_FORWARD_BIAS),
            "pmos" => Ok(signoff_checks::item_keys::VOLTAGE_CAUSE_PMOS_FORWARD_BIAS),
            other => Err(NoKind(other.to_string())),
        };
    }
    Ok(signoff_checks::item_keys::VOLTAGE_CAUSE_OVERSHOOT)
}

/// Whether a target's own figure for its class's transients may hold
/// `finding` (`holds_transients`): one with a time past its figure, of an
/// overshoot.
pub fn holds_transients(finding: &Finding) -> Result<bool, NoKind> {
    Ok(finding.past.is_set()
        && cause(finding)? == signoff_checks::item_keys::VOLTAGE_CAUSE_OVERSHOOT)
}

/// `math.isclose(a, b, rel_tol)`, of no absolute tolerance.
fn is_close(a: f64, b: f64, rel_tol: f64) -> bool {
    if a == b {
        return true;
    }
    if a.is_infinite() || b.is_infinite() {
        return false;
    }
    let diff = (b - a).abs();
    diff <= (rel_tol * b).abs() || diff <= (rel_tol * a).abs()
}

fn held_by(value: f64, limit: f64, beyond: f64) -> signoff_holding::Held<f64> {
    match signoff_holding::held(&value, limit, &beyond) {
        Ok(holds) => holds,
        Err(never) => match never {},
    }
}

fn list_mut(report: &mut Report, list: List) -> &mut Vec<Finding> {
    match list {
        List::Supplies => &mut report.supplies,
        List::Terminals => &mut report.terminals,
        List::Transients => &mut report.transients,
    }
}

/// `report` as the target takes Ledare's estimates that held its devices,
/// `taken`, and what is wrong with what it takes, each issue once
/// (`_as_taken`), each mark an event.
pub fn as_taken(report: &mut Report, taken: &Taken, events: &mut Vec<Event>) -> Vec<Issue> {
    let mut held: Dict<i64> = Dict::new();
    let mut firmness: Dict<String> = Dict::new();
    for found in &report.estimated {
        *held.entry(&found.estimate, || 0) += i64::from(found.held);
        firmness.set(&found.estimate, found.firmness.clone());
    }
    for diodes in &report.junction_diodes {
        *held.entry(&diodes.estimate, || 0) += i64::from(diodes.diodes);
    }
    let mut counted: Dict<bool> = Dict::new();
    for (name, count) in &held.items {
        counted.set(name, *count != 0);
    }
    let mut names: Vec<&String> = taken
        .declined
        .items
        .iter()
        .chain(&taken.overridden.items)
        .map(|(name, _)| name)
        .collect();
    names.sort_unstable();
    names.dedup();
    let mut problems: Vec<Issue> = Vec::new();
    for name in names {
        let only: HashSet<String> = HashSet::from([name.clone()]);
        for message in listing::stale(&taken.of(&only), &counted, CHECK, &report.pdk) {
            problems.push(Issue {
                estimate: name.clone(),
                message,
                figure: String::new(),
                quantity: String::new(),
            });
        }
    }
    let mut figures: HashSet<(&str, &str)> = HashSet::new();
    for e in &report.estimated {
        if e.held != 0 {
            figures.insert((e.estimate.as_str(), e.figure.as_str()));
        }
    }
    for d in &report.junction_diodes {
        if d.diodes != 0 {
            figures.insert((d.estimate.as_str(), d.figure.as_str()));
        }
    }
    let mut given: Vec<&(String, Dict<f64>)> = taken.figures.items.iter().collect();
    given.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, own) in given {
        let mut keys: Vec<&String> = own.items.iter().map(|(figure, _)| figure).collect();
        keys.sort_unstable();
        for figure in keys {
            if held.contains(name) && !figures.contains(&(name.as_str(), figure.as_str())) {
                problems.push(Issue {
                    estimate: name.clone(),
                    message: format!(
                        "the target gives its own figure of {name}'s {} on {}, which held no item: \
                         remove it",
                        ledare_literals::quoted(figure),
                        report.pdk
                    ),
                    figure: figure.clone(),
                    quantity: String::new(),
                });
            }
        }
    }
    let pdk = report.pdk.clone();
    let latchup_marked = report.latchup_marked;
    let latchup_source = if report.latchup_mark_source.is_empty() {
        "the PDK's latch-up rule".to_owned()
    } else {
        report.latchup_mark_source.clone()
    };
    for list in [List::Terminals, List::Transients] {
        for (at, finding) in list_mut(report, list).iter_mut().enumerate() {
            if finding.estimate.is_empty() {
                continue;
            }
            if let Some(why) = taken.declined.get(&finding.estimate) {
                if latchup_marked && finding.quantity.starts_with("forward ") {
                    problems.push(Issue {
                        estimate: finding.estimate.clone(),
                        message: format!(
                            "the target declines {} on {pdk}, whose figure tells which junctions \
                             are forward-biased, which {latchup_source} asks a block to state: \
                             give the figure of the block's own, with why, in its place",
                            finding.estimate
                        ),
                        figure: figure_of(finding),
                        quantity: finding.quantity.clone(),
                    });
                }
                let words = declined(
                    firmness
                        .get(&finding.estimate)
                        .map_or("the PDK package's estimate", String::as_str),
                    why,
                );
                finding.unchecked = words.clone();
                finding.limit_v = 0.0;
                finding.ratio = 0.0;
                finding.over = false;
                finding.own_figure = false;
                events.push(Event::Declined {
                    list,
                    at,
                    why: words,
                });
                continue;
            }
            let Some(figure) = given_figure(finding, taken) else {
                continue;
            };
            if is_close(figure, finding.limit_v, 1e-9) {
                problems.push(Issue {
                    estimate: finding.estimate.clone(),
                    message: format!(
                        "the target gives {}'s own figure of {}, {}, on {pdk}: a block overrides \
                         an estimate with a figure of its own, or takes it",
                        finding.estimate,
                        ledare_literals::quoted(&figure_of(finding)),
                        volts(figure)
                    ),
                    figure: figure_of(finding),
                    quantity: finding.quantity.clone(),
                });
                // The estimate's own figure still holds it: no figure of the
                // block's does, so it stays the estimate's.
                continue;
            }
            let holds = held_by(finding.volts, figure, finding.beyond_v);
            finding.limit_v = holds.limit;
            finding.ratio = holds.ratio;
            finding.over = holds.over;
            finding.own_figure = true;
            events.push(Event::Held {
                list,
                at,
                limit: holds.limit,
                ratio: holds.ratio,
                over: holds.over,
            });
        }
    }
    let mut seen = HashSet::new();
    problems.retain(|issue| seen.insert(issue.clone()));
    problems
}

/// Holds `report` to `figures`, the target's own figures for its devices'
/// transients by class, and says what is wrong (`_own_figures`); then holds
/// it to its statements (`held_statements`); each mark an event, and
/// `NoKind` where `cause` raised, after the marks before it.
pub fn own_figures(
    report: &mut Report,
    figures: &Dict<TransientFigure>,
    taken: &Taken,
    events: &mut Vec<Event>,
) -> Result<Vec<String>, NoKind> {
    if !report.error.is_empty() {
        return Ok(Vec::new());
    }
    let mut held: Dict<usize> = Dict::new();
    let mut met: Dict<usize> = Dict::new();
    for (class, _) in &figures.items {
        held.set(class, 0);
        met.set(class, 0);
    }
    for (at, finding) in report.transients.iter_mut().enumerate() {
        let Some(figure) = figures.get(&finding.device_class) else {
            continue;
        };
        if !finding.over || !holds_transients(finding)? || applied_figure(finding, taken).is_some()
        {
            continue;
        }
        let peak = held_by(
            finding.volts,
            figure.peak * finding.limit_v,
            finding.beyond_v,
        );
        let meets = !peak.over && finding.past.fraction <= figure.duty;
        *finding.transient_figure.get_or_insert_default() = OwnTransientFigure {
            peak: figure.peak,
            duty: figure.duty,
            why: figure.why.clone(),
            met: meets,
            ..Default::default()
        };
        events.push(Event::Transient {
            at,
            peak: figure.peak,
            duty: figure.duty,
            why: figure.why.clone(),
            met: meets,
        });
        let class = finding.device_class.as_str();
        *held.get_mut(class).expect("a class of the figures") += 1;
        if meets {
            finding.over = false;
            *met.get_mut(class).expect("a class of the figures") += 1;
        }
    }
    let mut classes: Vec<&String> = figures.items.iter().map(|(class, _)| class).collect();
    classes.sort_unstable();
    let mut problems = Vec::new();
    for class in classes {
        let holds = held.get(class).copied().unwrap_or(0);
        if holds == 0 {
            problems.push(format!(
                "the target gives its own figure for {class}'s transients on {}, but no item of \
                 the class is over its DC figure over the activities' periods: remove it",
                report.pdk
            ));
        } else if met.get(class).copied().unwrap_or(0) == 0 {
            problems.push(format!(
                "the target gives its own figure for {class}'s transients on {}, which none of \
                 the {} that it holds meets: raise it, with why, or remove it and list them",
                report.pdk,
                plural(holds, "item")
            ));
        }
    }
    held_statements(report, events);
    Ok(problems)
}

/// Holds `report`'s findings to the block's statements of its
/// forward-biased junctions (`held_statements`): each finding of a stated
/// junction over its figure is the block's, and each stated junction that no
/// finding puts over its figure is stale; each mark an event.
pub fn held_statements(report: &mut Report, events: &mut Vec<Event>) {
    report.stale_forward_bias.clear();
    events.push(Event::StaleCleared);
    let statements = report.forward_biased.clone();
    for statement in statements {
        let hits: Vec<(List, usize)> = [List::Terminals, List::Transients]
            .into_iter()
            .flat_map(|list| {
                let found = match list {
                    List::Supplies => &report.supplies,
                    List::Terminals => &report.terminals,
                    List::Transients => &report.transients,
                };
                found
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.item == statement.item)
                    .map(move |(at, _)| (list, at))
                    .collect::<Vec<_>>()
            })
            .collect();
        let any = hits.iter().any(|&(list, at)| {
            let f = &list_mut(report, list)[at];
            f.over || !f.stated.is_empty()
        });
        if any {
            for (list, at) in hits {
                let finding = &mut list_mut(report, list)[at];
                if finding.over {
                    finding.over = false;
                    finding.stated = statement.why.clone();
                    events.push(Event::Stated {
                        list,
                        at,
                        why: statement.why.clone(),
                    });
                }
            }
        } else {
            report.stale_forward_bias.push(ForwardBiasStatement {
                item: statement.item.clone(),
                why: statement.why.clone(),
                ..Default::default()
            });
            events.push(Event::Stale {
                item: statement.item,
                why: statement.why,
            });
        }
    }
}

/// `report` as its target holds it before the test judges it, in a copy
/// (`hold`): by what it takes of Ledare's estimates, `taken`, then by its
/// own figures for its devices' transients, `figures`, then by its
/// statements; the copy's marks, which the Python makes on its own copy.
pub fn hold(report: &Report, taken: &Taken, figures: &Dict<TransientFigure>) -> Held {
    let mut copy = report.clone();
    let mut found = Held::default();
    found.issues = as_taken(&mut copy, taken, &mut found.events);
    match own_figures(&mut copy, figures, taken, &mut found.events) {
        Ok(problems) => found.figure_problems = problems,
        Err(NoKind(kind)) => found.refused = Some(kind),
    }
    found
}

/// Makes `hold`'s marks of its copy, `events`, on `report`, one at a time,
/// in their order, as voltages_reading.py's `_held` makes them on the
/// Python's copy: so that a Rust caller of `hold`, as the sign-off table
/// (proposals/done/signoff_table_in_rust.md, MRs 10 and 11), holds the report
/// that the Python's `Held.report` is, made of a copy of the report that
/// `hold` held. A mark of a finding that `report` doesn't have panics, as
/// none of `hold`'s of that report is.
pub fn apply_held(report: &mut Report, events: &[Event]) {
    for event in events {
        match event {
            Event::Declined { list, at, why } => {
                let finding = &mut list_mut(report, *list)[*at];
                finding.unchecked = why.clone();
                finding.limit_v = 0.0;
                finding.ratio = 0.0;
                finding.over = false;
                finding.own_figure = false;
            }
            Event::Held {
                list,
                at,
                limit,
                ratio,
                over,
            } => {
                let finding = &mut list_mut(report, *list)[*at];
                finding.limit_v = *limit;
                finding.ratio = *ratio;
                finding.over = *over;
                finding.own_figure = true;
            }
            Event::Transient {
                at,
                peak,
                duty,
                why,
                met,
            } => {
                let finding = &mut report.transients[*at];
                *finding.transient_figure.get_or_insert_default() = OwnTransientFigure {
                    peak: *peak,
                    duty: *duty,
                    why: why.clone(),
                    met: *met,
                    ..Default::default()
                };
                if *met {
                    finding.over = false;
                }
            }
            Event::StaleCleared => report.stale_forward_bias.clear(),
            Event::Stated { list, at, why } => {
                let finding = &mut list_mut(report, *list)[*at];
                finding.over = false;
                finding.stated = why.clone();
            }
            Event::Stale { item, why } => report.stale_forward_bias.push(ForwardBiasStatement {
                item: item.clone(),
                why: why.clone(),
                ..Default::default()
            }),
        }
    }
}

#[cfg(test)]
#[path = "voltages_reading_tests.rs"]
mod tests;
