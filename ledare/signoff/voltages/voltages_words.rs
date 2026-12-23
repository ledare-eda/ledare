// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The voltage test's words (voltages_reading.py): its verdict, by its
//! target's opt-out and what it lists (`judge`, `known_issues`), the nodes
//! that cover each item (`coverage`), the report for people (`summary`),
//! and what the target would list (`to_list`, `entries`, `cover`,
//! `least_figures`, `entry_at_most`), with the words of a finding
//! (`describe`, `percent`, `duration`). A finding is named by its list and
//! its index (`At`), so that the Python hands its caller its own message's.
//! What the Python raised comes back as its class and words (`Raised`), and
//! what `judge` marks, as events in the Python's order, after the marks
//! before it.

// Python's comparisons of floats, which a NaN leaves false, are written as
// the Python wrote them, `not (a > b)` among them, so that a NaN decides as
// it did there.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use std::collections::{BTreeMap, HashMap, HashSet};

use listing::Taken;
use pool_reading::{CheckSection, Declared, Known, Listed, OptOut, Section, sorted};
use python_format::{format_fixed, format_g, format_general};
use voltages_report_rust_proto::ledare::{
    VoltageCause, VoltageFinding as Finding, VoltagesReport as Report,
};

use super::{CHECK, List, NoKind, applied_figure, cause, figure_of, holds_transients, python_sort};

/// What the check reads at the declared states and activities.
pub const READS: &str = "its devices' terminals' voltages";

/// What the check holds, as its failures name it.
pub const SUBJECT: &str = "device";

/// What puts an item over its figure, as a node's entry names it.
pub const CAUSES: [&str; 3] = signoff_checks::item_keys::VOLTAGE_CAUSES;

/// How many of an item's tolerances its `at_most` stands above its ratio.
pub const TOLERANCES: f64 = 2.0;

/// How far above the measured time past its DC figure a suggested own
/// figure for a class's transients stands.
pub const DUTY_MARGIN: f64 = 0.01;

/// ledare/sim/tolerances.py's tolerances: the `Op`'s reltol, the
/// transient's, and vntol.
pub const STATIC_RELTOL: f64 = 1e-6;
pub const TRANSIENT_RELTOL: f64 = 1e-3;
pub const VNTOL: f64 = 1e-6;

/// A finding, by its list and its index in it.
pub type At = (List, usize);

/// A finding's cause, by its finding and its index in its causes.
pub type CauseAt = (List, usize, usize);

/// What the Python raised, its class and words: a KeyError of its key, a
/// ValueError's, an OverflowError's, a ZeroDivisionError's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Raised {
    Key(String),
    Value(&'static str),
    Overflow(&'static str),
    ZeroDivision,
}

impl Raised {
    /// The class and the words that the Python's exception prints, the
    /// last line of its traceback, "<class>: <words>", as
    /// voltages_reading.py raises each (`_raise`, `hold`): a KeyError of
    /// its key, whose words are the key's `repr`, as `str(KeyError(key))`
    /// gives them; a ValueError's and an OverflowError's words; a
    /// ZeroDivisionError's "float division by zero". The words a str's
    /// code points (every judge crate's `Raised` gives them by this
    /// accessor).
    pub fn python(&self) -> (&'static str, String) {
        match self {
            Raised::Key(key) => ("KeyError", ledare_literals::quoted(key)),
            Raised::Value(words) => ("ValueError", (*words).to_string()),
            Raised::Overflow(words) => ("OverflowError", (*words).to_string()),
            Raised::ZeroDivision => ("ZeroDivisionError", "float division by zero".to_string()),
        }
    }
}

impl From<NoKind> for Raised {
    fn from(NoKind(kind): NoKind) -> Self {
        Raised::Key(kind)
    }
}

const NAN_TO_INT: &str = "cannot convert float NaN to integer";
const INF_TO_INT: &str = "cannot convert float infinity to integer";
const EMPTY_MAX: &str = "max() iterable argument is empty";

/// A mark of `judge`'s on the report, in the order that the Python made it.
#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    /// `report.unchecked`, the opt-out's reason.
    Unchecked(String),
    /// What an earlier judging marked cleared: each finding's `known`,
    /// `at_most` and `known_by`, and each stale statement's `known`.
    Cleared,
    /// A stale statement's `known`, by its index.
    StaleKnown { at: usize, why: String },
    /// A finding marked with an entry, which `by` names.
    Known {
        at: At,
        why: String,
        at_most: f64,
        by: String,
    },
}

/// `report`'s list.
pub fn list(report: &Report, of: List) -> &Vec<Finding> {
    match of {
        List::Supplies => &report.supplies,
        List::Terminals => &report.terminals,
        List::Transients => &report.transients,
    }
}

fn list_mut(report: &mut Report, of: List) -> &mut Vec<Finding> {
    match of {
        List::Supplies => &mut report.supplies,
        List::Terminals => &mut report.terminals,
        List::Transients => &mut report.transients,
    }
}

/// The finding `at`.
pub fn at(report: &Report, at: At) -> &Finding {
    &list(report, at.0)[at.1]
}

/// The findings of `lists`, in their order.
fn each(report: &Report, lists: &[List]) -> Vec<At> {
    lists
        .iter()
        .flat_map(|&of| (0..list(report, of).len()).map(move |k| (of, k)))
        .collect()
}

const ALL: [List; 3] = [List::Supplies, List::Terminals, List::Transients];
const MEASURED: [List; 2] = [List::Terminals, List::Transients];

fn volts(value: f64) -> String {
    format!("{} V", format_general(value, 4))
}

fn plural(count: usize, noun: &str) -> String {
    format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
}

fn or(nodes: &[String]) -> String {
    nodes.join(" or ")
}

/// An item's worst value against its figure, for people (`_value`).
fn value(finding: &Finding) -> String {
    let mut text = format!("{}, {}", finding.item, volts(finding.volts));
    if !finding.unchecked.is_empty() {
        return text + &format!(", unchecked: {}", finding.unchecked);
    }
    text += &format!(
        ", {} of {}",
        format_general(finding.ratio, 3),
        volts(finding.limit_v)
    );
    if !finding.bound.is_empty() {
        text += &format!(" (its {})", finding.bound.join(", "));
    }
    text
}

/// A fraction of a period, for people, to two significant figures
/// (`percent`).
pub fn percent(fraction: f64) -> String {
    let value = fraction * 100.0;
    if value >= 9.95 {
        format!("{} %", format_fixed(value, 0))
    } else {
        format!("{} %", format_general(value, 2))
    }
}

/// A time, for people, to three significant figures, in the smallest unit
/// in which it reads below 1000 once rounded (`duration`).
pub fn duration(seconds: f64) -> String {
    for (unit, scale) in [
        ("ps", 1e-12),
        ("ns", 1e-9),
        ("µs", 1e-6),
        ("ms", 1e-3),
        ("s", 1.0),
    ] {
        let text = format_general(seconds / scale, 3);
        let read: f64 = text.parse().expect("a float's words");
        if read.abs() < 1000.0 {
            return format!("{text} {unit}");
        }
    }
    format!("{} s", format_general(seconds, 3))
}

fn past(finding: &Finding) -> String {
    let Some(past) = finding.past.as_option() else {
        return String::new();
    };
    format!(
        "past it for {} of a period, {}, {} at {}",
        percent(past.fraction),
        duration(past.seconds),
        past.state,
        past.condition
    )
}

fn own(finding: &Finding) -> String {
    let Some(figure) = finding.transient_figure.as_option() else {
        return String::new();
    };
    format!(
        "{} the block's own figure for {}'s transients, at most {} of {} for at most {} of a \
         period",
        if figure.met { "within" } else { "beyond" },
        finding.device_class,
        format_g(figure.peak),
        volts(finding.limit_v),
        percent(figure.duty)
    )
}

fn place(finding: &Finding) -> String {
    let mut text = if finding.state.is_empty() {
        String::new()
    } else {
        format!("{} at {}", finding.state, finding.condition)
    };
    if let Some(time_s) = finding.time_s {
        text += &format!(", {} ns into its period", format_general(time_s * 1e9, 4));
    }
    text
}

/// An item's worst value against its figure, and where, and of one over its
/// figure over a period, how long and what the block's own figure makes of
/// it (`describe`).
pub fn describe(finding: &Finding) -> String {
    [value(finding), place(finding), past(finding), own(finding)]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("; ")
}

