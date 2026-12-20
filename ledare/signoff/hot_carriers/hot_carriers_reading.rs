// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The hot carrier test's verdict on its check's report, from the report
//! alone (hot_carriers_reading.py; proposals/done/layout_in_rust.md, step 16i):
//! its target's opt-out (`judge`, through `pool_reading`), what kept the
//! check from measuring, what the target takes of Ledare's estimates of the
//! figures, a decline or its own figure (`as_taken`), and each finding over
//! its figure against what the target lists (`known_problems`); what the
//! target would list (`to_list`); the figures that hold the findings
//! (`applied`); and the report for people (`summary`). A judge's crate
//! (decisions/signoff.md, "No action's program contains a test's
//! judging code"), which the tests' program and the sign-off table link;
//! its binding went with hot_carriers_reading.py, which gave it
//! (16i-15j).
//!
//! The verdict marks the report as the target sees it, as the Python marked
//! its message: the report here, and each mark, in the Python's order
//! (`Event`). Every str that a caller gives is UTF-8, as pool_reading.rs
//! takes it.

use std::collections::{HashMap, HashSet};

use hot_carriers_report_rust_proto::ledare::{
    HotCarrierDevice as Device, HotCarrierFinding as Finding, HotCarrierOwnFigure as OwnFigure,
    HotCarrierPoint as Point, HotCarriersReport as Report,
};
use listing::{Dict, Taken};
use pool_reading::{CheckSection, Declared, Known, OptOut, Section, sorted};
use python_format::{format_g, format_general};

/// The key that names the check in `known_violations` and `unchecked`.
pub const CHECK: &str = "hot_carriers";

/// The check, for people, as its test and its failures name it.
pub const NAME: &str = "hot carrier";

/// What the check reads at the declared states and activities.
pub const READS: &str = "its MOSFETs' currents and voltages";

/// What the check holds, as its failures name it.
pub const SUBJECT: &str = "MOSFET";

/// The field of the answer that is the current's (`CURRENT_FIELD`).
pub const CURRENT_FIELD: &str = "current";

/// The findings, as an item names each after its device.
pub const DRAIN: &str = signoff_checks::item_keys::HOT_CARRIER_DRAIN;
pub const BIDIRECTIONAL: &str = signoff_checks::item_keys::HOT_CARRIER_BIDIRECTIONAL;
pub const AGING_CRITICAL: &str = signoff_checks::item_keys::HOT_CARRIER_AGING_CRITICAL;

/// What Python's float division by zero raises, a ZeroDivisionError's
/// words.
pub const DIVISION_BY_ZERO: &str = "float division by zero";

/// A float division by zero, which the Python raised.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DivisionByZero;

/// A device's finding, by its field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Drain,
    Bidirectional,
    AgingCritical,
}

impl Which {
    /// The finding's field of `HotCarrierDevice`.
    pub fn field(self) -> &'static str {
        match self {
            Which::Drain => "drain",
            Which::Bidirectional => "bidirectional",
            Which::AgingCritical => "aging_critical",
        }
    }
}

/// A way of a device's frontier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Forward,
    Reverse,
}

impl Way {
    /// The way's field of `HotCarrierDevice`.
    pub fn field(self) -> &'static str {
        match self {
            Way::Forward => "forward",
            Way::Reverse => "reverse",
        }
    }
}

/// A mark of the verdict's on the report, in the order that the Python made
/// it.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// `report.unchecked`, the opt-out's reason.
    Unchecked(String),
    /// A finding cleared but for its item, unchecked for its declines.
    Declined {
        device: usize,
        which: Which,
        why: String,
    },
    /// `report.own_figures.add(...)`.
    Own {
        estimate: String,
        estimated: f64,
        figure: f64,
        unit: &'static str,
        why: String,
    },
    /// A device's `floor_ua`.
    Floor { device: usize, floor_ua: f64 },
    /// A finding cleared but for its item and estimates, held to `limit` at
    /// a point of a way's frontier, with its ratio and verdict, or at none.
    Hold {
        device: usize,
        which: Which,
        limit: f64,
        point: Option<(Way, usize, f64, bool)>,
    },
    /// A listed finding's `known` and `at_most`.
    Known {
        device: usize,
        which: Which,
        why: String,
        at_most: f64,
    },
}

