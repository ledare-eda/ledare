// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The line of the hot carrier check, a guideline, as table.py writes it
//! (`hot_carriers_line`, `_aging_critical`): each MOSFET at its class's
//! least length that conducts at a |V_DS| above a fraction of its class's
//! most, each NMOS at it that does so each way, and each that the block
//! states aging-critical, at the DC states and over the activities,
//! against Ledare's estimates of the figures, which the report names, by
//! the hot carrier test's verdict (`hot_carriers_reading::judge`), which
//! marks its `&mut` report as hot_carriers_reading.py replays its marks on
//! its message, so that the line reads the report as the Python's did.
//!
//! Its items are each device's findings, in the devices' order, a device's
//! in `hot_carriers_reading::of`'s: its |V_DS|, then of an NMOS its
//! bidirectional, then of a stated one its aging-critical (`Item.role` the
//! finding's name after its device), each at its device.

use std::collections::HashMap;

use estimated_figure_rust_proto::ledare::EstimatedFigure;
use hot_carriers_reading::{
    AGING_CRITICAL, BIDIRECTIONAL, CURRENT_FIELD, DIVISION_BY_ZERO, DRAIN, Which, applied, finding,
    findings, known_problems_with_section, preflight_with_section,
};
use hot_carriers_report_rust_proto::ledare::{HotCarrierFinding, HotCarriersReport as Report};
use pool_inheritance::{
    InheritedHotCarrier, PoolInheritanceInputs, PoolOutcome, inherit_hot_carriers,
};
use pool_reading::first_upper;
use python_format::format_g;
use signoff_table_rust_proto::ledare::signoff::table::{
    Bound, CheckedBy, Family, Figure, Item, Line, Place, Rating, Sentence, held_estimate,
    sentence::Of as Says,
};

use crate::accepts::{INHERITED, KNOWN_VIOLATION, absent, listing, opted_out};
use crate::arguments::Block;
use crate::estimates::{declined, estimate, given, held, rests_on, taken};
use crate::inputs::Listed;
use crate::pool_shared::{
    Shape, acceptance_problems, alike, by_is, checked_by, device, estimate_problems,
    inherited_sentences, known, rated, rating_of, shape, unpurposed,
};
use crate::words::{and, code, fails, hooks, line, note, qualified, single, title};
use crate::worst::{Of, at_worst, worst};

#[cfg(test)]
#[path = "hot_carriers_tests.rs"]
mod tests;

/// The check's key.
const CHECK: &str = hot_carriers_reading::CHECK;

/// The reader of the estimates that the check holds, by its
/// `--estimate-reader` (`hot_carriers_estimates_listing`).
const READER: &str = "hot_carriers";

/// The unit of a finding's |V_DS| and its figure.
const UNIT: &str = "V";

/// The fraction of a class's most |V_DS| that holds every finding, as the
/// worst's words write its unit: "0.5 of its class's most V_DS".
pub const FRACTION_UNIT: &str = "of its class's most V_DS";

/// The fraction's unit as the structure keeps it (`Worst.unit`), the one
/// that the estimate of it states (ledare/listing.bzl's, `HeldEstimate.unit`)
/// and the block gives its own figure in (`own_figure`): a fraction, not the
/// items' volts, each item's limit being that fraction of its class's most
/// |V_DS|.
const FRACTION: &str = "of the most V_DS";

/// What the check measured, as "What checked it" says it.
const MEASURED: &str = "each MOSFET at its class's least length";

/// What a finding is of the check (`Item.role`), its name after its device,
/// as its item names it.
fn role(which: Which) -> &'static str {
    match which {
        Which::Drain => DRAIN,
        Which::Bidirectional => BIDIRECTIONAL,
        Which::AgingCritical => AGING_CRITICAL,
    }
}