/// Python's `a > b` of two floats' tuples, `(a0, a1) > (b0, b1)`: the
/// first that `==` doesn't tie decides, by `>`.
fn tuple_gt(a: (f64, f64), b: (f64, f64)) -> bool {
    if a.0 != b.0 {
        a.0 > b.0
    } else if a.1 != b.1 {
        a.1 > b.1
    } else {
        false
    }
}

/// What the test holds to what the target lists, an item by its worst
/// (`judged`), in the order of the items' first findings.
pub fn judged(report: &Report) -> Vec<At> {
    let mut found: Vec<At> = Vec::new();
    let mut by_item: HashMap<&str, usize> = HashMap::new();
    for k in each(report, &ALL) {
        let finding = at(report, k);
        match by_item.get(finding.item.as_str()) {
            None => {
                by_item.insert(finding.item.as_str(), found.len());
                found.push(k);
            }
            Some(&j) => {
                let first = at(report, found[j]);
                let worse = if finding.over != first.over {
                    finding.over && !first.over
                } else {
                    finding.ratio != first.ratio && finding.ratio > first.ratio
                };
                if worse {
                    found[j] = k;
                }
            }
        }
    }
    found
}

/// Whether `finding` is a junction forward-biased past its figure on a PDK
/// that marks such a diffusion (`needs_statement`).
pub fn needs_statement(report: &Report, finding: &Finding) -> bool {
    report.latchup_marked && finding.over && finding.quantity.starts_with("forward ")
}

/// How the figure that holds a junction that needs its statement is told:
/// the PDK package's estimate (`Estimate`, with its firmness), the block's
/// own figure in place of it, or the PDK's (`FigureKind`).
enum FigureKind {
    Estimate(String),
    Own,
    Pdk,
}

fn figure_kind(report: &Report, finding: &Finding) -> FigureKind {
    if finding.estimate.is_empty() {
        FigureKind::Pdk
    } else if finding.own_figure {
        FigureKind::Own
    } else {
        let firmness = report
            .estimated
            .iter()
            .find(|e| e.estimate == finding.estimate && !e.firmness.is_empty())
            .map_or("the PDK package's estimate", |e| {
                pool_reading::estimate_firmness(&e.firmness)
            });
        FigureKind::Estimate(firmness.to_string())
    }
}

/// The ways out of a junction past its figure that the block doesn't state,
/// where no `known_violations` entry can accept it: its statement, or, where
/// its figure is an estimate, a figure of the block's own for it
/// (`ways_out`). `them` says whether the ways out are of several junctions.
/// The override way (`override_way`) is one way out, its steps joined with
/// "and". A junction on the PDK's own figure that is covered beside others
/// is told apart: no override changes its figure, so only its statement
/// accepts it, and the others have the choice.
fn ways_out(entries: &HashSet<String>, findings: &[&Finding], them: bool) -> String {
    // A finding with no estimate is on the PDK's own figure (`figure_kind`).
    let (pdk, others): (Vec<&Finding>, Vec<&Finding>) = findings
        .iter()
        .copied()
        .partition(|f| f.estimate.is_empty());
    let state = format!("state {}", if them { "them" } else { "it" });
    let Some(way) = override_way(entries, &others) else {
        return state;
    };
    if pdk.is_empty() {
        return format!("{state}, or {way}");
    }
    let items: Vec<&str> = pdk.iter().map(|f| f.item.as_str()).collect();
    let other = if others.len() == 1 { "other" } else { "others" };
    format!(
        "state {}, which the PDK's own figure holds, and either state the {other} or {way}",
        items.join(", ")
    )
}

/// The estimates that `report` shows the block to override: those of a
/// finding that the block's own figure holds (`overridden_estimates`), found
/// once for a report's words. An override that held no finding with a figure
/// of the block's own, the reader having refused its figures or their holding
/// only junction diodes, shows none.
fn overridden_estimates(report: &Report) -> HashSet<String> {
    each(report, &ALL)
        .into_iter()
        .map(|k| at(report, k))
        .filter(|f| f.own_figure && !f.estimate.is_empty())
        .map(|f| f.estimate.clone())
        .collect()
}

/// The override way out of `findings` (none on the PDK's own figure), or
/// None where there are none. The steps are grouped by estimate, since a
/// block has one `estimate_override` entry for each, and name the figures
/// (class and polarity) to give and to change in it. A single estimate with
/// a single kind of figure names no class, except one on the estimate's
/// figure where the block is known to override the estimate already
/// (`entries`): its figure goes in that entry, "its estimate_override",
/// whether the entry has none for the class yet or one that the reader
/// refused, so that the words tell neither a second entry nor a second
/// figure of one class, both of which the exceptions file's validation
/// refuses.
fn override_way(entries: &HashSet<String>, findings: &[&Finding]) -> Option<String> {
    // By estimate, the figures to give and those to change.
    let mut steps: BTreeMap<&str, [Vec<String>; 2]> = BTreeMap::new();
    for finding in findings {
        // The estimate's figure or the block's own in its place, as
        // `figure_kind` tells them, without the firmness that it looks up.
        let kind = usize::from(finding.own_figure);
        let figures = &mut steps.entry(&finding.estimate).or_default()[kind];
        let figure = figure_of(finding);
        if !figures.contains(&figure) {
            figures.push(figure);
        }
    }
    if let Some((estimate, [new, changed])) = steps.iter().next()
        && steps.len() == 1
    {
        if changed.is_empty() && !entries.contains(*estimate) {
            return Some(format!(
                "give the block's own figure in an estimate_override of {estimate}, with why"
            ));
        }
        if new.is_empty() {
            return Some(format!(
                "change the block's own figure in its estimate_override of {estimate}, with why"
            ));
        }
    }
    let each_step = match steps.len() {
        0 => return None,
        1 => "",
        _ => "each ",
    };
    let figures = |keys: &[String]| if keys.len() == 1 { "figure" } else { "figures" };
    let steps: Vec<String> = steps
        .into_iter()
        .map(|(estimate, [mut new, mut changed])| {
            new.sort_unstable();
            changed.sort_unstable();
            let (a_new, a_changed) = (figures(&new), figures(&changed));
            let that = if changed.len() == 1 { "that" } else { "those" };
            let (new, changed) = (new.join(" and "), changed.join(" and "));
            if changed.is_empty() {
                let entry = if entries.contains(estimate) {
                    "its"
                } else {
                    "an"
                };
                format!(
                    "give the block's own {a_new} for {new} in {entry} estimate_override of \
                     {estimate}"
                )
            } else if new.is_empty() {
                format!(
                    "change the block's own {a_changed} for {changed} in its estimate_override \
                     of {estimate}"
                )
            } else {
                format!(
                    "in the block's estimate_override of {estimate} give its own {a_new} for \
                     {new} and change {that} for {changed}"
                )
            }
        })
        .collect();
    Some(format!("{}, {each_step}with why", steps.join(", and ")))
}

/// The node and the cause that an entry names, "fn: overshoot", or None of
/// an item's entry (`node_entry`).
pub fn node_entry(listed: &str) -> Option<(&str, &str)> {
    signoff_checks::item_keys::split_voltage_node_cause(listed)
}

fn reltol(finding: &Finding) -> f64 {
    if finding.time_s.is_some() {
        TRANSIENT_RELTOL
    } else {
        STATIC_RELTOL
    }
}

fn tolerance(reltol: f64, value: f64) -> f64 {
    match signoff_holding::tolerance(&reltol, &[value], || Ok(VNTOL)) {
        Ok(found) => found,
        Err(never) => match never {},
    }
}

/// The first greatest of `items` by `key`, as Python's `max` keeps it.
fn first_max<T: Copy>(items: impl IntoIterator<Item = T>, key: impl Fn(T) -> f64) -> Option<T> {
    items
        .into_iter()
        .reduce(|best, next| if key(next) > key(best) { next } else { best })
}

