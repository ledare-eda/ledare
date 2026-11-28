//! The voltage test's verdict on its check's report, from the report alone
//! (voltages_reading.py; proposals/layout_in_rust.md, step 16i):
//! the report as its target holds it before the test judges it (`hold`),
//! by what it takes of Ledare's estimates (`as_taken`), by its own figures
//! for its devices' transients (`own_figures`), and by its statements of
//! its forward-biased junctions (`held_statements`); and the verdict's words
//! (voltages_words.rs), with Python's sort of keys that may hold a NaN
//! (signoff/python_sort.rs, a crate of its own). A judge's crate (decisions/verification.md, "No
//! action's program contains a test's judging code"), which the tests'
//! program and the sign-off table link; its binding went with
//! voltages_reading.py, which gave it (16i-15j).
//!
//! `hold` holds a copy of the report, as the Python held one: here, and
//! each mark of the copy, in the Python's order (`Event`), which the binding
//! gave back for the Python to make on its own copy, so that a str that
//! the message refused, a lone surrogate, raised as the Python's did, and
//! which `apply_held` makes on a Rust caller's copy alike. Every str that
//! a caller gives is its code points, as pool_reading.rs takes it; the
//! copy here holds such a str's text where it is valid, and the Python's
//! message refused it where it wasn't.

use std::collections::HashSet;

use listing::{Bytes, Dict, Taken};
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
    Declined { list: List, at: usize, why: Bytes },
    /// A finding held again to the target's own figure: its limit, ratio and
    /// verdict.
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
        why: Bytes,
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
    pub estimate: Bytes,
    pub message: Bytes,
    pub figure: Bytes,
    pub quantity: String,
}

/// A target's own figure for its devices' transients of a class
/// (`listing.TransientFigure`).
#[derive(Clone, Debug, PartialEq)]
pub struct TransientFigure {
    pub peak: f64,
    pub duty: f64,
    pub why: Bytes,
}

/// What `hold` gives: what is wrong with what the target takes of the
/// estimates, and with its own figures, and how it marked the copy; and the
/// KeyError's key, the code points of a device's kind, where `cause` raised
/// it, after the marks before it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Held {
    pub issues: Vec<Issue>,
    pub figure_problems: Vec<Bytes>,
    pub events: Vec<Event>,
    pub refused: Option<String>,
}

/// A kind of device that `FORWARD_BIAS` has no cause of, whose KeyError
/// `cause` raises.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoKind(pub String);

/// The text of a str's code points, for the copy here: where it holds a
/// lone surrogate, the message refuses the mark first.
fn lossy(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn cat(parts: &[&[u8]]) -> Bytes {
    parts.concat()
}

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
pub fn declined(firmness: &str, why: &[u8]) -> Bytes {
    cat(&[
        first_upper(firmness).as_bytes(),
        b" declined, as its BUILD.bazel lists: ",
        why,
    ])
}

/// `declined` of a firmness's code points, which may hold a lone
/// surrogate: `firmness[:1].upper() + firmness[1:]`, a surrogate first left
/// as it is, as Python's `str.upper` leaves it.
pub fn declined_points(firmness: &[u8], why: &[u8]) -> Bytes {
    if let Ok(text) = std::str::from_utf8(firmness) {
        return declined(text, why);
    }
    let first = listing::code_points(firmness)
        .first()
        .copied()
        .and_then(char::from_u32);
    let upper = match first {
        Some(c) => {
            let rest = &firmness[c.len_utf8()..];
            cat(&[first_upper(&c.to_string()).as_bytes(), rest])
        }
        None => firmness.to_vec(),
    };
    cat(&[&upper, b" declined, as its BUILD.bazel lists: ", why])
}

/// The block's own figure that `taken` gives in place of the estimate that
/// holds `finding` (`given_figure`).
pub fn given_figure(finding: &Finding, taken: &Taken) -> Option<f64> {
    if finding.estimate.is_empty() {
        return None;
    }
    taken
        .figures
        .get(finding.estimate.as_bytes())?
        .get(figure_of(finding).as_bytes())
        .copied()
}

/// What puts `finding` over its figure (`cause`): a junction's forward
/// bias, by its device's polarity, or "overshoot"; `NoKind` of a forward
/// bias of another kind, whose KeyError the Python raised.
pub fn cause(finding: &Finding) -> Result<&'static str, NoKind> {
    if finding.quantity.starts_with("forward") {
        return match finding.kind.as_str() {
            "nmos" => Ok("NMOS forward bias"),
            "pmos" => Ok("PMOS forward bias"),
            other => Err(NoKind(other.to_string())),
        };
    }
    Ok("overshoot")
}