/// The unit of the figure of what an estimate holds (`HeldEstimate.unit`):
/// the current's, "nA a square", or the fraction's, "of the most V_DS";
/// None of what no estimate of the check holds.
fn held_unit(holds: &str) -> Option<&'static str> {
    match holds {
        "the current" => Some("nA a square"),
        "the fraction" => Some(FRACTION),
        _ => None,
    }
}

/// What an estimate holds of the line, by the field of the answer that it
/// fills (`held`): the current, or the fraction.
fn holds(found: &EstimatedFigure) -> &'static str {
    if found.field == CURRENT_FIELD {
        "the current"
    } else {
        "the fraction"
    }
}

/// An estimate's own figure, in the unit in which a block gives its own,
/// before the test holds the findings to the block's (`own`).
fn own_figure(report: &Report, found: &EstimatedFigure) -> (f64, &'static str) {
    if found.field == CURRENT_FIELD {
        (report.na_per_square, "nA a square")
    } else {
        (report.fraction, FRACTION)
    }
}

/// The worst's figure, the fraction of its class's most |V_DS| that holds
/// every finding, as the line names it: "its figure, 0.5 of its class's
/// most V_DS".
fn of_fraction(fraction: f64) -> Of {
    Of::figure(
        format!("its figure, {} {FRACTION_UNIT}", format_g(fraction)),
        fraction,
        FRACTION,
    )
}

fn which_tag(which: Which) -> u8 {
    match which {
        Which::Drain => 0,
        Which::Bidirectional => 1,
        Which::AgingCritical => 2,
    }
}

/// Each item of the line: each finding of each device, as the test marked
/// it, with what the block lists of it by its name, or marked `INHERITED`
/// where a verified direct child's sign-off holds the same finding no better.
fn items(report: &Report, listed: &Listed, inherited: &[InheritedHotCarrier]) -> Vec<Item> {
    let entries = listed.entries(CHECK);
    let inh_map: HashMap<(usize, u8), &InheritedHotCarrier> = inherited
        .iter()
        .map(|inh| ((inh.device, which_tag(inh.which)), inh))
        .collect();
    findings(report)
        .into_iter()
        .map(|(d, which)| {
            let of = &report.devices[d];
            let f: &HotCarrierFinding = finding(of, which);
            if let Some(inh) = inh_map.get(&(d, which_tag(which))) {
                Item {
                    item: f.item.clone(),
                    role: role(which).to_string(),
                    held: f.unchecked.is_empty(),
                    value: f.value,
                    limit: f.limit,
                    ratio: f.ratio,
                    unit: UNIT.to_string(),
                    over: f.over,
                    state: f.state.clone(),
                    condition: f.condition.clone(),
                    time_s: (f.time_s != 0.0).then_some(f.time_s),
                    accepted: String::new(),
                    accepted_by: INHERITED.to_string(),
                    at_most: None,
                    unchecked: f.unchecked.clone(),
                    places: vec![Place {
                        devices: vec![of.device.clone()],
                        cell: inh.instance.clone(),
                        child: inh.child.clone(),
                        ..Place::default()
                    }],
                    ..Item::default()
                }
            } else {
                let entry = entries.get(&f.item);
                Item {
                    item: f.item.clone(),
                    role: role(which).to_string(),
                    held: f.unchecked.is_empty(),
                    value: f.value,
                    limit: f.limit,
                    ratio: f.ratio,
                    unit: UNIT.to_string(),
                    over: f.over,
                    state: f.state.clone(),
                    condition: f.condition.clone(),
                    // As the report's words give it: none where it is nought.
                    time_s: (f.time_s != 0.0).then_some(f.time_s),
                    accepted: entry.map(|e| e.why.clone()).unwrap_or_default(),
                    accepted_by: entry.map_or(String::new(), |_| KNOWN_VIOLATION.to_string()),
                    at_most: entry.and_then(|e| e.at_most),
                    unchecked: f.unchecked.clone(),
                    places: device(&of.device),
                    ..Item::default()
                }
            }
        })
        .collect()
}