/// The nodes that cover each item, by item, each node's furthest cause, by
/// name (`coverage`), in the order of the items' first findings.
pub fn coverage(report: &Report) -> Vec<(String, Vec<CauseAt>)> {
    let mut by_item: Vec<(&str, Vec<At>)> = Vec::new();
    let mut index: HashMap<&str, usize> = HashMap::new();
    for k in each(report, &MEASURED) {
        let finding = at(report, k);
        if !finding.unchecked.is_empty() {
            continue;
        }
        let j = *index.entry(finding.item.as_str()).or_insert_with(|| {
            by_item.push((finding.item.as_str(), Vec::new()));
            by_item.len() - 1
        });
        by_item[j].1.push(k);
    }
    let bound = |f: &Finding| reltol(f) * (f.volts + 2.0 * report.supply_v) + 2.0 * VNTOL;
    let mut found = Vec::with_capacity(by_item.len());
    for (item, findings) in by_item {
        let worst = at(
            report,
            first_max(findings.iter().copied(), |k| at(report, k).volts).expect("a finding"),
        );
        let reach = worst.volts - bound(worst);
        let causes: Vec<(CauseAt, f64)> = findings
            .iter()
            .filter(|&&k| {
                let f = at(report, k);
                f.volts + bound(f) >= reach
            })
            .flat_map(|&k| {
                let f = at(report, k);
                (0..f.causes.len()).map(move |c| ((k.0, k.1, c), reltol(f)))
            })
            .collect();
        if causes.is_empty() {
            found.push((item.to_string(), Vec::new()));
            continue;
        }
        let cause_of = |c: CauseAt| &list(report, c.0)[c.1].causes[c.2];
        let (far, far_reltol) =
            first_max(causes.iter().copied(), |(c, _)| cause_of(c).beyond_v).expect("a cause");
        let floor = cause_of(far).beyond_v - tolerance(far_reltol, cause_of(far).volts);
        let mut best: HashMap<&str, CauseAt> = HashMap::new();
        for &(c, rel) in &causes {
            let it = cause_of(c);
            if it.beyond_v + tolerance(rel, it.volts) < floor {
                continue;
            }
            match best.get(it.node.as_str()) {
                Some(&first) if !(it.beyond_v > cause_of(first).beyond_v) => {}
                _ => {
                    best.insert(it.node.as_str(), c);
                }
            }
        }
        let mut nodes: Vec<(&str, CauseAt)> = best.into_iter().collect();
        nodes.sort_by(|a, b| a.0.cmp(b.0));
        found.push((
            item.to_string(),
            nodes.into_iter().map(|(_, c)| c).collect(),
        ));
    }
    found
}

/// The coverage by item, for lookups.
struct Covers<'r> {
    report: &'r Report,
    by_item: HashMap<String, Vec<CauseAt>>,
}

impl<'r> Covers<'r> {
    fn of(report: &'r Report) -> Self {
        Covers {
            report,
            by_item: coverage(report).into_iter().collect(),
        }
    }