/// Each finding of `device`, by its field: its drain's, then, where they
/// are set, its bidirectional and its aging-critical (`of`).
pub fn of(device: &Device) -> Vec<Which> {
    let mut found = vec![Which::Drain];
    if device.bidirectional.is_set() {
        found.push(Which::Bidirectional);
    }
    if device.aging_critical.is_set() {
        found.push(Which::AgingCritical);
    }
    found
}

/// `device`'s finding `which`.
pub fn finding(device: &Device, which: Which) -> &Finding {
    match which {
        Which::Drain => &device.drain,
        Which::Bidirectional => &device.bidirectional,
        Which::AgingCritical => &device.aging_critical,
    }
}

fn finding_mut(device: &mut Device, which: Which) -> &mut Finding {
    match which {
        Which::Drain => device.drain.get_or_insert_default(),
        Which::Bidirectional => device.bidirectional.get_or_insert_default(),
        Which::AgingCritical => device.aging_critical.get_or_insert_default(),
    }
}

/// Each finding of `report`, a device's in `of`'s order, in the devices'
/// order, by its device's index (`findings`).
pub fn findings(report: &Report) -> Vec<(usize, Which)> {
    report
        .devices
        .iter()
        .enumerate()
        .flat_map(|(d, device)| of(device).into_iter().map(move |w| (d, w)))
        .collect()
}

fn place(finding: &Finding) -> String {
    if finding.state.is_empty() {
        return String::new();
    }
    let into = if finding.time_s != 0.0 {
        format!(
            ", {} ns into its period",
            format_general(finding.time_s * 1e9, 4)
        )
    } else {
        String::new()
    };
    format!("; {} at {}{into}", finding.state, finding.condition)
}

/// A finding against its figure, for people (`describe`).
pub fn describe(device: &Device, finding: &Finding) -> String {
    if !finding.unchecked.is_empty() {
        return format!("{}: unchecked: {}", finding.item, finding.unchecked);
    }
    let size = format!(
        "{} {}, {} / {} um, conducting at {} uA",
        device.device_class,
        device.kind,
        format_general(device.width_um, 4),
        format_general(device.length_um, 4),
        format_general(device.floor_ua, 4)
    );
    let both = finding.item.ends_with(BIDIRECTIONAL);
    if finding.current_ua == 0.0 {
        let how = if both { "both ways" } else { "at all" };
        return format!("{}: doesn't conduct {how} ({size})", finding.item);
    }
    let way = if both { " its weaker way" } else { "" };
    format!(
        "{}, {} of {} V: {} V while it conducts {} uA{way} ({size}){}",
        finding.item,
        format_general(finding.ratio, 3),
        format_general(finding.limit, 4),
        format_general(finding.value, 4),
        format_general(finding.current_ua, 4),
        place(finding)
    )
}

/// Of a way's frontier, the last point at `floor_ua` or above, by its
/// index (`_worst`).
fn worst(way: &[Point], floor_ua: f64) -> Option<usize> {
    way.iter().rposition(|point| point.current_ua >= floor_ua)
}

/// `finding` held at `point` to `limit`, as the action held it, keeping
/// its item and its estimates (`_hold`): its ratio and verdict.
fn hold(finding: &mut Finding, point: Option<&Point>, limit: f64) -> Option<(f64, bool)> {
    let kept = Finding {
        item: std::mem::take(&mut finding.item),
        estimates: std::mem::take(&mut finding.estimates),
        limit,
        ..Default::default()
    };
    *finding = kept;
    let point = point?;
    let holds = match signoff_holding::held(&point.volts, limit, &point.beyond_v) {
        Ok(holds) => holds,
        Err(never) => match never {},
    };
    finding.value = point.volts;
    finding.beyond_v = point.beyond_v;
    finding.ratio = holds.ratio;
    finding.over = holds.over;
    finding.current_ua = point.current_ua;
    finding.state = point.state.clone();
    finding.condition = point.condition.clone();
    finding.time_s = point.time_s;
    Some((holds.ratio, holds.over))
}

/// `a / b`, as Python's float division gives it: `DivisionByZero` of a
/// divisor of zero.
fn divide(a: f64, b: f64) -> Result<f64, DivisionByZero> {
    if b == 0.0 {
        Err(DivisionByZero)
    } else {
        Ok(a / b)
    }
}

