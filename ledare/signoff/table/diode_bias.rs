//! The line of the diode bias check, a rule, as table.py writes it
//! (`diode_bias_line`): each diode's forward bias at the DC states and over
//! the activities, against the voltage check's figure of its junction, the
//! PDK's or, where it gives none, Ledare's estimate, which the report
//! names, as the block takes it, by the diode bias test's verdict
//! (`diode_bias_reading::judge`, which holds the diodes to the block's own
//! figures on its `&mut` report, and `apply_marks`, which makes the rest of
//! its marks, as diode_bias_reading.py makes them on its message).
//!
//! Its items are each diode, in the report's order, at the diode, its
//! junction its detail.

use std::collections::{HashMap, HashSet};

use diode_bias_reading::{Taken as DiodeTaken, apply_marks, judge};
use diode_bias_report_rust_proto::ledare::DiodeBiasReport as Report;
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use listing::Bytes;
use python_format::format_g;
use signoff_table_rust_proto::ledare::signoff::table::{
    CheckedBy, Family, Figure, Item, LeftOut, Line, Rating, Sentence, held_estimate,
    left_out::Whose, sentence::Of as Says,
};

use crate::accepts::{absent, opted_out};
use crate::arguments::Block;
use crate::estimates::{estimate, given, held, rests_on, taken};
use crate::inputs::Listed;
use crate::pool_shared::{
    Shape, acceptance_problems, alike, by_is, checked_by, device, estimate_problems, known,
    limits_at, rated, rating_of, report_left_out, shape, text, texts, unchecked_groups,
};
use crate::words::{code, fails, hooks, line, qualified, sentence, single, title};
use crate::worst::{Of, at_worst, worst};

#[cfg(test)]
#[path = "diode_bias_tests.rs"]
mod tests;

/// The check's key.
const CHECK: &str = diode_bias_reading::CHECK;

/// The reader of the estimates that the check holds, the voltage check's,
/// whose figures it holds, by its `--estimate-reader`
/// (`voltages_estimates_listing`).
const READER: &str = "voltages";

/// The unit of a diode's forward bias and its figure.
const UNIT: &str = "V";

/// What the check measured, as "What checked it" says it.
const MEASURED: &str = "each diode's anode at most its junction's forward bias above its cathode";

/// What the block takes of the estimates, as the test takes it
/// (diode_bias_reading.py's `_taken`): those that it declines, and its own
/// figures.
fn diode_taken(taken: &listing::Taken) -> DiodeTaken {
    DiodeTaken {
        declined: taken
            .declined
            .items
            .iter()
            .map(|(name, _)| name.clone())
            .collect::<HashSet<Bytes>>(),
        figures: taken.figures.clone(),
    }
}

/// Each item of the line: each diode, as the test held it.
fn items(report: &Report) -> Vec<Item> {
    report
        .findings
        .iter()
        .map(|f| Item {
            item: f.item.clone(),
            held: f.unchecked.is_empty(),
            value: f.volts,
            limit: f.limit_v,
            ratio: f.ratio,
            unit: UNIT.to_string(),
            over: f.over,
            state: f.state.clone(),
            condition: f.condition.clone(),
            time_s: f.time_s,
            estimate: f.estimate.clone(),
            unchecked: f.unchecked.clone(),
            places: device(&f.item),
            detail: f.junction.clone(),
            ..Item::default()
        })
        .collect()
}

/// The figure of the worst, `limits`, those of the items at it, each once:
/// "0.3 V" of one, else "their figures".
fn figure_of(limits: &[f64]) -> Of {
    match limits {
        [one] => Of::figure(format!("{} {UNIT}", format_g(*one)), *one, UNIT),
        _ => Of::words("their figures"),
    }
}

/// What "What checked it" says of the figures: their source, of their
/// kind, or the last estimate's words, the block's own figure in place of
/// it where the block overrides it.
fn figures_words(
    figures_source: &str,
    kind: &str,
    last: Option<(&EstimatedFigure, bool)>,
) -> String {
    match last {
        None => format!("{figures_source} ({kind})"),
        Some((found, false)) => estimate(found),
        Some((found, true)) => format!("the block's own figure, in place of {}", estimate(found)),
    }
}