    fn causes(&self, item: &str) -> Vec<&'r VoltageCause> {
        self.by_item
            .get(item)
            .map(|found| {
                found
                    .iter()
                    .map(|&c| &list(self.report, c.0)[c.1].causes[c.2])
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The nodes that cover `item`, by name (`_nodes`).
    fn nodes(&self, item: &str) -> Vec<String> {
        self.causes(item)
            .into_iter()
            .map(|c| c.node.clone())
            .collect()
    }
}

/// `entry.at_most or 0.0`.
fn or_zero(at_most: Option<f64>) -> f64 {
    match at_most {
        Some(value) if value != 0.0 => value,
        _ => 0.0,
    }
}

/// What of `known` accepts `finding`, an item over its figure that `nodes`
/// cover (`_accepting`).
fn accepting(
    finding: &Finding,
    nodes: &[String],
    known: &HashMap<&str, &Listed>,
) -> Result<Option<String>, Raised> {
    let names: Vec<String> = if nodes.is_empty() {
        vec![finding.item.clone()]
    } else {
        let what = cause(finding)?;
        nodes
            .iter()
            .map(|node| signoff_checks::item_keys::format_voltage_node_cause(node, what))
            .collect()
    };
    Ok(names.into_iter().find(|name| {
        known
            .get(name.as_str())
            .is_some_and(|entry| finding.ratio <= or_zero(entry.at_most))
    }))
}

/// Marks every finding of `item` with `entry`, which `by` names (`_mark`).
fn mark(report: &mut Report, item: &str, by: &str, entry: &Listed, marks: &mut Vec<Mark>) {
    for k in each(report, &ALL) {
        let marked = &mut list_mut(report, k.0)[k.1];
        if marked.item == item {
            marked.known = entry.why.clone();
            marked.at_most = or_zero(entry.at_most);
            marked.known_by = by.to_string();
            marks.push(Mark::Known {
                at: k,
                why: entry.why.clone(),
                at_most: or_zero(entry.at_most),
                by: by.to_string(),
            });
        }
    }
}

/// What fails `report` by what `known` lists, each with the item or the
/// entry that it concerns (`known_issues`), each mark an event; what
/// `cause` raised, after the marks before it.
pub fn known_issues(
    report: &mut Report,
    known: &Known,
    marks: &mut Vec<Mark>,
) -> Result<Vec<(String, String)>, Raised> {
    known_issues_with_notes(
        report,
        known,
        &pool_reading::InheritanceNotes::default(),
        marks,
    )
}

/// Like [`known_issues`], given `notes` from `pool_inheritance` so stale
/// listings of wholly-inherited items (or node-cause entries covering only
/// inherited findings) name the child target(s) and unlisted/beyond findings
/// that worsened a child's baseline quote the child's own figure.
pub fn known_issues_with_notes(
    report: &mut Report,
    known: &Known,
    notes: &pool_reading::InheritanceNotes,
    marks: &mut Vec<Mark>,
) -> Result<Vec<(String, String)>, Raised> {
    known_issues_with_section(report, known, notes, marks, &|_| Section::KnownViolations)
}

/// Like [`known_issues_with_notes`], naming each item's exceptions section via
/// `section` (`Section::listed` against the PDK's `CheckEntry`).
pub fn known_issues_with_section(
    report: &mut Report,
    known: &Known,
    notes: &pool_reading::InheritanceNotes,
    marks: &mut Vec<Mark>,
    section: &CheckSection<'_>,
) -> Result<Vec<(String, String)>, Raised> {
    for k in each(report, &ALL) {
        let f = &mut list_mut(report, k.0)[k.1];
        f.known.clear();
        f.at_most = 0.0;
        f.known_by.clear();
    }
    for statement in &mut report.stale_forward_bias {
        statement.known.clear();
    }
    marks.push(Mark::Cleared);
    let entries: HashMap<&str, &Listed> = known
        .iter()
        .map(|(name, entry)| (name.as_str(), entry))
        .collect();
    let mut problems: Vec<(String, String)> = Vec::new();
    let found: Vec<At> = judged(report);
    let found_by: HashMap<String, At> = found
        .iter()
        .map(|&k| (at(report, k).item.clone(), k))
        .collect();
    let over: Vec<At> = found
        .iter()
        .copied()
        .filter(|&k| at(report, k).over)
        .collect();
    // The stale statements, the last of an item's, by item.
    let mut stale: Vec<(String, usize)> = Vec::new();
    {
        let mut index: HashMap<&str, usize> = HashMap::new();
        for (s, statement) in report.stale_forward_bias.iter().enumerate() {
            match index.get(statement.item.as_str()) {
                Some(&j) => stale[j].1 = s,
                None => {
                    index.insert(statement.item.as_str(), stale.len());
                    stale.push((statement.item.clone(), s));
                }
            }
        }
    }
    stale.sort_by(|a, b| a.0.cmp(&b.0));
    let stale_items: HashSet<String> = stale.iter().map(|(i, _)| i.clone()).collect();
    for (item, s) in &stale {
        match entries.get(item.as_str()) {
            Some(entry) => {
                report.stale_forward_bias[*s].known = entry.why.clone();
                marks.push(Mark::StaleKnown {
                    at: *s,
                    why: entry.why.clone(),
                });
            }
            None => {
                let statement = &report.stale_forward_bias[*s];
                problems.push((
                    item.clone(),
                    format!(
                        "{item} is stated forward-biased ({}), but no condition of the bench \
                         forward-biases it past its figure in {} on {}: list the item in the \
                         exceptions file with the evidence that the bench lacks, or remove the \
                         statement (ForwardBiased)",
                        statement.why, report.cell, report.pdk
                    ),
                ));
            }
        }
    }
    let overridden = overridden_estimates(report);
    let mut by_name: Vec<At> = over.clone();
    by_name.sort_by(|&a, &b| at(report, a).item.cmp(&at(report, b).item));
    let latchup_source = if report.latchup_mark_source.is_empty() {
        "the PDK's latch-up rule".to_string()
    } else {
        report.latchup_mark_source.clone()
    };
    for k in by_name {
        let finding = at(report, k);
        if needs_statement(report, finding) {
            let figure = match figure_kind(report, finding) {
                FigureKind::Estimate(firmness) => {
                    format!(", which is {firmness} ({})", finding.estimate)
                }
                FigureKind::Own => {
                    format!(", which is the block's own figure of {}", finding.estimate)
                }
                FigureKind::Pdk => String::new(),
            };
            problems.push((
                finding.item.clone(),
                format!(
                    "{} is forward-biased past its figure{figure}; {latchup_source} asks a block \
                     to state such a junction (ForwardBiased), marking its diffusion and ringing \
                     it, and on {} no {} entry can accept it, so {}: {}",
                    finding.item,
                    report.pdk,
                    section(&finding.item).name(),
                    ways_out(&overridden, &[finding], false),
                    describe(finding)
                ),
            ));
        }
    }
    // The findings that the statement is needed of, which no entry accepts.
    let stated_over: Vec<At> = over
        .iter()
        .copied()
        .filter(|&k| needs_statement(report, at(report, k)))
        .collect();
    let over: Vec<At> = over
        .into_iter()
        .filter(|&k| !needs_statement(report, at(report, k)))
        .collect();
    let covers = Covers::of(report);
    let nodes: HashMap<String, Vec<String>> = over
        .iter()
        .chain(&stated_over)
        .map(|&k| {
            let item = at(report, k).item.clone();
            let found = covers.nodes(&item);
            (item, found)
        })
        .collect();
    drop(covers);
    let (cell, pdk) = (report.cell.clone(), report.pdk.clone());
    for (listed, entry) in sorted(known) {
        if stale_items.contains(listed) {
            continue;
        }
        let list_name = section(listed).name();
        if let Some((node, what)) = node_entry(listed) {
            let mut puts = false;
            for &k in &over {
                let f = at(report, k);
                if nodes[&f.item].iter().any(|n| n == node) && cause(f)? == what {
                    puts = true;
                    break;
                }
            }
            if !puts {
                let mut stated: Vec<&Finding> = Vec::new();
                for &k in &stated_over {
                    let f = at(report, k);
                    if nodes[&f.item].iter().any(|n| n == node) && cause(f)? == what {
                        stated.push(f);
                    }
                }
                if stated.is_empty() {
                    if let Some(children) = notes.inherited_items.get(listed) {
                        problems.push((
                            listed.clone(),
                            format!(
                                "{list_name} lists {listed}, {}",
                                pool_reading::stale_inherited_clause(children)
                            ),
                        ));
                    } else {
                        problems.push((
                            listed.clone(),
                            format!(
                                "{list_name} lists {listed}, but {node} puts no item over its \
                                 figure by {what} in {cell} on {pdk}: remove it from the list"
                            ),
                        ));
                    }
                } else {
                    let items: Vec<String> = stated.iter().map(|f| f.item.clone()).collect();
                    problems.push((
                        listed.clone(),
                        format!(
                            "{list_name} lists {listed}, which can't accept {} on {pdk}: \
                             {node} puts {} past {} figure, and {latchup_source} asks a block to \
                             state such a junction (ForwardBiased): remove it from the list, and \
                             {}",
                            items.join(", "),
                            if stated.len() == 1 { "it" } else { "them" },
                            if stated.len() == 1 { "its" } else { "their" },
                            ways_out(&overridden, &stated, stated.len() != 1)
                        ),
                    ));
                }
            }
            continue;
        }
        let Some(&k) = found_by.get(listed) else {
            if let Some(children) = notes.inherited_items.get(listed) {
                problems.push((
                    listed.clone(),
                    format!(
                        "{list_name} lists {listed}, {}",
                        pool_reading::stale_inherited_clause(children)
                    ),
                ));
            } else {
                problems.push((
                    listed.clone(),
                    format!(
                        "{list_name} lists {listed}, which the voltage check doesn't measure in \
                         {cell} on {pdk}"
                    ),
                ));
            }
            continue;
        };
        if needs_statement(report, at(report, k)) {
            // No entry accepts it, whatever its `at_most`: it is not marked
            // known, and no larger number would work.
            let finding = at(report, k);
            problems.push((
                listed.clone(),
                format!(
                    "{list_name} lists {listed}, which can't accept it on {pdk}: it is \
                     forward-biased past its figure, and {latchup_source} asks a block to state \
                     such a junction (ForwardBiased): remove it from the list, and {}",
                    ways_out(&overridden, &[finding], false)
                ),
            ));
            continue;
        }
        if each(report, &ALL)
            .into_iter()
            .map(|k| at(report, k))
            .any(|f| f.item == *listed && !f.stated.is_empty())
        {
            // The block states it, so its forward bias is the block's and no
            // entry accepts anything of it: it is not marked known. Any of
            // the item's findings may carry the statement, a DC state's or a
            // period's, where the item's worst is another's within its
            // tolerance, which the statement doesn't mark.
            problems.push((
                listed.clone(),
                format!(
                    "{list_name} lists {listed}, which the block states forward-biased \
                     (ForwardBiased), so that its forward bias past its figure is the block's \
                     and needs no entry on {pdk}: remove it from the list"
                ),
            ));
            continue;
        }
        mark(report, listed, listed, entry, marks);
        let finding = at(report, k);
        let lists = |rest: String| format!("{list_name} lists {listed}{rest}");
        if !finding.unchecked.is_empty() {
            problems.push((
                listed.clone(),
                lists(format!(", which no figure holds: {}", finding.unchecked)),
            ));
        } else if !finding.over {
            if let Some(children) = notes.inherited_items.get(listed) {
                problems.push((
                    listed.clone(),
                    format!(
                        "{list_name} lists {listed}, {}",
                        pool_reading::stale_inherited_clause(children)
                    ),
                ));
            } else {
                problems.push((
                    listed.clone(),
                    lists(format!(
                        ", which is {} of its figure: remove it from the list",
                        format_general(finding.ratio, 4)
                    )),
                ));
            }
        } else if let Some(by) = nodes.get(&finding.item).filter(|by| !by.is_empty()) {
            problems.push((
                listed.clone(),
                lists(format!(
                    ", which {} puts over its figure: list the node and its cause, {}: {}, not \
                     the item",
                    or(by),
                    by[0],
                    cause(finding)?
                )),
            ));
        } else if entry.at_most.is_none_or(|most| finding.ratio > most) {
            let worse = notes
                .worse_than_child
                .get(listed)
                .map(String::as_str)
                .unwrap_or_default();
            let (measured_ratio, accepted_ratio) =
                pool_reading::ratio_and_pin(finding.ratio, or_zero(entry.at_most), 4);
            problems.push((
                listed.clone(),
                format!(
                    "{listed} is {measured_ratio} of its figure, more than the {accepted_ratio} that {list_name} \
                     accepts: {}{worse}",
                    describe(finding)
                ),
            ));
        }
    }
    for &k in &over {
        let finding = at(report, k).clone();
        let item = finding.item.as_str();
        let by = &nodes[item];
        let taking = accepting(&finding, by, &entries)?;
        let listed: Vec<String> = if by.is_empty() {
            Vec::new()
        } else {
            let what = cause(&finding)?;
            by.iter()
                .map(|node| signoff_checks::item_keys::format_voltage_node_cause(node, what))
                .filter(|name| entries.contains_key(name.as_str()))
                .collect()
        };
        if let Some(name) = taking {
            let entry = entries[name.as_str()];
            mark(report, item, &name, entry, marks);
        } else if let Some(first) = listed.first() {
            let entry = entries[first.as_str()];
            mark(report, item, first, entry, marks);
            let most = first_max(
                listed
                    .iter()
                    .map(|name| or_zero(entries[name.as_str()].at_most)),
                |v| v,
            )
            .expect("an entry");
            let list_name = section(first).name();
            let worse = notes
                .worse_than_child
                .get(item)
                .map(String::as_str)
                .unwrap_or_default();
            let (measured_ratio, accepted_ratio) =
                pool_reading::ratio_and_pin(finding.ratio, most, 4);
            problems.push((
                item.to_string(),
                format!(
                    "{item} is {measured_ratio} of its figure, more than the {accepted_ratio} that {list_name} accepts \
                     of {}: {}{worse}",
                    or(&listed),
                    describe(&finding)
                ),
            ));
        } else if !by.is_empty() {
            let what = cause(&finding)?;
            let node_key = signoff_checks::item_keys::format_voltage_node_cause(&by[0], what);
            let list_name = section(&node_key).name();
            let worse = notes
                .worse_than_child
                .get(item)
                .map(String::as_str)
                .unwrap_or_default();
            problems.push((
                item.to_string(),
                format!(
                    "{item} is over its figure, which {} puts there by {what}, which {list_name} \
                     doesn't list on {pdk}: {}{worse}",
                    or(by),
                    describe(&finding)
                ),
            ));
        } else if !entries.contains_key(item) {
            let list_name = section(item).name();
            let worse = notes
                .worse_than_child
                .get(item)
                .map(String::as_str)
                .unwrap_or_default();
            problems.push((
                item.to_string(),
                format!(
                    "{item} is over its figure, which no node puts there and {list_name} \
                     doesn't list on {pdk}: {}{worse}",
                    describe(&finding)
                ),
            ));
        }
    }
    Ok(problems)
}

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

/// Opt-out and report-error preflight for [`judge`]: returns `Some(verdict)`
/// when the opt-out, absent-device status, or `report.error` decides the check
/// without judging individual findings.
pub fn preflight(
    report: &mut Report,
    target: &str,
    no_check: &str,
    known: &Known,
    marks: &mut Vec<Mark>,
) -> Option<Vec<String>> {
    preflight_with_section(report, target, no_check, known, marks, &|_| {
        Section::KnownViolations
    })
}

/// Like [`preflight`], naming each listed item's exceptions section via
/// `section`.
pub fn preflight_with_section(
    report: &mut Report,
    target: &str,
    no_check: &str,
    known: &Known,
    marks: &mut Vec<Mark>,
    section: &CheckSection<'_>,
) -> Option<Vec<String>> {
    let listed: Vec<&str> = sorted(known)
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    let given = OptOut {
        target,
        no_check,
        absent: if report.device_count != 0 {
            ""
        } else {
            SUBJECT
        },
        unanswered: report.unanswered,
    };
    let (verdict, unchecked) = pool_reading::opt_out_verdict_with_section(
        &declared(report),
        CHECK,
        READS,
        given,
        &listed,
        section,
    );
    if let Some(why) = unchecked {
        report.unchecked = why.clone();
        marks.push(Mark::Unchecked(why));
    }
    if let Some(verdict) = verdict {
        return Some(verdict);
    }
    if !report.error.is_empty() {
        return Some(vec![report.error.clone()]);
    }
    None
}

/// What fails `report`, which `target`'s action wrote (`judge`), each
/// mark an event; what `cause` raised, after the marks before it.
pub fn judge(
    report: &mut Report,
    target: &str,
    no_check: &str,
    known: &Known,
    marks: &mut Vec<Mark>,
) -> Result<Vec<String>, Raised> {
    if let Some(verdict) = preflight(report, target, no_check, known, marks) {
        return Ok(verdict);
    }
    Ok(known_issues(report, known, marks)?
        .into_iter()
        .map(|(_, message)| message)
        .collect())
}

/// Each quantity's worst of `findings`, by ratio, then volts (`_worst`).
fn worst(report: &Report, findings: &[At]) -> Vec<At> {
    let mut found: Vec<At> = Vec::new();
    let mut index: HashMap<&str, usize> = HashMap::new();
    for &k in findings {
        let f = at(report, k);
        match index.get(f.quantity.as_str()) {
            None => {
                index.insert(f.quantity.as_str(), found.len());
                found.push(k);
            }
            Some(&j) => {
                let best = at(report, found[j]);
                if tuple_gt((f.ratio, f.volts), (best.ratio, best.volts)) {
                    found[j] = k;
                }
            }
        }
    }
    found
}

/// Python's `<` of two keys `(-ratio, -volts, item)`.
fn worst_first(a: &Finding, b: &Finding) -> bool {
    let (ar, br) = (-a.ratio, -b.ratio);
    if ar != br {
        return ar < br;
    }
    let (av, bv) = (-a.volts, -b.volts);
    if av != bv {
        return av < bv;
    }
    a.item < b.item
}

/// A place's key, as a dict holds it: its state, condition and time, a NaN
/// time a key of its own, as no NaN equals another, and -0.0 nought's.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Time {
    None,
    Bits(u64),
    Unequal(usize),
}

/// How many of `findings` are over their figures, from how many nodes, and
/// each by the nodes that cover it, then where it is worst (`_by_node`).
fn by_node(report: &Report, findings: &[At], covers: &Covers) -> Vec<String> {
    let mut over: Vec<At> = findings
        .iter()
        .copied()
        .filter(|&k| at(report, k).over)
        .collect();
    python_sort::sort(&mut over, |&a, &b| {
        worst_first(at(report, a), at(report, b))
    });
    type Place = (String, String, Time);
    // By the nodes that cover them, the items by where they are worst.
    type Group = (Vec<String>, Vec<(Place, Vec<At>)>);
    let mut groups: Vec<Group> = Vec::new();
    let mut group_at: HashMap<Vec<String>, usize> = HashMap::new();
    let mut place_at: Vec<HashMap<Place, usize>> = Vec::new();
    for (n, &k) in over.iter().enumerate() {
        let f = at(report, k);
        let time = match f.time_s {
            None => Time::None,
            Some(t) if t.is_nan() => Time::Unequal(n),
            Some(t) => Time::Bits((t + 0.0).to_bits()),
        };
        let key: Place = (f.state.clone(), f.condition.clone(), time);
        let nodes = covers.nodes(&f.item);
        let g = *group_at.entry(nodes.clone()).or_insert_with(|| {
            groups.push((nodes, Vec::new()));
            place_at.push(HashMap::new());
            groups.len() - 1
        });
        let p = *place_at[g].entry(key.clone()).or_insert_with(|| {
            groups[g].1.push((key, Vec::new()));
            groups[g].1.len() - 1
        });
        groups[g].1[p].1.push(k);
    }
    let nodes: HashSet<&String> = groups.iter().flat_map(|(g, _)| g).collect();
    let mut lines = vec![format!(
        "  {} over their figures{}",
        plural(over.len(), "item"),
        if nodes.is_empty() {
            String::new()
        } else {
            format!(", from {}", plural(nodes.len(), "node"))
        }
    )];
    let order: Vec<usize> = (0..groups.len())
        .filter(|&g| !groups[g].0.is_empty())
        .chain((0..groups.len()).filter(|&g| groups[g].0.is_empty()))
        .collect();
    for g in order {
        let (group, places) = &groups[g];
        let whys: HashSet<&str> = places
            .iter()
            .flat_map(|(_, found)| found.iter().map(|&k| at(report, k).known.as_str()))
            .collect();
        let count: usize = places.iter().map(|(_, found)| found.len()).sum();
        let shared = if whys.len() == 1 && count > 1 {
            *whys.iter().next().expect("a why")
        } else {
            ""
        };
        lines.push(if group.is_empty() {
            format!(
                "    no node beyond the supplies, {}:",
                plural(count, "item")
            )
        } else {
            format!("    {}, {}:", or(group), plural(count, "item"))
        });
        if !shared.is_empty() {
            lines.push(format!("      each known: {shared}"));
        }
        for (_, found) in places {
            let first = at(report, found[0]);
            let mut where_ = place(first);
            if where_.is_empty() {
                where_ = "at the use's highest supply".to_string();
            }
            lines.push(format!("      {where_}:"));
            for &k in found {
                let finding = at(report, k);
                let own: HashMap<&str, &VoltageCause> = finding
                    .causes
                    .iter()
                    .map(|c| (c.node.as_str(), c))
                    .collect();
                let reaches: String = covers
                    .causes(&finding.item)
                    .into_iter()
                    .map(|c| {
                        let held = own.get(c.node.as_str()).copied().unwrap_or(c);
                        format!(", {} at {}", c.node, volts(held.volts))
                    })
                    .collect();
                let mut known = String::new();
                if !finding.known.is_empty() {
                    let by = &finding.known_by;
                    let named = group.len() > 1 && *by != finding.item;
                    known = format!("; known, at most {}", format_g(finding.at_most));
                    if named {
                        known += &format!(" by {by}");
                    }
                    if shared.is_empty() {
                        known += &format!(": {}", finding.known);
                    }
                }
                lines.push(format!("        {}{reaches}{known}", value(finding)));
            }
        }
    }
    lines
}

/// The items over their DC figures over the activities' periods that the
/// target's own figures for their classes' transients hold, by class
/// (`_own_lines`).
fn own_lines(report: &Report) -> Vec<String> {
    let mut by_class: Vec<(&str, Vec<usize>)> = Vec::new();
    let mut index: HashMap<&str, usize> = HashMap::new();
    for (k, f) in report.transients.iter().enumerate() {
        if f.transient_figure.is_set() {
            let j = *index.entry(f.device_class.as_str()).or_insert_with(|| {
                by_class.push((f.device_class.as_str(), Vec::new()));
                by_class.len() - 1
            });
            by_class[j].1.push(k);
        }
    }
    by_class.sort_by(|a, b| a.0.cmp(b.0));
    let mut lines = Vec::new();
    for (class, mut found) in by_class {
        let figure = &*report.transients[found[0]].transient_figure;
        let met = found
            .iter()
            .filter(|&&k| report.transients[k].transient_figure.met)
            .count();
        lines.push(format!(
            "  {class}'s transients by the block's own figure, at most {} of the figure that \
             holds each at DC for at most {} of a period, in place of it: {met} of {} within it; \
             {}",
            format_g(figure.peak),
            percent(figure.duty),
            plural(found.len(), "item"),
            figure.why
        ));
        python_sort::sort(&mut found, |&a, &b| {
            let (fa, fb) = (&report.transients[a], &report.transients[b]);
            let (ra, rb) = (-fa.ratio, -fb.ratio);
            if ra != rb { ra < rb } else { fa.item < fb.item }
        });
        lines.extend(
            found
                .into_iter()
                .map(|k| format!("    {}", describe(&report.transients[k]))),
        );
    }
    lines
}

/// What a kind of figures is, for people, as the test and the sign-off
/// table say it, by its number of `VoltageFigures.Kind`: `KINDS`' words,
/// or "figures" of a kind that it doesn't name, as both read it
/// (`KINDS.get(report.kind, "figures")`).
pub fn kind(kind: i32) -> &'static str {
    match kind {
        1 => "limits for a device's life",
        2 => "model validity, not limits for a device's life",
        _ => "figures",
    }
}