/// Holds each finding of `report` to `fraction` of its class's most |V_DS|
/// and its device to `per_square` nA a square, from each way's frontier, as
/// the action held them (`_rated`), each mark an event.
fn rated(
    report: &mut Report,
    fraction: f64,
    per_square: f64,
    events: &mut Vec<Event>,
) -> Result<(), DivisionByZero> {
    let estimate_fraction = report.fraction;
    for (d, device) in report.devices.iter_mut().enumerate() {
        device.floor_ua = divide(per_square * 1e-3 * device.width_um, device.length_um)?;
        events.push(Event::Floor {
            device: d,
            floor_ua: device.floor_ua,
        });
        let ways: Vec<(Way, usize, f64)> = [
            (Way::Forward, worst(&device.forward, device.floor_ua)),
            (Way::Reverse, worst(&device.reverse, device.floor_ua)),
        ]
        .into_iter()
        .filter_map(|(way, at)| {
            at.map(|at| {
                let points = if way == Way::Forward {
                    &device.forward
                } else {
                    &device.reverse
                };
                (way, at, points[at].beyond_v)
            })
        })
        .collect();
        for which in of(device) {
            let found = finding(device, which);
            if !found.unchecked.is_empty() {
                continue;
            }
            let most_v = divide(found.limit, estimate_fraction)?;
            let drives = found.item.ends_with(&format!(": {DRAIN}"))
                || found.item.ends_with(&format!(": {AGING_CRITICAL}"));
            let point = if drives && !ways.is_empty() {
                // `max` by beyond_v: the first of the greatest.
                ways.iter()
                    .copied()
                    .reduce(|best, next| if next.2 > best.2 { next } else { best })
            } else if ways.len() == 2 {
                // `min`: the first of the least.
                ways.iter()
                    .copied()
                    .reduce(|best, next| if next.2 < best.2 { next } else { best })
            } else {
                None
            };
            let limit = fraction * most_v;
            let at = point.map(|(way, at, _)| {
                let points = if way == Way::Forward {
                    &device.forward
                } else {
                    &device.reverse
                };
                (way, at, points[at].clone())
            });
            let held = hold(
                finding_mut(device, which),
                at.as_ref().map(|(_, _, p)| p),
                limit,
            );
            events.push(Event::Hold {
                device: d,
                which,
                limit,
                point: at.zip(held).map(|((way, i, _), (r, o))| (way, i, r, o)),
            });
        }
    }
    Ok(())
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

/// `report` as the target takes Ledare's estimates of its figures,
/// `taken`, and what is wrong with what it takes, each problem once
/// (`as_taken`): a decline leaves every finding unchecked; an own figure
/// holds each finding in the estimate's place (`rated`); each mark an
/// event, and `DivisionByZero` where a division raised, after the marks
/// before it.
pub fn as_taken(
    report: &mut Report,
    taken: &Taken,
    events: &mut Vec<Event>,
) -> Result<Vec<String>, DivisionByZero> {
    let mut held: Dict<bool> = Dict::new();
    for e in &report.estimated {
        held.set(&e.estimate, e.held != 0);
    }
    let mut problems = listing::stale(taken, &held, NAME, &report.pdk);
    let declined: Vec<&str> = report
        .estimated
        .iter()
        .filter(|e| taken.declined.contains(&e.estimate))
        .map(|e| e.estimate.as_str())
        .collect();
    if !declined.is_empty() {
        let why = declined
            .iter()
            .map(|name| {
                format!(
                    "the target declines {name}: {}",
                    taken.declined.get(name).expect("declined"),
                )
            })
            .collect::<Vec<_>>()
            .join("; ");
        for (d, which) in findings(report) {
            let found = finding_mut(&mut report.devices[d], which);
            if found.unchecked.is_empty() {
                *found = Finding {
                    item: std::mem::take(&mut found.item),
                    unchecked: why.clone(),
                    ..Default::default()
                };
                events.push(Event::Declined {
                    device: d,
                    which,
                    why: why.clone(),
                });
            }
        }
        return Ok(once(problems));
    }
    let (mut fraction, mut per_square) = (report.fraction, report.na_per_square);
    let mut given = false;
    let estimated: Vec<(String, String)> = report
        .estimated
        .iter()
        .map(|e| (e.estimate.clone(), e.field.clone()))
        .collect();
    for (estimate, field) in estimated {
        let Some(&figure) = taken.figures.get(&estimate).and_then(|own| own.get("")) else {
            continue;
        };
        given = true;
        let (mine, unit) = if field == CURRENT_FIELD {
            (std::mem::replace(&mut per_square, figure), "nA a square")
        } else {
            (std::mem::replace(&mut fraction, figure), "of the most V_DS")
        };
        let why = taken.overridden.get(&estimate).cloned().unwrap_or_default();
        report.own_figures.push(OwnFigure {
            estimate: estimate.clone(),
            estimated: mine,
            figure,
            unit: unit.to_string(),
            why: why.clone(),
            ..Default::default()
        });
        events.push(Event::Own {
            estimate: estimate.clone(),
            estimated: mine,
            figure,
            unit,
            why,
        });
        if is_close(figure, mine, 1e-9) {
            problems.push(format!(
                "the target gives {estimate}'s own figure, {} {unit}, on {}: a block \
                 overrides an estimate with a figure of its own, or takes it",
                format_g(figure),
                report.pdk
            ));
        }
    }
    if given {
        rated(report, fraction, per_square, events)?;
    }
    Ok(once(problems))
}

/// `problems`, each once, in the order first found.
fn once(mut problems: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    problems.retain(|p| seen.insert(p.clone()));
    problems
}

/// What `entry.at_most or 0.0` gives.
fn at_most_or_zero(at_most: Option<f64>) -> f64 {
    match at_most {
        Some(value) if value != 0.0 => value,
        _ => 0.0,
    }
}

/// What fails `report` by what `known` lists, by item (`known_problems`),
/// each listed finding marked with its entry, an event.
pub fn known_problems(report: &mut Report, known: &Known, events: &mut Vec<Event>) -> Vec<String> {
    known_problems_with_notes(
        report,
        known,
        &pool_reading::InheritanceNotes::default(),
        events,
    )
}

/// Like [`known_problems`], given `notes` from `pool_inheritance`.
pub fn known_problems_with_notes(
    report: &mut Report,
    known: &Known,
    notes: &pool_reading::InheritanceNotes,
    events: &mut Vec<Event>,
) -> Vec<String> {
    known_problems_with_section(report, known, notes, events, &|_| {
        Section::GuidelineDeclines
    })
}

/// Like [`known_problems_with_notes`], naming each item's exceptions section
/// via `section` (`Section::listed` against the PDK's `CheckEntry`).
pub fn known_problems_with_section(
    report: &mut Report,
    known: &Known,
    notes: &pool_reading::InheritanceNotes,
    events: &mut Vec<Event>,
    section: &CheckSection<'_>,
) -> Vec<String> {
    let mut problems = Vec::new();
    // The last finding of an item, as a dict of them keeps it.
    let found: HashMap<String, (usize, Which)> = findings(report)
        .into_iter()
        .map(|(d, w)| (finding(&report.devices[d], w).item.clone(), (d, w)))
        .collect();
    for (listed, entry) in sorted(known) {
        let list_name = section(listed).name();
        let Some(&(d, which)) = found.get(listed) else {
            problems.push(format!(
                "{list_name} lists {listed}, which the {NAME} check doesn't measure in {} \
                 on {}: it measures the MOSFETs at their classes' least lengths, an NMOS's \
                 bidirectional too, and a stated one's aging-critical",
                report.cell, report.pdk
            ));
            continue;
        };
        let pin = at_most_or_zero(entry.at_most);
        {
            let marked = finding_mut(&mut report.devices[d], which);
            marked.known = entry.why.clone();
            marked.at_most = pin;
        }
        events.push(Event::Known {
            device: d,
            which,
            why: entry.why.clone(),
            at_most: pin,
        });
        let device = &report.devices[d];
        let it = finding(device, which);
        if !it.unchecked.is_empty() {
            problems.push(format!(
                "{list_name} lists {listed}, which nothing judges: {}: remove it from the \
                 list",
                it.unchecked
            ));
        } else if !it.over {
            if let Some(children) = notes.inherited_items.get(listed) {
                problems.push(format!(
                    "{list_name} lists {listed}, {}",
                    pool_reading::stale_inherited_clause(children)
                ));
            } else {
                problems.push(format!(
                    "{list_name} lists {listed}, which is {} of its figure: remove it from \
                     the list",
                    format_general(it.ratio, 3)
                ));
            }
        } else if entry.at_most.is_none_or(|most| it.ratio > most) {
            let worse = notes
                .worse_than_child
                .get(listed)
                .map(String::as_str)
                .unwrap_or_default();
            let (measured_ratio, accepted_ratio) = pool_reading::ratio_and_pin(it.ratio, pin, 3);
            problems.push(format!(
                "{listed} is {measured_ratio} of its figure, more than the {accepted_ratio} that {list_name} accepts: \
                 {}{worse}",
                describe(device, it)
            ));
        }
    }
    let names: HashSet<&str> = known.iter().map(|(name, _)| name.as_str()).collect();
    for (d, which) in findings(report) {
        let device = &report.devices[d];
        let it = finding(device, which);
        if it.over && !names.contains(it.item.as_str()) {
            let list_name = section(&it.item).name();
            let worse = notes
                .worse_than_child
                .get(&it.item)
                .map(String::as_str)
                .unwrap_or_default();
            problems.push(format!(
                "{} is over its figure, which {list_name} doesn't list on {}: {}{worse}",
                it.item,
                report.pdk,
                describe(device, it)
            ));
        }
    }
    problems
}

/// A report's declarations, as pool_reading reads them.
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

/// Opt-out, report-error, and estimate preflight for [`judge`]: returns
/// `Ok(Some(verdict))` when opt-out, absent devices, or `report.error` decides
/// the check without judging findings; otherwise applies `as_taken` and
/// returns `Ok(None)` together with any estimate problems.
pub fn preflight(
    report: &mut Report,
    target: &str,
    no_check: &str,
    known: &Known,
    taken: &Taken,
    events: &mut Vec<Event>,
) -> Result<Result<Vec<String>, Vec<String>>, DivisionByZero> {
    preflight_with_section(report, target, no_check, known, taken, events, &|_| {
        Section::GuidelineDeclines
    })
}

/// Like [`preflight`], naming each listed item's exceptions section via
/// `section`.
pub fn preflight_with_section(
    report: &mut Report,
    target: &str,
    no_check: &str,
    known: &Known,
    taken: &Taken,
    events: &mut Vec<Event>,
    section: &CheckSection<'_>,
) -> Result<Result<Vec<String>, Vec<String>>, DivisionByZero> {
    let listed: Vec<&str> = sorted(known)
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    let given = OptOut {
        target,
        no_check,
        absent: if report.mosfets != 0 { "" } else { SUBJECT },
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
        events.push(Event::Unchecked(why));
    }
    if let Some(mut verdict) = verdict {
        // Without a MOSFET, nothing rests on an estimate either.
        if report.mosfets == 0 {
            verdict.extend(as_taken(report, taken, events)?);
        }
        return Ok(Err(verdict));
    }
    if !report.error.is_empty() {
        return Ok(Err(vec![report.error.clone()]));
    }
    Ok(Ok(as_taken(report, taken, events)?))
}

/// What fails `report`, which `target`'s action wrote (`judge`), each
/// problem's words, its marks in `events`; `DivisionByZero` where a
/// division raised, after the marks before it.
pub fn judge(
    report: &mut Report,
    target: &str,
    no_check: &str,
    known: &Known,
    taken: &Taken,
    events: &mut Vec<Event>,
) -> Result<Vec<String>, DivisionByZero> {
    match preflight(report, target, no_check, known, taken, events)? {
        Err(verdict) => Ok(verdict),
        Ok(mut problems) => {
            problems.extend(known_problems(report, known, events));
            Ok(problems)
        }
    }
}

/// What `at_most` refuses of a finding, as Python raised it: its class and
/// words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Raised {
    ZeroDivision,
    Overflow,
    NotANumber,
}