/// Whether a target's own figure for its class's transients may hold
/// `finding` (`holds_transients`): one with a time past its figure, of an
/// overshoot.
pub fn holds_transients(finding: &Finding) -> Result<bool, NoKind> {
    Ok(finding.past.is_set() && cause(finding)? == "overshoot")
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
        *held.entry(found.estimate.as_bytes(), || 0) += i64::from(found.held);
        firmness.set(found.estimate.as_bytes(), found.firmness.clone());
    }
    for diodes in &report.junction_diodes {
        *held.entry(diodes.estimate.as_bytes(), || 0) += i64::from(diodes.diodes);
    }
    let mut counted: Dict<bool> = Dict::new();
    for (name, count) in &held.items {
        counted.set(name, *count != 0);
    }
    let mut names: Vec<&Bytes> = taken
        .declined
        .items
        .iter()
        .chain(&taken.overridden.items)
        .map(|(name, _)| name)
        .collect();
    names.sort_by_cached_key(|name| listing::code_points(name));
    names.dedup();
    let mut problems: Vec<Issue> = Vec::new();
    for name in names {
        let only: HashSet<Bytes> = HashSet::from([name.clone()]);
        for message in listing::stale(
            &taken.of(&only),
            &counted,
            CHECK.as_bytes(),
            report.pdk.as_bytes(),
        ) {
            problems.push(Issue {
                estimate: name.clone(),
                message,
                figure: Vec::new(),
                quantity: String::new(),
            });
        }
    }
    let mut figures: HashSet<(&[u8], &[u8])> = HashSet::new();
    for e in &report.estimated {
        if e.held != 0 {
            figures.insert((e.estimate.as_bytes(), e.figure.as_bytes()));
        }
    }
    for d in &report.junction_diodes {
        if d.diodes != 0 {
            figures.insert((d.estimate.as_bytes(), d.figure.as_bytes()));
        }
    }
    let mut given: Vec<&(Bytes, Dict<f64>)> = taken.figures.items.iter().collect();
    given.sort_by_cached_key(|(name, _)| listing::code_points(name));
    for (name, own) in given {
        let mut keys: Vec<&Bytes> = own.items.iter().map(|(figure, _)| figure).collect();
        keys.sort_by_cached_key(|figure| listing::code_points(figure));
        for figure in keys {
            if held.contains(name) && !figures.contains(&(name.as_slice(), figure.as_slice())) {
                problems.push(Issue {
                    estimate: name.clone(),
                    message: cat(&[
                        b"the target gives its own figure of ",
                        name,
                        b"'s ",
                        listing::repr(figure).as_bytes(),
                        b" on ",
                        report.pdk.as_bytes(),
                        b", which held no item: remove it",
                    ]),
                    figure: figure.clone(),
                    quantity: String::new(),
                });
            }
        }
    }
    let pdk = report.pdk.clone();
    let latchup_marked = report.latchup_marked;
    for list in [List::Terminals, List::Transients] {
        for (at, finding) in list_mut(report, list).iter_mut().enumerate() {
            if finding.estimate.is_empty() {
                continue;
            }
            if let Some(why) = taken.declined.get(finding.estimate.as_bytes()) {
                if latchup_marked && finding.quantity.starts_with("forward ") {
                    problems.push(Issue {
                        estimate: finding.estimate.clone().into_bytes(),
                        message: format!(
                            "the target declines {} on {pdk}, whose figure tells which junctions \
                             are forward-biased, which GF180MCU's 14.3 asks a block to state: \
                             give the figure of the block's own, with why, in its place",
                            finding.estimate
                        )
                        .into_bytes(),
                        figure: figure_of(finding).into_bytes(),
                        quantity: finding.quantity.clone(),
                    });
                }
                let words = declined(
                    firmness
                        .get(finding.estimate.as_bytes())
                        .map_or("Ledare's estimate", String::as_str),
                    why,
                );
                finding.unchecked = lossy(&words);
                finding.limit_v = 0.0;
                finding.ratio = 0.0;
                finding.over = false;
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
                    estimate: finding.estimate.clone().into_bytes(),
                    message: format!(
                        "the target gives {}'s own figure of {}, {}, on {pdk}: a block overrides \
                         an estimate with a figure of its own, or takes it",
                        finding.estimate,
                        python_format::repr(&figure_of(finding)),
                        volts(figure)
                    )
                    .into_bytes(),
                    figure: figure_of(finding).into_bytes(),
                    quantity: finding.quantity.clone(),
                });
            }
            let holds = held_by(finding.volts, figure, finding.beyond_v);
            finding.limit_v = holds.limit;
            finding.ratio = holds.ratio;
            finding.over = holds.over;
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
) -> Result<Vec<Bytes>, NoKind> {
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
        let Some(figure) = figures.get(finding.device_class.as_bytes()) else {
            continue;
        };
        if !finding.over || !holds_transients(finding)? || given_figure(finding, taken).is_some() {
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
            why: lossy(&figure.why),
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
        let class = finding.device_class.as_bytes();
        *held.get_mut(class).expect("a class of the figures") += 1;
        if meets {
            finding.over = false;
            *met.get_mut(class).expect("a class of the figures") += 1;
        }
    }
    let mut classes: Vec<&Bytes> = figures.items.iter().map(|(class, _)| class).collect();
    classes.sort_by_cached_key(|class| listing::code_points(class));
    let mut problems = Vec::new();
    for class in classes {
        let holds = held.get(class).copied().unwrap_or(0);
        if holds == 0 {
            problems.push(cat(&[
                b"the target gives its own figure for ",
                class,
                format!(
                    "'s transients on {}, but no item of the class is over its DC figure over \
                     the activities' periods: remove it",
                    report.pdk
                )
                .as_bytes(),
            ]));
        } else if met.get(class).copied().unwrap_or(0) == 0 {
            problems.push(cat(&[
                b"the target gives its own figure for ",
                class,
                format!(
                    "'s transients on {}, which none of the {} that it holds meets: raise it, \
                     with why, or remove it and list them",
                    report.pdk,
                    plural(holds, "item")
                )
                .as_bytes(),
            ]));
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
                finding.unchecked = lossy(why);
                finding.limit_v = 0.0;
                finding.ratio = 0.0;
                finding.over = false;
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
                    why: lossy(why),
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