/// What `report` says, for people (`summary`).
pub fn summary(report: &Report) -> String {
    let head = format!("Voltages of {} on {}", report.cell, report.pdk);
    if !report.unchecked.is_empty() {
        return format!("{head}: unchecked: {}", report.unchecked);
    }
    if !report.error.is_empty() {
        return format!("{head}: not measured: {}", report.error);
    }
    let held = if report.source.is_empty() {
        format!("{head}, no published PDK voltage figure")
    } else {
        format!(
            "{head}, held to {} ({})",
            report.source,
            kind(report.kind.to_i32())
        )
    };
    if report.device_count == 0 {
        return format!("{held}\n  No device");
    }
    let mut states = report.states.join(", ");
    if states.is_empty() {
        states = "none, as its spec declares none".to_string();
    }
    let covers = Covers::of(report);
    let terminals = each(report, &[List::Terminals]);
    let transients = each(report, &[List::Transients]);
    let mut lines = vec![
        held,
        format!(
            "  At the use's highest supply, {}, each class:",
            volts(report.supply_v)
        ),
    ];
    lines.extend(
        report
            .supplies
            .iter()
            .map(|f| format!("    {}", describe(f))),
    );
    lines.push(format!(
        "  At the DC states, {states}{}{}",
        if report.states.is_empty() {
            String::new()
        } else {
            format!(", at {}", report.conditions)
        },
        if report.terminals.is_empty() {
            ""
        } else {
            ", the worst of each quantity:"
        }
    ));
    lines.extend(
        worst(report, &terminals)
            .into_iter()
            .map(|k| format!("    {}", describe(at(report, k)))),
    );
    lines.extend(by_node(
        report,
        &each(report, &[List::Supplies, List::Terminals]),
        &covers,
    ));
    if !report.activities.is_empty() {
        lines.push(format!(
            "  Over the periods of the activities {}, at {}, the worst of each quantity:",
            report.activities.join(", "),
            report.conditions
        ));
        lines.extend(
            worst(report, &transients)
                .into_iter()
                .map(|k| format!("    {}", describe(at(report, k)))),
        );
        lines.extend(by_node(report, &transients, &covers));
        lines.extend(own_lines(report));
    }
    let stated: Vec<&Finding> = report
        .terminals
        .iter()
        .chain(&report.transients)
        .filter(|f| !f.stated.is_empty())
        .collect();
    if !stated.is_empty() {
        lines.push("  Stated forward-biased, marked and ringed (ForwardBiased):".to_string());
        lines.extend(
            stated
                .into_iter()
                .map(|f| format!("    {}: {}", describe(f), f.stated)),
        );
    }
    if !report.stale_forward_bias.is_empty() {
        lines.push("  Stated forward-biased, for which the bench gives no evidence:".to_string());
        lines.extend(report.stale_forward_bias.iter().map(|s| {
            let known = if s.known.is_empty() {
                String::new()
            } else {
                format!("; known: {}", s.known)
            };
            format!("    {}: {}{known}", s.item, s.why)
        }));
    }
    lines.join("\n")
}