/// The diode bias check's line (`diode_bias_line`), a rule: each diode's
/// forward bias at the DC states and over the activities, against the
/// voltage check's figure of its junction, the PDK's or, where it gives
/// none, Ledare's estimate, which the report names, as the block takes it:
/// rated against the estimate where the line is OK or a diode that it holds
/// falls short. A diode over its figure fails it, and a decline of the
/// estimate, as no block accepts either. A block without a diode is OK, as
/// nothing is at risk. Refused where table.py raises, in Python's words and
/// its order: a mark that the message refuses, the block's own figure
/// without a figure or a reason (`given`), the title, and an item's place
/// in the natural order and a ratio (`worst`).
pub fn diode_bias_line(report: &Report, block: &Block, listed: &Listed) -> Result<Line, String> {
    let name = title(CHECK)?;
    // Each estimate's own figure of a junction, the last of each, before
    // the test holds the diodes to the block's.
    let mut estimated: Vec<((String, String), f64)> = Vec::new();
    for f in report
        .findings
        .iter()
        .filter(|f| !f.estimate.is_empty() && f.unchecked.is_empty())
    {
        let key = (f.estimate.clone(), f.junction.clone());
        match estimated.iter_mut().find(|(known, _)| *known == key) {
            Some((_, limit)) => *limit = f.limit_v,
            None => estimated.push((key, f.limit_v)),
        }
    }
    estimated.sort_by(|a, b| a.0.cmp(&b.0));
    let taken = taken(listed, block, READER, &report.pdk, "");
    let mut report = report.clone();
    let (problems, marks) = judge(
        &mut report,
        block.label.as_bytes(),
        listed.why_unchecked(CHECK).as_bytes(),
        &known(listed, CHECK),
        &diode_taken(&taken),
    );
    apply_marks(&mut report, &marks).map_err(|raised| text(&raised.python().1))?;
    let mut by = String::new();
    let mut checked = CheckedBy::default();
    let mut given_sentences: Vec<Sentence> = Vec::new();
    let mut held_estimates: Vec<&EstimatedFigure> = Vec::new();
    if !report.source.is_empty() && report.unchecked.is_empty() && report.error.is_empty() {
        // What a kind of the voltage check's figures is, for people
        // (voltages_reading.py's `KINDS`).
        let kind = voltages_reading::kind(report.kind.to_i32());
        let mut last = None;
        for e in &report.estimated {
            held_estimates.push(e);
            let overridden = taken.overridden.contains(e.estimate.as_bytes());
            if overridden {
                let figures = taken.figures.get(e.estimate.as_bytes());
                let own: Vec<(&str, f64)> = estimated
                    .iter()
                    .filter(|((of, junction), _)| {
                        *of == e.estimate
                            && figures.is_some_and(|given| given.contains(junction.as_bytes()))
                    })
                    .map(|((_, junction), limit)| (junction.as_str(), *limit))
                    .collect();
                given_sentences.push(given(e, &taken, &own, UNIT)?);
            }
            last = Some((e, overridden));
        }
        let figures = figures_words(&report.figures_source, kind, last);
        let (source, structure) = qualified(&report.source, report.guideline);
        by = format!(
            "{source}: {MEASURED}, by {figures}, which no block may exceed ({})",
            code(&report.rule)
        );
        checked.sources = vec![structure, qualified(&report.figures_source, false).1];
        checked.kind = kind.to_string();
        checked.measured = MEASURED.to_string();
        if report.diodes != 0 && !report.conditions.is_empty() {
            let at = hooks(&report.states, &report.activities, &mut checked);
            by += &format!("; at {at}, at {}", report.conditions);
            checked.conditions = report.conditions.clone();
        }
    }
    let short: Vec<&str> = {
        let mut short: Vec<&str> = Vec::new();
        for f in report
            .findings
            .iter()
            .filter(|f| !f.estimate.is_empty() && f.over)
        {
            if !short.contains(&f.estimate.as_str()) {
                short.push(&f.estimate);
            }
        }
        short
    };
    let held_estimates: Vec<EstimatedFigure> = held_estimates.into_iter().cloned().collect();
    checked.estimates = held_estimates
        .iter()
        .map(|found| {
            let mut kept = held(found, "", &taken);
            kept.ledares = estimated
                .iter()
                .filter(|((of, _), _)| *of == found.estimate)
                .map(|((_, junction), limit)| Figure {
                    name: junction.clone(),
                    value: *limit,
                    ..Figure::default()
                })
                .collect();
            kept.unit = UNIT.to_string();
            kept.short = short.contains(&found.estimate.as_str());
            kept
        })
        .collect();
    let held_pairs: Vec<(&str, &EstimatedFigure)> =
        held_estimates.iter().map(|f| ("", f)).collect();
    let found = items(&report);
    let made = |line: Line, rating: Option<Rating>| {
        let (resting, rests) = match rating {
            Some(rating) => rests_on(&held_pairs, &taken, rating, &short),
            None => (String::new(), Vec::new()),
        };
        Line {
            family: Family::DIODE_BIAS.into(),
            key: CHECK.to_string(),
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
        let line = single(&name, &by, fails(&texts(&problems)), Rating::NOT_OK);
        return Ok(made(line, Some(Rating::NOT_OK)));
    }
    if !report.unchecked.is_empty() {
        return Ok(made(
            opted_out(&name, CHECK, listed, &report.unchecked),
            None,
        ));
    }
    if report.diodes == 0 {
        return Ok(made(
            absent(&name, "Circuit inventory: no diode", "No diode"),
            None,
        ));
    }
    let measured: Vec<&Item> = found.iter().filter(|i| i.held).collect();
    let mut parts: Vec<Sentence> = Vec::new();
    let ratios: Vec<(&str, f64, bool)> = measured
        .iter()
        .map(|i| (i.item.as_str(), i.ratio, i.over))
        .collect();
    if let Some(at) = worst(&ratios)? {
        let limits = limits_at(
            measured.iter().map(|i| (i.item.as_str(), i.limit)),
            &at.items,
        );
        parts.push(at_worst(&at, &figure_of(&limits)));
    }
    parts.extend(given_sentences);
    for (why, what) in unchecked_groups(&found) {
        parts.push(sentence(
            format!("Unchecked: {why}"),
            LeftOut {
                what,
                why,
                whose: Whose::REPORT.into(),
                ..LeftOut::default()
            },
        ));
    }
    let rating = if measured.iter().any(|i| i.over) {
        Rating::NOT_OK
    } else if !measured.is_empty() {
        Rating::OK
    } else {
        Rating::UNCHECKED
    };
    Ok(made(line(&name, &by, parts, rating), Some(rating)))
}

/// What is inconsistent in a diode bias line, beside what every line holds
/// (gate.rs, `consistent`), of what its words or its other structure
/// decide:
///
/// - each item: a diode, at itself alone, held where a figure holds it (no
///   reason why none does), in volts, no least;
/// - its worst, derived again from its held items, of their figure where
///   one is at it, as `diode_bias_line` derives it, words and structure;
///   none but on a line of what it measured;
/// - what it left out, as the report says: each reason's diodes, in their
///   order, "Unchecked: <why>";
/// - no acceptance, and no item carrying a reason or a bound, as no block
///   accepts a shortfall of the rule; each item's estimate one that the
///   line held, where it names them;
/// - its rating, by its kind of line or by its held items;
/// - each estimate: short where an item of it is over; Ledare's figure of
///   each junction its last held item's, and the block's own on every one
///   of the junctions that it gives; each clause of what its rating rests
///   on, and each note of a given figure, its estimate's
///   (`estimate_problems`);
/// - what checked it: the rule's source, what it measured, by the figures'
///   source of their kind or the last estimate's words, the block's own
///   figure in place of one that it overrides, then the DC states and
///   activities read, at its conditions, where it says so; or the count
///   that found nothing at risk.
///
/// What only the report decides (a diode's forward bias, figure, ratio,
/// verdict, junction, estimate, state, condition and time, and the rule
/// that "What checked it" names) its tests hold instead.
pub fn problems(line: &Line) -> Vec<String> {
    let mut found = Vec::new();
    let mut say = |problem: &str| found.push(problem.to_string());
    let shape = shape(line);
    let by = checked_by(line);
    for item in &line.items {
        if item.held != item.unchecked.is_empty()
            || !item.quantity.is_empty()
            || !item.role.is_empty()
            || item.unit != UNIT
            || item.least
            || item.places != device(&item.item)
        {
            say("an item isn't a diode's as the report gives it");
        }
    }
    let held: Vec<&Item> = line.items.iter().filter(|i| i.held).collect();
    let ratios: Vec<(&str, f64, bool)> = held
        .iter()
        .map(|i| (i.item.as_str(), i.ratio, i.over))
        .collect();
    let derived = match shape {
        Shape::Measured => worst(&ratios).map(|at| {
            at.map(|at| {
                let limits = limits_at(held.iter().map(|i| (i.item.as_str(), i.limit)), &at.items);
                at_worst(&at, &figure_of(&limits))
            })
        }),
        _ => Ok(None),
    };
    let said = line
        .sentences
        .iter()
        .find(|s| matches!(s.of, Some(Says::Worst(_))));
    match derived {
        Ok(at) if alike(at.as_ref(), said) => {}
        Ok(_) => say("its worst isn't its items'"),
        Err(_) => say("its items' worst is refused"),
    }
    let left = report_left_out(line);
    let groups = if shape == Shape::Measured {
        unchecked_groups(&line.items)
    } else {
        Vec::new()
    };
    let alike = left.len() == groups.len()
        && left.iter().zip(&groups).all(|((s, left), (why, what))| {
            left.why == *why && left.what == *what && s.words == format!("Unchecked: {why}")
        });
    if !alike {
        say("what it left out isn't its items'");
    }
    // No block accepts a shortfall of the rule: no acceptance, and no item
    // carrying a reason or a bound, on a line of any kind.
    acceptance_problems(line, &[], &mut say);
    if line
        .items
        .iter()
        .any(|i| !i.accepted_by.is_empty() || !i.accepted.is_empty() || i.at_most.is_some())
    {
        say("an item carries a reason or a bound, which the rule accepts none of");
    }
    // An item's estimate one that the line held, where it names them.
    if !by.estimates.is_empty()
        && line.items.iter().any(|i| {
            !i.estimate.is_empty() && !by.estimates.iter().any(|h| h.estimate == i.estimate)
        })
    {
        say("an item's estimate is none that the line held");
    }
    let expected = rating_of(line, shape).unwrap_or(if held.iter().any(|i| i.over) {
        rated(line, Rating::NOT_OK)
    } else if !held.is_empty() {
        Rating::OK
    } else {
        Rating::UNCHECKED
    });
    if line.rating.as_known() != Some(expected) {
        say("its rating isn't its items'");
    }
    for estimate in &by.estimates {
        let of: Vec<&Item> = line
            .items
            .iter()
            .filter(|i| i.estimate == estimate.estimate)
            .collect();
        if estimate.short != of.iter().any(|i| i.over) || estimate.unit != UNIT {
            say("an estimate's shortfall or unit isn't its items'");
        }
        let overridden = estimate.taken.as_known() == Some(held_estimate::Taken::OVERRIDDEN);
        let own: HashMap<&str, f64> = if overridden {
            estimate
                .blocks
                .iter()
                .map(|f| (f.name.as_str(), f.value))
                .collect()
        } else {
            HashMap::new()
        };
        for figure in &estimate.ledares {
            let last = of.iter().rev().find(|i| i.held && i.detail == figure.name);
            if !own.contains_key(figure.name.as_str())
                && !last.is_some_and(|i| i.limit.to_bits() == figure.value.to_bits())
            {
                say("Ledare's figure isn't its junction's");
            }
        }
        for (junction, figure) in &own {
            if !of
                .iter()
                .filter(|i| i.held && i.detail == *junction)
                .all(|i| i.limit.to_bits() == figure.to_bits())
            {
                say("the block's figure isn't on its junction's items");
            }
        }
    }
    estimate_problems(line, &|holds| holds.is_empty().then_some(UNIT), &mut say);
    let base = match (shape, by.sources.as_slice()) {
        (Shape::Absent, _) => Some(by.inventory.clone()),
        (_, []) => Some(String::new()),
        (_, [source, figures]) => {
            let last = by.estimates.last().map(|held| {
                let (figure, _) = crate::pool_shared::figure_of(held);
                let overridden = held.taken.as_known() == Some(held_estimate::Taken::OVERRIDDEN);
                (figure, overridden)
            });
            let words = figures_words(
                &figures.words,
                &by.kind,
                last.as_ref()
                    .map(|(figure, overridden)| (figure, *overridden)),
            );
            let head = format!(
                "{}: {}, by {words}, which no block may exceed (",
                qualified(&source.words, source.guideline).0,
                by.measured
            );
            let mut ignored = CheckedBy::default();
            let tail = if by.conditions.is_empty() {
                ")".to_string()
            } else {
                format!(
                    "); at {}, at {}",
                    hooks(&by.states, &by.activities, &mut ignored),
                    by.conditions
                )
            };
            // The rule, which only the words name, between them, as code,
            // then at most a guideline's purposes.
            let close = format!("`{tail}");
            let said = line.by.strip_prefix(&head).and_then(|rest| {
                let rest = rest.strip_prefix('`')?;
                rest.match_indices(&close)
                    .map(|(at, _)| at + close.len())
                    .find(|&end| rest[end..].is_empty() || rest[end..].starts_with("; "))
                    .map(|end| format!("{head}`{}", &rest[..end]))
            });
            if said.is_none() {
                say("what checked it isn't its structure's");
            }
            said
        }
        _ => {
            say("it names other than the rule's source and the figures'");
            None
        }
    };
    if let Some(base) = base
        && !by_is(line, &base)
    {
        say("what checked it isn't its structure's");
    }
    found
}