impl Raised {
    /// The exception's class and words.
    pub fn python(self) -> (&'static str, &'static str) {
        match self {
            Raised::ZeroDivision => ("ZeroDivisionError", DIVISION_BY_ZERO),
            Raised::Overflow => ("OverflowError", "cannot convert float infinity to integer"),
            Raised::NotANumber => ("ValueError", "cannot convert float NaN to integer"),
        }
    }
}

/// What an entry accepts of `finding`: its ratio and two of its tolerances,
/// as fractions of its figure, rounded up to a hundredth (`at_most`), as
/// `math.ceil(round(x * 100, 6)) / 100` gives it: `round` to six places
/// correctly, as the format "f" writes them, and `ceil`'s int, divided by
/// 100 correctly rounded, as a float divides the float of it exactly.
pub fn at_most(finding: &Finding) -> Result<f64, Raised> {
    if finding.limit == 0.0 {
        return Err(Raised::ZeroDivision);
    }
    let margin = 2.0 * (finding.value - finding.beyond_v) / finding.limit;
    let rounded: f64 = python_format::format_fixed((finding.ratio + margin) * 100.0, 6)
        .parse()
        .expect("a float's digits");
    if rounded.is_nan() {
        return Err(Raised::NotANumber);
    }
    if rounded.is_infinite() {
        return Err(Raised::Overflow);
    }
    // An int has no sign of zero.
    Ok((rounded.ceil() + 0.0) / 100.0)
}