/// How far `finding`'s `at_most` stands above its ratio, at least
/// (`margin`): `TOLERANCES` of its tolerance bounded from its value, as a
/// fraction of its figure; Python's ZeroDivisionError of a figure of nought.
pub fn margin(finding: &Finding, supply_v: f64, reltol: f64) -> Result<f64, Raised> {
    let bound = reltol * (finding.volts + 2.0 * supply_v) + 2.0 * VNTOL;
    if finding.limit_v == 0.0 {
        return Err(Raised::ZeroDivision);
    }
    Ok(TOLERANCES * bound / finding.limit_v)
}

/// `math.ceil(round(x, 6)) / 100` of `x`, a hundredth's count: `round` to
/// six places as the format "f" writes them, and `ceil`'s int divided by
/// 100, which a float divides exactly rounded; Python's ValueError of a
/// NaN and OverflowError of an infinity.
fn hundredths_up(x: f64) -> Result<f64, Raised> {
    let rounded: f64 = format_fixed(x, 6).parse().expect("a float's words");
    if rounded.is_nan() {
        return Err(Raised::Value(NAN_TO_INT));
    }
    if rounded.is_infinite() {
        return Err(Raised::Overflow(INF_TO_INT));
    }
    // An int has no sign of nought.
    Ok((rounded.ceil() + 0.0) / 100.0)
}

/// The `at_most` that accepts `ratio`, `margin_of` above it, rounded up to
/// a hundredth (`at_most`).
pub fn at_most(ratio: f64, margin_of: f64) -> Result<f64, Raised> {
    hundredths_up((ratio + margin_of) * 100.0)
}

/// The `at_most` that accepts `item` of `report` wherever it is measured
/// (`entry_at_most`): Python's ValueError where none of its findings has a
/// figure and a finite ratio.
pub fn entry_at_most(report: &Report, item: &str) -> Result<f64, Raised> {
    let mut best: Option<f64> = None;
    for (lists, rel) in [
        (&[List::Supplies, List::Terminals][..], STATIC_RELTOL),
        (&[List::Transients][..], TRANSIENT_RELTOL),
    ] {
        for k in each(report, lists) {
            let f = at(report, k);
            if f.item != item
                || !f.unchecked.is_empty()
                || !(f.limit_v > 0.0)
                || !f.ratio.is_finite()
            {
                continue;
            }
            let found = at_most(f.ratio, margin(f, report.supply_v, rel)?)?;
            best = Some(match best {
                Some(b) if !(found > b) => b,
                _ => found,
            });
        }
    }
    best.ok_or(Raised::Value(EMPTY_MAX))
}