/// The devices that the block states aging-critical, and those of them
/// longer than their classes' least, which the check doesn't hold, named
/// apart, as no finding of them shows that they went unmeasured; or that
/// it states none (`_aging_critical`).
pub fn aging_critical(report: &Report) -> Sentence {
    if report.aging_critical.is_empty() {
        return note("No device stated aging-critical");
    }
    let stated: Vec<String> = report.aging_critical.iter().map(|i| code(i)).collect();
    let text = format!("Stated aging-critical: {}", and(&stated));
    let longer: Vec<String> = report
        .aging_critical
        .iter()
        .filter(|item| !report.devices.iter().any(|d| d.device == **item))
        .map(|item| code(item))
        .collect();
    if longer.is_empty() {
        return note(text);
    }
    let (verb, whose) = if longer.len() == 1 {
        ("is", "its class's")
    } else {
        ("are", "their classes'")
    };
    note(format!(
        "{text}; {} {verb} longer than {whose} least, which the check doesn't hold",
        and(&longer)
    ))
}

/// The hot carrier check's line (`hot_carriers_line`), a guideline: each
/// MOSFET at its class's least length that conducts at a |V_DS| above a
/// fraction of its class's most, each NMOS at it that does so each way,
/// and each that the block states aging-critical, against Ledare's
/// estimates of the figures, which the report names, so that what checked
/// the block is the estimates, and the block's decline or its own figure is
/// as its test takes it: declined, the line is Unchecked. It names the
/// devices that the block states, or says that it states none. Refused
/// where table.py raises, in Python's words and its order: a division by
/// nought as the test holds the block's own figure, the block's own figure
/// without a figure or a reason (`given`), the title, an item's place in
/// the natural order and a ratio (`worst`), and what the block lists.
pub fn hot_carriers_line(report: &Report, block: &Block, listed: &Listed) -> Result<Line, String> {
    hot_carriers_line_with_inheritance(report, block, listed, &PoolInheritanceInputs::default())
}

/// Like [`hot_carriers_line`], applying verified direct-child inheritance via
/// the shared `pool_inheritance::inherit_hot_carriers` comparison.
pub fn hot_carriers_line_with_inheritance(
    report: &Report,
    block: &Block,
    listed: &Listed,
    inheritance: &PoolInheritanceInputs<'_, Report>,
) -> Result<Line, String> {
    hot_carriers_line_with_section(report, block, listed, inheritance, &|_| {
        pool_reading::Section::GuidelineDeclines
    })
}