/// What the target would list to accept every finding over its figure that
/// `known` doesn't accept (`to_list`), each item with `at_most`, scoped to
/// `target` where it is given; empty where there is none.
pub fn to_list(report: &Report, known: &Known, target: &str) -> Result<String, Raised> {
    to_list_with_section(report, known, target, &|_| Section::GuidelineDeclines)
}

/// Like [`to_list`], placing each unlisted item into `guideline_decline` or
/// `known_violation` according to `section` (`Section::listed`).
pub fn to_list_with_section(
    report: &Report,
    known: &Known,
    target: &str,
    section: &CheckSection<'_>,
) -> Result<String, Raised> {
    let by: HashMap<&str, &pool_reading::Listed> = known
        .iter()
        .map(|(name, entry)| (name.as_str(), entry))
        .collect();
    let mut new_guidelines: Vec<String> = Vec::new();
    let mut new_rules: Vec<String> = Vec::new();
    let mut update_items: Vec<String> = Vec::new();
    for (d, which) in findings(report) {
        let it = finding(&report.devices[d], which);
        if !it.over {
            continue;
        }
        let line = format!(
            "  item {{ name: {} at_most: {} }}",
            pool_reading::textproto_string(&it.item),
            format_g(at_most(it)?)
        );
        match by.get(it.item.as_str()) {
            None => match section(&it.item) {
                Section::GuidelineDeclines => new_guidelines.push(line),
                Section::KnownViolations => new_rules.push(line),
            },
            Some(entry) if it.ratio > at_most_or_zero(entry.at_most) => {
                update_items.push(format!("{line}  # listed: \"{}\"", entry.why));
            }
            Some(_) => {}
        }
    }
    if new_guidelines.is_empty() && new_rules.is_empty() && update_items.is_empty() {
        return Ok(String::new());
    }
    let mut lines: Vec<String> = Vec::new();
    let emit_block = |lines: &mut Vec<String>, statement: &str, items: &[String]| {
        lines.push(format!("{statement} {{"));
        lines.push(format!(
            "  check: {}",
            pool_reading::textproto_string(CHECK)
        ));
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
    if !new_guidelines.is_empty() || !new_rules.is_empty() {
        lines.push(format!(
            "To accept them on {}, in the target's exceptions file:",
            report.pdk
        ));
        if !new_guidelines.is_empty() {
            emit_block(
                &mut lines,
                Section::GuidelineDeclines.statement(),
                &new_guidelines,
            );
        }
        if !new_rules.is_empty() {
            emit_block(&mut lines, Section::KnownViolations.statement(), &new_rules);
        }
    }
    if !update_items.is_empty() {
        lines.push(format!(
            "To update existing items for {CHECK} on {}:",
            report.pdk
        ));
        lines.extend(update_items);
    }
    Ok(lines.join("\n"))
}

/// The fraction of the most |V_DS| and the current a square that hold
/// `report`'s findings: the target's own where its test recorded them,
/// else the estimates' (`applied`).
pub fn applied(report: &Report) -> (f64, f64) {
    let (mut fraction, mut per_square) = (report.fraction, report.na_per_square);
    // The last of an estimate's, as a dict of them keeps it.
    let own: HashMap<&str, f64> = report
        .own_figures
        .iter()
        .map(|f| (f.estimate.as_str(), f.figure))
        .collect();
    for e in &report.estimated {
        if let Some(&figure) = own.get(e.estimate.as_str()) {
            if e.field == CURRENT_FIELD {
                per_square = figure;
            } else {
                fraction = figure;
            }
        }
    }
    (fraction, per_square)
}

/// What `report` says, for people (`summary`).
pub fn summary(report: &Report) -> String {
    let head = format!("Hot carriers of {} on {}", report.cell, report.pdk);
    if !report.unchecked.is_empty() {
        return format!("{head}: unchecked: {}", report.unchecked);
    }
    if !report.error.is_empty() {
        return format!("{head}: not measured: {}", report.error);
    }
    let source = if report.guideline {
        format!("{}, a guideline", report.source)
    } else {
        report.source.clone()
    };
    let mut lines = vec![format!("{head}, held to {source}")];
    if report.mosfets == 0 {
        lines.push("  No MOSFET".to_string());
        return lines.join("\n");
    }
    let own: HashMap<&str, &OwnFigure> = report
        .own_figures
        .iter()
        .map(|f| (f.estimate.as_str(), f))
        .collect();
    let (fraction, per_square) = applied(report);
    if fraction != 0.0 {
        lines.push(format!(
            "  A least-length MOSFET is stressed where it conducts at a |V_DS| above {} of its \
             class's most",
            format_g(fraction)
        ));
    }
    if per_square != 0.0 {
        lines.push(format!(
            "  It conducts at {} nA a square of its channel or more, in the direction of its V_DS",
            format_g(per_square)
        ));
    }
    for e in &report.estimated {
        match own.get(e.estimate.as_str()) {
            Some(figure) => lines.push(format!(
                "  against the block's own figure, {} {}, in place of {}, {} {} ({}: {}): {}",
                format_g(figure.figure),
                figure.unit,
                pool_reading::estimate_firmness(&e.firmness),
                format_g(figure.estimated),
                figure.unit,
                e.basis,
                e.source,
                figure.why
            )),
            None => lines.push(format!(
                "  against {} ({}: {}), as {}",
                pool_reading::estimate_firmness(&e.firmness),
                e.basis,
                e.source,
                e.missing
            )),
        }
    }
    // `", ".join(names) or "none"`: of no name, or of names that join to
    // nothing, as one empty name does.
    let none = |names: &[String]| {
        let joined = names.join(", ");
        if joined.is_empty() {
            "none".to_string()
        } else {
            joined
        }
    };
    let conditions = if report.conditions.is_empty() {
        String::new()
    } else {
        format!(", at {}", report.conditions)
    };
    lines.push(format!(
        "  At the DC states {} and over the activities {}{conditions}",
        none(&report.states),
        none(&report.activities)
    ));
    lines.push(if report.aging_critical.is_empty() {
        "  No device stated aging-critical".to_string()
    } else {
        format!(
            "  Stated aging-critical: {}",
            report.aging_critical.join(", ")
        )
    });
    lines.push(format!(
        "  {} of {} MOSFETs at their classes' least lengths, {} longer{}",
        report.devices.len(),
        report.mosfets,
        report.longer,
        if report.devices.is_empty() { "" } else { ":" }
    ));
    for device in &report.devices {
        for which in of(device) {
            lines.push(format!("    {}", describe(device, finding(device, which))));
        }
    }
    let over: Vec<&Finding> = findings(report)
        .into_iter()
        .map(|(d, w)| finding(&report.devices[d], w))
        .filter(|f| f.over)
        .collect();
    lines.push(format!(
        "  {} finding{} over a figure",
        over.len(),
        if over.len() == 1 { "" } else { "s" }
    ));
    for f in over {
        let accepted = if f.known.is_empty() {
            String::new()
        } else {
            format!("; known, at most {}: {}", format_g(f.at_most), f.known)
        };
        lines.push(format!("    {}{accepted}", f.item));
    }
    lines.join("\n")
}

#[cfg(test)]
#[path = "hot_carriers_reading_tests.rs"]
mod tests;