/// A greedy cover of node-caused `findings` by cause (`_cover_findings`):
/// by node, its causes, each sorted.
fn cover_findings(
    report: &Report,
    findings: &[At],
    covers: &Covers,
) -> Result<Vec<(String, Vec<&'static str>)>, Raised> {
    // By cause, its items' nodes, each item once, as a dict of them keeps
    // it, its last nodes in its first place.
    type Items = Vec<(String, Vec<String>)>;
    let mut by_cause: Vec<(&'static str, Items)> = Vec::new();
    let mut item_at: Vec<HashMap<String, usize>> = Vec::new();
    for &k in findings {
        let f = at(report, k);
        let nodes = covers.nodes(&f.item);
        if nodes.is_empty() {
            continue;
        }
        let what = cause(f)?;
        let j = match by_cause.iter().position(|(c, _)| *c == what) {
            Some(j) => j,
            None => {
                by_cause.push((what, Vec::new()));
                item_at.push(HashMap::new());
                by_cause.len() - 1
            }
        };
        match item_at[j].get(&f.item) {
            Some(&i) => by_cause[j].1[i].1 = nodes,
            None => {
                item_at[j].insert(f.item.clone(), by_cause[j].1.len());
                by_cause[j].1.push((f.item.clone(), nodes));
            }
        }
    }
    by_cause.sort_by(|a, b| a.0.cmp(b.0));
    let mut chosen: Vec<(String, Vec<&'static str>)> = Vec::new();
    for (what, items) in by_cause {
        let mut left: HashSet<usize> = (0..items.len()).collect();
        while !left.is_empty() {
            let mut counts: HashMap<&str, usize> = HashMap::new();
            for &i in &left {
                for node in &items[i].1 {
                    *counts.entry(node.as_str()).or_insert(0) += 1;
                }
            }
            let node = counts
                .iter()
                .min_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)))
                .map(|(n, _)| n.to_string())
                .expect("a node");
            match chosen.iter_mut().find(|(n, _)| *n == node) {
                Some((_, causes)) => causes.push(what),
                None => chosen.push((node.clone(), vec![what])),
            }
            left.retain(|&i| !items[i].1.contains(&node));
        }
    }
    for (_, causes) in &mut chosen {
        causes.sort_unstable();
    }
    chosen.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(chosen)
}

/// A small set of node entries that covers every item over its figure with
/// a finite ratio that a node puts there, but a junction that the block
/// must state (`cover`).
pub fn cover(report: &Report) -> Result<Vec<(String, Vec<&'static str>)>, Raised> {
    let covers = Covers::of(report);
    let eligible: Vec<At> = judged(report)
        .into_iter()
        .filter(|&k| {
            let f = at(report, k);
            f.over && f.ratio.is_finite() && !needs_statement(report, f)
        })
        .collect();
    cover_findings(report, &eligible, &covers)
}

fn eligible_transient(f: &Finding, taken: &Taken) -> Result<bool, Raised> {
    Ok((f.over || f.transient_figure.is_set())
        && holds_transients(f)?
        && f.ratio.is_finite()
        && applied_figure(f, taken).is_none())
}

/// Count eligible overshoots still over their applicable figure and
/// record whether the block has stated a transient figure for the class.
fn overshoots_by_class<'a>(
    report: &'a Report,
    taken: &Taken,
) -> Result<HashMap<&'a str, (usize, bool)>, Raised> {
    let mut counts = HashMap::new();
    for f in &report.transients {
        if f.over && eligible_transient(f, taken)? {
            let entry = counts.entry(f.device_class.as_str()).or_insert((0, false));
            entry.0 += 1;
            entry.1 |= f.transient_figure.is_set();
        }
    }
    Ok(counts)
}

/// By class, its least own figure for its transients, `(peak, duty,
/// count)`.
pub type Least = Vec<(String, (f64, f64, usize))>;

pub fn least_figures(report: &Report, taken: &Taken) -> Result<Least, Raised> {
    let mut by_class: Vec<(&str, Vec<&Finding>)> = Vec::new();
    for f in &report.transients {
        if eligible_transient(f, taken)? {
            match by_class.iter_mut().find(|(c, _)| *c == f.device_class) {
                Some((_, found)) => found.push(f),
                None => by_class.push((f.device_class.as_str(), vec![f])),
            }
        }
    }
    by_class.retain(|(_, found)| found.iter().any(|f| f.over));
    by_class.sort_by(|a, b| a.0.cmp(b.0));
    let mut out = Vec::new();
    for (class, found) in by_class {
        let mut peak: Option<f64> = None;
        for f in &found {
            let v = at_most(f.ratio, margin(f, report.supply_v, TRANSIENT_RELTOL)?)?;
            peak = Some(match peak {
                Some(b) if !(v > b) => b,
                _ => v,
            });
        }
        let longest = first_max(found.iter().map(|f| f.past.fraction), |v| v).expect("a finding");
        let duty = hundredths_up((longest + DUTY_MARGIN) * 100.0)?;
        out.push((
            class.to_string(),
            (peak.expect("a finding"), duty, found.len()),
        ));
    }
    Ok(out)
}

/// A suggested listing key and the findings it covers (`Entry`).
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub key: String,
    pub findings: Vec<At>,
    pub node: String,
    pub cause: String,
}

/// The entries needed for the report's shortfalls (`entries`).
pub fn entries(report: &Report) -> Result<Vec<Entry>, Raised> {
    let covers = Covers::of(report);
    let over: Vec<At> = judged(report)
        .into_iter()
        .filter(|&k| at(report, k).over)
        .collect();
    let finite: Vec<At> = over
        .iter()
        .copied()
        .filter(|&k| at(report, k).ratio.is_finite())
        .collect();
    let mut found = Vec::new();
    for (node, causes) in cover(report)? {
        for what in causes {
            let mut covered = Vec::new();
            for &k in &finite {
                let f = at(report, k);
                if cause(f)? == what && covers.nodes(&f.item).contains(&node) {
                    covered.push(k);
                }
            }
            found.push(Entry {
                key: signoff_checks::item_keys::format_voltage_node_cause(&node, what),
                findings: covered,
                node: node.clone(),
                cause: what.to_string(),
            });
        }
    }
    let mut by_item = over;
    by_item.sort_by(|&a, &b| at(report, a).item.cmp(&at(report, b).item));
    for k in by_item {
        let f = at(report, k);
        if !f.ratio.is_finite() || covers.nodes(&f.item).is_empty() || needs_statement(report, f) {
            found.push(Entry {
                key: f.item.clone(),
                findings: vec![k],
                node: String::new(),
                cause: String::new(),
            });
        }
    }
    found.extend(report.stale_forward_bias.iter().map(|s| Entry {
        key: s.item.clone(),
        findings: Vec::new(),
        node: String::new(),
        cause: String::new(),
    }));
    Ok(found)
}

/// The statement of `finding`'s junction, ready to paste (`_statement`);
/// Python's KeyError of a quantity of no junction's terminal.
fn statement(finding: &Finding) -> Result<String, Raised> {
    let named = match finding.item.rfind(": ") {
        Some(at) => &finding.item[..at],
        None => finding.item.as_str(),
    };
    let named = circuit_references::Reference::split(named);
    let device = named.leaf;
    let terminal = match finding.quantity.as_str() {
        "forward V_DB" => "d",
        "forward V_SB" => "s",
        other => return Err(Raised::Key(other.to_string())),
    };
    let place = if named.path.is_empty() {
        String::new()
    } else {
        format!(" in {}'s module", circuit_references::join(&named.path))
    };
    Ok(format!(
        "    forward_biased(term(\"{device}.{terminal}\"), why = \"<why>\"),  # {}{place}",
        describe(finding)
    ))
}

/// What the target would list for the check on the report's PDK to accept
/// every item over its figure, where `known` doesn't, ready to paste
/// (`to_list`); empty where `known` accepts every item.
pub fn to_list(
    report: &Report,
    known: &Known,
    taken: &Taken,
    target: &str,
) -> Result<String, Raised> {
    to_list_with_section(report, report, known, taken, target, &|_| {
        Section::KnownViolations
    })
}