/// Like [`hot_carriers_line_with_inheritance`], naming each item's exceptions
/// section via `section` (`Section::listed` against `PdkList`).
pub fn hot_carriers_line_with_section(
    report: &Report,
    block: &Block,
    listed: &Listed,
    inheritance: &PoolInheritanceInputs<'_, Report>,
    section: &pool_reading::CheckSection<'_>,
) -> Result<Line, String> {
    let name = title(CHECK)?;
    let taken = taken(listed, block, READER, &report.pdk, "");
    let estimated = report.estimated.clone();
    // Each estimate's own figure, the last of its name, before the test
    // holds the findings to the block's.
    let mut own: HashMap<&str, (f64, &'static str)> = HashMap::new();
    for found in &estimated {
        own.insert(&found.estimate, own_figure(report, found));
    }
    let original = report;
    let mut report = report.clone();
    let entries = known(listed, CHECK);
    let mut events = Vec::new();
    let (problems, outcome) = match preflight_with_section(
        &mut report,
        &block.label,
        listed.why_unchecked(CHECK),
        &entries,
        &taken,
        &mut events,
        section,
    )
    .map_err(|_| DIVISION_BY_ZERO.to_string())?
    {
        Err(verdict) => (verdict, PoolOutcome::default()),
        Ok(mut problems) => {
            let mut out = inherit_hot_carriers(&report, inheritance);
            let notes = out.notes();
            problems.extend(known_problems_with_section(
                &mut out.residual,
                &entries,
                &notes,
                &mut events,
                section,
            ));
            (problems, out)
        }
    };
    let mut by = String::new();
    let mut checked = CheckedBy::default();
    let mut given_sentences: Vec<Sentence> = Vec::new();
    if !report.source.is_empty() && report.unchecked.is_empty() && report.error.is_empty() {
        let (source, structure) = qualified(&report.source, report.guideline);
        by = source;
        checked.sources = vec![structure];
        if !estimated.is_empty() {
            let mut words = Vec::new();
            for found in &estimated {
                let mut said = estimate(found);
                if taken.overridden.contains(&found.estimate) && found.held != 0 {
                    said = format!("the block's own figure, in place of {said}");
                    let (figure, unit) = own[found.estimate.as_str()];
                    given_sentences.push(given(found, &taken, &[("", figure)], unit)?);
                }
                words.push(said);
            }
            by = first_upper(&words.join("; "));
        }
        if !report.conditions.is_empty() {
            let at = hooks(&report.states, &report.activities, &mut checked);
            by += &format!(": {MEASURED}, at {at}, at {}", report.conditions);
            checked.measured = MEASURED.to_string();
            checked.conditions = report.conditions.clone();
        }
    }
    let found = items(&report, listed, &outcome.inherited);
    let inh_sentences = inherited_sentences(block, &outcome.inherited_children);
    let measured: Vec<&Item> = found.iter().filter(|i| i.held).collect();
    // Every estimate holds every finding, so each rests on what falls
    // short.
    let any_over = measured.iter().any(|i| i.over);
    let short: Vec<&str> = if any_over {
        estimated.iter().map(|e| e.estimate.as_str()).collect()
    } else {
        Vec::new()
    };
    checked.estimates = estimated
        .iter()
        .map(|found| {
            let mut kept = held(found, holds(found), &taken);
            // Ledare's figure of what the estimate holds, by its own field,
            // where the words take the last of its name's (`own`).
            let (figure, unit) = own_figure(original, found);
            kept.ledares = vec![Figure {
                value: figure,
                ..Figure::default()
            }];
            kept.unit = unit.to_string();
            kept.short = short.contains(&found.estimate.as_str());
            kept
        })
        .collect();
    let held_pairs: Vec<(&str, &EstimatedFigure)> =
        estimated.iter().map(|f| (holds(f), f)).collect();
    let made = |line: Line, rating: Option<Rating>| {
        let (resting, rests) = match rating {
            Some(rating) => rests_on(&held_pairs, &taken, rating, &short),
            None => (String::new(), Vec::new()),
        };
        Line {
            family: Family::HOT_CARRIERS.into(),
            key: CHECK.to_string(),
            bound: Bound::RATIO.into(),
            resting,
            rests_on: rests,
            checked_by: if line.checked_by.is_set() {
                line.checked_by.clone()
            } else {
                checked.clone().into()
            },
            items: found.clone(),
            ..line
        }
    };
    if !problems.is_empty() {
        let built = if inh_sentences.is_empty() {
            single(&name, &by, fails(&problems), Rating::NOT_OK)
        } else {
            let mut parts = vec![fails(&problems)];
            parts.extend(inh_sentences);
            line(&name, &by, parts, Rating::NOT_OK)
        };
        return Ok(made(built, Some(Rating::NOT_OK)));
    }
    if !report.unchecked.is_empty() {
        return Ok(made(
            opted_out(&name, CHECK, listed, &report.unchecked),
            None,
        ));
    }
    if report.mosfets == 0 {
        return Ok(made(
            absent(&name, "Circuit inventory: no MOSFET", "No MOSFET"),
            None,
        ));
    }
    if let Some(found) = estimated
        .iter()
        .find(|e| taken.declined.contains(&e.estimate))
    {
        let line = single(&name, &by, declined(found, &taken)?, Rating::UNCHECKED);
        return Ok(made(line, None));
    }
    let mut parts: Vec<Sentence> = Vec::new();
    let ratios: Vec<(&str, f64, bool)> = measured
        .iter()
        .map(|i| (i.item.as_str(), i.ratio, i.over))
        .collect();
    if let Some(at) = worst(&ratios)? {
        parts.push(at_worst(&at, &of_fraction(applied(&report).0)));
    } else {
        parts.push(note(format!(
            "No MOSFET at its class's least length: {} longer",
            report.longer
        )));
    }
    parts.push(aging_critical(&report));
    parts.extend(listing(CHECK, listed, &HashMap::new(), false)?);
    parts.extend(inh_sentences);
    parts.extend(given_sentences);
    // Rated on what the figures hold; where no MOSFET is at its least
    // length, OK, as nothing is at risk.
    let rating = if any_over { Rating::NOT_OK } else { Rating::OK };
    Ok(made(line(&name, &by, parts, rating), Some(rating)))
}

/// The fraction that a line's estimates give its worst's figure, as the
/// test applies them (`applied`): Ledare's, then the block's own of each
/// estimate of the fraction that the block overrides, the last one's; None
/// where no estimate holds the fraction, whose figure only the words give.
fn fraction_of(by: &CheckedBy) -> Option<f64> {
    let mut fraction = None;
    for held in by.estimates.iter().filter(|h| h.holds == "the fraction") {
        if fraction.is_none() {
            fraction = held.ledares.first().map(|f| f.value);
        }
        if held.taken.as_known() == Some(held_estimate::Taken::OVERRIDDEN)
            && let Some(own) = held.blocks.iter().find(|f| f.name.is_empty())
        {
            fraction = Some(own.value);
        }
    }
    fraction
}

/// What is inconsistent in a hot carrier line, beside what every line
/// holds (gate.rs, `consistent`), of what its words or its other structure
/// decide:
///
/// - each item: a finding of a device's, at the device alone, its role one
///   of the three, held where the test judges it (no reason why it
///   doesn't), in volts, no least;
/// - its worst, derived again from its held items, of the fraction that
///   holds every finding, which its estimates give, as
///   `hot_carriers_line` derives it from the findings, words and
///   structure; none but on a line of what it measured;
/// - each acceptance's items, reasons and bounds (`acceptance_problems`);
/// - its rating, by its kind of line or by whether a held item is over;
/// - each estimate: held to the line's every finding, so short where any
///   held item is over, of a Not OK line; its unit what it holds', its
///   taking a known one, with what it admits; each clause of what its rating
///   rests on, and each note, of a declined or a given estimate, its
///   estimate's (`estimate_problems`);
/// - what checked it: its source, or its estimates' words in their order,
///   matched clause by clause, the block's own figure in place of one that
///   the block overrides, then what it
///   measured at the DC states and activities read, at its conditions,
///   where it says so; or the count that found nothing at risk; then at
///   most a guideline's purposes.
///
/// What only the report decides (a finding's value, figure, ratio,
/// verdict, state, condition and time, a device's longer count and the
/// devices that it states aging-critical) its tests hold instead.
pub fn problems(line: &Line) -> Vec<String> {
    let mut found = Vec::new();
    let mut say = |problem: &str| found.push(problem.to_string());
    let shape = shape(line);
    let by = checked_by(line);
    for item in &line.items {
        let placed = match item.places.as_slice() {
            [place] if item.accepted_by == INHERITED => {
                place.devices.len() == 1
                    && place.nets.is_empty()
                    && place.layer.is_empty()
                    && !place.cell.is_empty()
                    && !place.child.is_empty()
                    && place.role.is_empty()
                    && place.drawing.is_empty()
                    && place.x_um.is_none()
                    && place.y_um.is_none()
                    && place.box_nm.is_unset()
            }
            [place] => place.devices.len() == 1 && device(&place.devices[0]) == item.places,
            _ => false,
        };
        let fine = [DRAIN, BIDIRECTIONAL, AGING_CRITICAL].contains(&item.role.as_str())
            && item.quantity.is_empty()
            && item.held == item.unchecked.is_empty()
            && item.unit == UNIT
            && !item.least
            // Both estimates hold every finding, which `checked_by` names.
            && item.estimate.is_empty()
            && placed;
        if !fine {
            say("an item isn't a device's finding as the report gives it");
        }
    }
    let held: Vec<&Item> = line.items.iter().filter(|i| i.held).collect();
    let ratios: Vec<(&str, f64, bool)> = held
        .iter()
        .map(|i| (i.item.as_str(), i.ratio, i.over))
        .collect();
    let said = line
        .sentences
        .iter()
        .find(|s| matches!(s.of, Some(Says::Worst(_))));
    // The worst's figure is the fraction that the estimates give, or, where
    // none holds it, the one that its words say, the report's own.
    let figure = fraction_of(&by).or(match said.and_then(|s| s.of.as_ref()) {
        Some(Says::Worst(said)) => Some(said.figure),
        _ => None,
    });
    let derived = match shape {
        Shape::Measured => worst(&ratios)
            .map(|at| at.map(|at| at_worst(&at, &of_fraction(figure.unwrap_or(f64::NAN))))),
        _ => Ok(None),
    };
    match derived {
        Ok(at) if alike(at.as_ref(), said) => {}
        Ok(_) => say("its worst isn't its items'"),
        Err(_) => say("its items' worst is refused"),
    }
    let all: Vec<&Item> = line.items.iter().collect();
    acceptance_problems(line, &all, &mut say);
    let any_over = held.iter().any(|i| i.over);
    let expected = rating_of(line, shape).unwrap_or(if any_over {
        rated(line, Rating::NOT_OK)
    } else {
        Rating::OK
    });
    if !crate::pool_shared::rating_matches(line, expected) {
        say("its rating isn't its items'");
    }
    for estimate in &by.estimates {
        if estimate.short != any_over {
            say("an estimate's shortfall isn't its items'");
        }
    }
    estimate_problems(line, &held_unit, &mut say);
    // What checked it: a source, or each estimate's words, where it says
    // what it measured or names a source.
    let tail = if by.measured.is_empty() {
        String::new()
    } else {
        let mut ignored = CheckedBy::default();
        format!(
            ": {}, at {}, at {}",
            by.measured,
            hooks(&by.states, &by.activities, &mut ignored),
            by.conditions
        )
    };
    let head = unpurposed(line);
    let head = head
        .as_deref()
        .and_then(|by| by.strip_suffix(tail.as_str()));
    let said = match (shape, by.sources.as_slice(), head) {
        (Shape::Absent, _, _) => by_is(line, &by.inventory),
        (_, [], _) => by_is(line, ""),
        (_, [source], Some(head)) if by.estimates.is_empty() => {
            head == qualified(&source.words, source.guideline).0
        }
        // Each estimate's words in turn, the block's own figure's where the
        // block overrides it (which a held count of none leaves Ledare's),
        // matched clause by clause, the first's first character
        // upper-cased, as poly.rs matches them.
        (_, [_], Some(head)) => {
            let mut rest = head;
            let mut alike = true;
            for (at, held) in by.estimates.iter().enumerate() {
                let (figure, _) = crate::estimates::figure_of(held);
                let words = estimate(&figure);
                let mut forms = vec![words.clone()];
                if held.taken.as_known() == Some(held_estimate::Taken::OVERRIDDEN) {
                    forms.insert(0, format!("the block's own figure, in place of {words}"));
                }
                let found = forms.iter().find_map(|form| {
                    let form = if at == 0 {
                        first_upper(form)
                    } else {
                        format!("; {form}")
                    };
                    rest.strip_prefix(form.as_str())
                });
                match found {
                    Some(after) => rest = after,
                    None => {
                        alike = false;
                        break;
                    }
                }
            }
            alike && rest.is_empty()
        }
        (_, [_], None) => false,
        _ => {
            say("it names more than one source");
            true
        }
    };
    if !said {
        say("what checked it isn't its structure's");
    }
    found
}