/// Like [`to_list`], placing each new item into `known_violation` or
/// `guideline_decline` according to `section` (`Section::listed`).
/// List only the residual findings in `report`. A replacement figure can
/// invalidate inheritance, so it must hold the full report before inheritance.
pub fn to_list_with_section(
    report: &Report,
    full_report: &Report,
    known: &Known,
    taken: &Taken,
    target: &str,
    section: &CheckSection<'_>,
) -> Result<String, Raised> {
    let covers = Covers::of(report);
    let entries: HashMap<&str, &Listed> = known
        .iter()
        .map(|(name, entry)| (name.as_str(), entry))
        .collect();
    let over: Vec<At> = judged(report)
        .into_iter()
        .filter(|&k| at(report, k).over)
        .collect();
    let mut all = true;
    for &k in &over {
        let f = at(report, k);
        if needs_statement(report, f) || accepting(f, &covers.nodes(&f.item), &entries)?.is_none() {
            all = false;
            break;
        }
    }
    if all {
        return Ok(String::new());
    }
    let mut statements: Vec<String> = Vec::new();
    let mut infinite: Vec<String> = Vec::new();
    let mut update: Vec<(String, f64)> = Vec::new();
    let mut node_found: Vec<At> = Vec::new();
    let mut individual: Vec<At> = Vec::new();
    let over_stated: Vec<At> = over
        .iter()
        .copied()
        .filter(|&k| needs_statement(report, at(report, k)))
        .collect();
    let mut by_item = over;
    by_item.sort_by(|&a, &b| at(report, a).item.cmp(&at(report, b).item));
    for k in by_item {
        let f = at(report, k);
        if needs_statement(report, f) {
            statements.push(statement(f)?);
            continue;
        }
        let nodes = covers.nodes(&f.item);
        if accepting(f, &nodes, &entries)?.is_some() {
            continue;
        }
        if !f.ratio.is_finite() {
            infinite.push(format!(
                "# {} is infinitely over its figure, which no entry accepts",
                f.item
            ));
            continue;
        }
        let what = cause(f)?;
        let mut existing: Vec<String> = nodes
            .iter()
            .map(|node| signoff_checks::item_keys::format_voltage_node_cause(node, what))
            .filter(|name| entries.contains_key(name.as_str()))
            .collect();
        if nodes.is_empty() && entries.contains_key(f.item.as_str()) {
            existing.push(f.item.clone());
        }
        if existing.is_empty() {
            if nodes.is_empty() {
                individual.push(k);
            } else {
                node_found.push(k);
            }
            continue;
        }
        existing.sort_unstable();
        let key = existing.swap_remove(0);
        let bound = entry_at_most(report, &f.item)?;
        match update.iter_mut().find(|(n, _)| *n == key) {
            Some((_, b)) => {
                if bound > *b {
                    *b = bound;
                }
            }
            None => {
                let start = 0.0;
                update.push((key, if bound > start { bound } else { start }));
            }
        }
    }
    let mut new_rules: Vec<String> = Vec::new();
    let mut new_guidelines: Vec<String> = Vec::new();
    for (node, causes) in cover_findings(report, &node_found, &covers)? {
        for what in causes {
            let mut most: Option<f64> = None;
            for &k in &node_found {
                let f = at(report, k);
                if cause(f)? == what && covers.nodes(&f.item).contains(&node) {
                    let v = entry_at_most(report, &f.item)?;
                    most = Some(match most {
                        Some(b) if !(v > b) => b,
                        _ => v,
                    });
                }
            }
            let most = most.ok_or(Raised::Value(EMPTY_MAX))?;
            let key = signoff_checks::item_keys::format_voltage_node_cause(&node, what);
            let line = format!(
                "  item {{ name: {} at_most: {} }}",
                pool_reading::textproto_string(&key),
                format_g(most)
            );
            match section(&key) {
                Section::KnownViolations => new_rules.push(line),
                Section::GuidelineDeclines => new_guidelines.push(line),
            }
        }
    }
    for &k in &individual {
        let f = at(report, k);
        let most = entry_at_most(report, &f.item)?;
        let line = format!(
            "  item {{ name: {} at_most: {} }}  # no node puts it over its figure",
            pool_reading::textproto_string(&f.item),
            format_g(most)
        );
        match section(&f.item) {
            Section::KnownViolations => new_rules.push(line),
            Section::GuidelineDeclines => new_guidelines.push(line),
        }
    }
    update.sort_by(|a, b| a.0.cmp(&b.0));
    let update_items: Vec<String> = update
        .iter()
        .map(|(key, bound)| {
            format!(
                "  item {{ name: {} at_most: {} }}  # listed: \"{}\"",
                pool_reading::textproto_string(key),
                format_g(*bound),
                entries[key.as_str()].why
            )
        })
        .collect();
    let mut lines: Vec<String> = Vec::new();
    let emit_block = |lines: &mut Vec<String>, statement: &str, items: &[String]| {
        lines.push(format!(
            "For voltages on {}, the new {statement} items for the target's exceptions \
             file would be:",
            report.pdk
        ));
        lines.push(format!("{statement} {{"));
        lines.push("  check: \"voltages\"".to_string());
        lines.push(format!(
            "  pdk: {}",
            pool_reading::textproto_string(&report.pdk)
        ));
        if !target.is_empty() {
            lines.push(format!(
                "  target: {}",
                pool_reading::textproto_string(target)
            ));
        }
        lines.push("  why: \"<why>\"".to_string());
        lines.extend(items.iter().cloned());
        lines.push("}".to_string());
    };
    if !new_rules.is_empty() {
        emit_block(&mut lines, Section::KnownViolations.statement(), &new_rules);
    }
    if !new_guidelines.is_empty() {
        emit_block(
            &mut lines,
            Section::GuidelineDeclines.statement(),
            &new_guidelines,
        );
    }
    if !update_items.is_empty() {
        lines.push(format!(
            "To update existing items for voltages on {}:",
            report.pdk
        ));
        lines.extend(update_items);
    }
    lines.extend(infinite);
    if !statements.is_empty() {
        lines.push(format!(
            "For voltages on {}, which marks a forward-biased diffusion and where no \
             known_violations entry can accept a junction past its figure, the block's \
             schematic would state each junction forward-biased, in its intents, with why, \
             which marks its diffusion and rings its row:",
            report.pdk
        ));
        lines.extend(statements);
        let mut estimates: Vec<String> = Vec::new();
        for &k in &over_stated {
            let f = at(report, k);
            if matches!(figure_kind(report, f), FigureKind::Estimate(_))
                && !estimates.contains(&f.estimate)
            {
                estimates.push(f.estimate.clone());
            }
        }
        estimates.sort_unstable();
        if !estimates.is_empty() {
            lines.push(format!(
                "Or, where the figure is the PDK package's estimate, an estimate_override of {} \
                 in the target's exceptions file, with the block's own figure and why.",
                or(&estimates)
            ));
        }
    }
    let remaining = overshoots_by_class(report, taken)?;
    if !remaining.is_empty() {
        let full = overshoots_by_class(full_report, taken)?;
        lines.push(format!(
            "For reference, covering all eligible transients on {} requires the following \
             figures with margin. Replace an existing figure only if the new peak and duty are justified.",
            report.pdk
        ));
        for (class, (peak, duty, count)) in least_figures(full_report, taken)? {
            let Some(&(residual, stated)) = remaining.get(class.as_str()) else {
                continue;
            };
            let beyond = full[class.as_str()].0;
            let inherited = beyond - residual;
            let mut counts = format!("{} over DC", plural(count, "item"));
            if stated {
                counts.push_str(&format!(", {beyond} beyond the stated figure"));
            }
            if inherited > 0 {
                counts.push_str(&format!(
                    ", {inherited} inherited, {residual} left for the parent"
                ));
                lines.push(format!(
                    "# Changing the {class} figure stops inheritance from children that keep the current figure."
                ));
            }
            if duty < 1.0 {
                lines.push(format!("transient_figure {{  # {counts}"));
                lines.push(format!("  pdk: \"{}\"", report.pdk));
                if !target.is_empty() {
                    lines.push(format!("  target: \"{target}\""));
                }
                lines.push(format!("  device_class: \"{class}\""));
                lines.push(format!("  peak: {}", format_g(peak)));
                lines.push(format!("  duty: {}", format_g(duty)));
                lines.push("  why: \"<why>\"".to_string());
                lines.push("}".to_string());
            } else {
                lines.push(format!(
                    "# {class}: {counts}. No figure covers them with the suggested margin, \
                     as duty must be below 1."
                ));
            }
        }
    }
    Ok(lines.join("\n"))
}
