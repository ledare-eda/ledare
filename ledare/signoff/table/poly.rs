// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The poly checks' lines, as table.py writes them (`poly_currents_line`,
//! of both keys): each net's runs of poly that carry a DC current at the
//! DC states, against the PDK's figures, the most current per µm of a
//! run's width (`poly_currents`), or the least width of a run whose DC drop
//! is critical (`narrow_poly`), a least, whose ratios are below 1 where it
//! falls short; and a guideline where the PDK states it so, which the
//! dispatcher's hazard loop makes it. Where a figure is Ledare's estimate,
//! which the report names, the rating is against it, what checked the
//! block is the estimate, and the block's decline or its own figure is as
//! its test takes it: declined, the line is Unchecked.
//!
//! Its verdict is the poly checks' test's, the crate
//! `poly_currents_reading`'s, which marks the report as the test sees it,
//! as poly_currents_reading.py's replay of its marks does (`judge`). Each
//! item is a net, by its worst run, at that run's place in the top cell.

use std::collections::HashMap;

use buffa::Message;
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use ledare_literals::quoted;
use listing::{Dict, Entry};
use poly_currents_reading::{
    CHECK, DROP_FIELD, NARROW, Raised, describe_run, judged_of, known_problems_with_section,
    preflight_with_section,
};
use poly_currents_report_rust_proto::ledare::{PolyCurrentsReport, PolyNet, PolyRun};
use pool_inheritance::{
    InheritedPolyRun, PoolInheritanceInputs, PoolOutcome, inherit_poly_currents,
};
use pool_reading::first_upper;
use python_format::{format_g, format_general};
use signoff_table_rust_proto::ledare::signoff::table::{
    Bound, CheckedBy, Family, Figure, Item, LeftOut, Line, Place, Rating, Resting, Sentence,
    estimate_note, held_estimate, left_out::Whose, sentence::Of as Says,
};

use crate::accepts::{INHERITED, KNOWN_VIOLATION, absent, listing, opted_out};
use crate::arguments::Block;
use crate::electromigration::estimate_problems;
use crate::estimates::{declined, estimate, figure_of, given, held, rests_on, taken};
use crate::inputs::Listed;
use crate::pool_shared::{accepted_problems, activities_words, inherited_sentences, unpurposed};
use crate::words::{
    fails, hooks, line, natural_set, note, python_min, qualified, ratio, refusals, sentence,
    single, title,
};
use crate::worst::{Of, Worst, at_worst, distinct, worst};

#[cfg(test)]
#[path = "poly_tests.rs"]
mod tests;

/// What checked a block without poly, and what its line says (`_absent`).
const INVENTORY: &str = "Flattened layout: no poly";
const NO_POLY: &str = "No poly";

/// The units of an item's figures and of its worst's, as the poly report's
/// fields name them (`ma_per_um`, `least_um`), not as the words write them
/// ("mA per µm", "µm"): of the poly currents and of narrow poly.
const MA_PER_UM: &str = "mA per um";
const UM: &str = "um";

/// What the poly checks' test raised, in Python's words: str() of its
/// exception, a KeyError's its key's repr.
fn raised(found: Raised) -> String {
    match found {
        Raised::Key(key) => quoted(&key),
        other => other.python().1.to_string(),
    }
}

/// A net's item: as the block lists it; held where a figure holds it, of
/// narrow poly where a run's drop is critical; its worst run's figure that
/// the verdict reads, of narrow poly its narrowest width, against the
/// net's figure, at the net's ratio, of narrow poly a least's, the
/// figure's to the width; whether it is over; where and when the run was
/// worst; what the block lists of it; the estimate of its figure; and its
/// place, the net, the run's point and the instance that holds it.
fn net_item(net: &PolyNet, narrow: bool, entries: &Dict<Entry>, figure: &str) -> Item {
    net_item_with_run(net, net.runs.first(), narrow, entries, figure)
}

fn net_item_with_run(
    net: &PolyNet,
    worst: Option<&PolyRun>,
    narrow: bool,
    entries: &Dict<Entry>,
    figure: &str,
) -> Item {
    let entry = entries.get(&net.item);
    let value = worst.map_or(0.0, |run| {
        if narrow {
            run.narrowest_um
        } else {
            judged_of(run).0
        }
    });
    let place = match worst {
        Some(run) => Place {
            nets: vec![net.item.clone()],
            cell: run.instance.clone(),
            x_um: Some(run.x_um),
            y_um: Some(run.y_um),
            ..Place::default()
        },
        None => Place {
            nets: vec![net.item.clone()],
            ..Place::default()
        },
    };
    Item {
        item: net.item.clone(),
        held: figure_holds(narrow, net.ratio),
        value,
        limit: net.limit,
        ratio: net.ratio,
        unit: if narrow { UM } else { MA_PER_UM }.to_string(),
        least: narrow,
        over: net.over,
        state: worst.map(|run| run.state.clone()).unwrap_or_default(),
        condition: worst.map(|run| run.condition.clone()).unwrap_or_default(),
        accepted: entry.map(|e| e.why.clone()).unwrap_or_default(),
        accepted_by: entry.map_or(String::new(), |_| KNOWN_VIOLATION.to_string()),
        at_most: entry.and_then(|e| e.at_most),
        estimate: figure.to_string(),
        places: vec![place],
        detail: worst.map(describe_run).unwrap_or_default(),
        ..Item::default()
    }
}

fn inherited_run_item(
    net: &PolyNet,
    run: &PolyRun,
    inh: &InheritedPolyRun,
    narrow: bool,
    figure: &str,
) -> Item {
    Item {
        item: net.item.clone(),
        held: figure_holds(narrow, run.ratio),
        value: if narrow {
            run.narrowest_um
        } else {
            judged_of(run).0
        },
        limit: net.limit,
        ratio: run.ratio,
        unit: if narrow { UM } else { MA_PER_UM }.to_string(),
        least: narrow,
        over: run.over,
        state: run.state.clone(),
        condition: run.condition.clone(),
        accepted: String::new(),
        accepted_by: INHERITED.to_string(),
        at_most: None,
        estimate: figure.to_string(),
        places: vec![Place {
            nets: vec![net.item.clone()],
            cell: inh.instance.clone(),
            child: inh.child.clone(),
            x_um: Some(run.x_um),
            y_um: Some(run.y_um),
            ..Place::default()
        }],
        detail: describe_run(run),
        ..Item::default()
    }
}

/// The worst sentence of a line's nets, `found`, each its item, ratio,
/// whether it is over, and its figure (`poly_currents_line`): of narrow
/// poly, the least of the widths' ratios to their figures, of those nets
/// that a figure holds, the items at it in natural order, against "at least
/// <figure> µm" or "their figures"; else `_worst`'s, against "<figure> mA
/// per µm" or "their figures". None where no figure holds a net. Refused
/// where table.py raises.
fn worst_part(found: &[(&str, f64, bool, f64)], narrow: bool) -> Result<Option<Sentence>, String> {
    if narrow {
        let critical: Vec<&(&str, f64, bool, f64)> = found
            .iter()
            .filter(|(_, ratio, _, _)| *ratio > 0.0)
            .collect();
        if critical.is_empty() {
            return Ok(None);
        }
        let value = python_min(critical.iter().map(|(_, r, _, _)| 1.0 / r))?;
        let top = ratio(value)?;
        let mut at = Vec::new();
        for (item, r, _, _) in &critical {
            if ratio(1.0 / r)? == top {
                at.push((*item).to_string());
            }
        }
        let at = natural_set(at);
        let limits = distinct(
            critical
                .iter()
                .filter(|(item, _, _, _)| at.iter().any(|a| a == item))
                .map(|(_, _, _, limit)| *limit),
        );
        let of = match limits[..] {
            [limit] => Of::least_figure(format!("{} µm", format_general(limit, 3)), limit, UM),
            _ => Of::least_words("their figures"),
        };
        let worst = Worst {
            top,
            value,
            items: at,
            within: Vec::new(),
        };
        return Ok(Some(at_worst(&worst, &of)));
    }
    let ratios: Vec<(&str, f64, bool)> = found.iter().map(|(i, r, o, _)| (*i, *r, *o)).collect();
    let Some(at) = worst(&ratios)? else {
        return Ok(None);
    };
    let limits = distinct(
        found
            .iter()
            .filter(|(item, _, _, _)| at.items.iter().any(|a| a == item))
            .map(|(_, _, _, limit)| *limit),
    );
    let of = match limits[..] {
        [limit] => Of::figure(format!("{} mA per µm", format_g(limit)), limit, MA_PER_UM),
        _ => Of::words("their figures"),
    };
    Ok(Some(at_worst(&at, &of)))
}

/// The line of a poly check, `check`, `poly_currents` or `narrow_poly`, of
/// `report` (`poly_currents_line`), by what `listed` lists and what `block`
/// takes of the estimates. Refused where table.py raises, in Python's
/// words and its order: what the test's verdict raises, an override
/// without a figure, a declined estimate of no firmness, a ratio or an
/// item's natural order, and a bound that the block lists.
pub fn poly_currents_line(
    report: &PolyCurrentsReport,
    listed: &Listed,
    block: &Block,
    check: &str,
) -> Result<Line, String> {
    poly_currents_line_with_inheritance(
        report,
        listed,
        block,
        check,
        &PoolInheritanceInputs::default(),
    )
}

/// Like [`poly_currents_line`], applying verified direct-child inheritance via
/// `pool_inheritance::inherit_poly_currents`.
pub fn poly_currents_line_with_inheritance(
    report: &PolyCurrentsReport,
    listed: &Listed,
    block: &Block,
    check: &str,
    inheritance: &PoolInheritanceInputs<'_, PolyCurrentsReport>,
) -> Result<Line, String> {
    poly_currents_line_with_section(report, listed, block, check, inheritance, &|_| {
        pool_reading::Section::of(check == NARROW)
    })
}

/// Like [`poly_currents_line_with_inheritance`], naming each item's exceptions
/// section via `section` (`Section::listed` against `PdkList`).
pub fn poly_currents_line_with_section(
    report: &PolyCurrentsReport,
    listed: &Listed,
    block: &Block,
    check: &str,
    inheritance: &PoolInheritanceInputs<'_, PolyCurrentsReport>,
    section: &pool_reading::CheckSection<'_>,
) -> Result<Line, String> {
    let name = title(check)?;
    let narrow = check == NARROW;
    let taken = taken(listed, block, check, &report.pdk, "");
    let estimated: Vec<&EstimatedFigure> = report.estimated.iter().collect();
    // Each estimate's own figure, in the unit in which a block gives its
    // own, before the test holds the nets to the block's.
    let limit = report.nets.first().map_or(0.0, |net| net.limit);
    let least = if report.least_um == 0.0 {
        1.0
    } else {
        report.least_um
    };
    let mut own: HashMap<&str, (f64, &str)> = HashMap::new();
    for e in &estimated {
        let figure = if e.field == DROP_FIELD {
            (report.drop_limit_mv, "mV")
        } else if narrow {
            (limit / least, "times the least")
        } else {
            (limit, "mA per µm")
        };
        own.insert(&e.estimate, figure);
    }
    let entries = listed.entries(check);
    let known: Vec<(String, pool_reading::Listed)> = entries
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
    let mut marked = report.clone();
    let mut events = Vec::new();
    let (problems, outcome) = match preflight_with_section(
        &mut marked,
        &block.label,
        listed.why_unchecked(check),
        &known,
        check,
        &taken,
        &mut events,
        section,
    )
    .map_err(raised)?
    {
        Err(verdict) => (verdict, PoolOutcome::default()),
        Ok(mut problems) => {
            let mut out = inherit_poly_currents(&marked, check, inheritance);
            let notes = out.notes();
            problems.extend(
                known_problems_with_section(
                    &mut out.residual,
                    &known,
                    check,
                    &notes,
                    &mut events,
                    section,
                )
                .map_err(raised)?,
            );
            (problems, out)
        }
    };
    let report = &marked;
    let (source_words, source) = qualified(&report.source, report.guideline);
    let mut checked_by = CheckedBy {
        sources: vec![source],
        ..CheckedBy::default()
    };
    let mut by = String::new();
    let mut given_sentences: Vec<Sentence> = Vec::new();
    if !report.source.is_empty() && report.unchecked.is_empty() && report.error.is_empty() {
        by = source_words;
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
        if !report.states.is_empty() && !report.conditions.is_empty() {
            let what = if narrow {
                format!(
                    "each run of poly that carries a DC current, by its narrowest width where its \
                     DC drop is {} mV or more",
                    format_g(report.drop_limit_mv)
                )
            } else {
                "each run of poly's current per µm of its width".to_string()
            };
            let read = hooks(&report.states, &[], &mut checked_by);
            checked_by.measured = what.clone();
            checked_by.conditions = report.conditions.clone();
            by.push_str(&format!(": {what}, at {read}, at {}", report.conditions));
        }
    }
    // Narrow poly's two estimates, of the width and of the drop, each by
    // what it holds.
    let held_pairs: Vec<(&str, &EstimatedFigure)> = estimated
        .iter()
        .map(|found| {
            let holds = match (narrow, found.field == DROP_FIELD) {
                (false, _) => "",
                (true, true) => "the drop",
                (true, false) => "the width",
            };
            (holds, *found)
        })
        .collect();
    let figure_estimate = estimated
        .iter()
        .rev()
        .find(|e| e.field != DROP_FIELD)
        .map_or("", |e| e.estimate.as_str());
    let mut inh_by_net: HashMap<usize, Vec<&InheritedPolyRun>> = HashMap::new();
    for inh in &outcome.inherited {
        inh_by_net.entry(inh.net).or_default().push(inh);
    }
    let mut items: Vec<Item> = Vec::new();
    for (n, net) in report.nets.iter().enumerate() {
        let Some(inh_runs) = inh_by_net.get(&n) else {
            items.push(net_item(net, narrow, &entries, figure_estimate));
            continue;
        };
        if let Some(res_net) = outcome.residual.nets.get(n)
            && res_net.over
        {
            let worst_own_run = res_net
                .runs
                .iter()
                .filter(|r| r.over)
                .max_by(|a, b| a.ratio.total_cmp(&b.ratio))
                .or_else(|| res_net.runs.first());
            items.push(net_item_with_run(
                res_net,
                worst_own_run,
                narrow,
                &entries,
                figure_estimate,
            ));
        }
        for inh in inh_runs {
            if let Some(run) = net.runs.get(inh.run) {
                items.push(inherited_run_item(net, run, inh, narrow, figure_estimate));
            }
        }
    }
    let inh_sentences = inherited_sentences(block, &outcome.inherited_children);
    // Every estimate holds every net, so each rests on what falls short.
    let any_over = items.iter().any(|i| i.over);
    let short: Vec<&str> = if any_over {
        estimated.iter().map(|e| e.estimate.as_str()).collect()
    } else {
        Vec::new()
    };
    checked_by.estimates = held_pairs
        .iter()
        .map(|&(holds, found)| {
            let mut kept = held(found, holds, &taken);
            if let Some(&(figure, unit)) = own.get(found.estimate.as_str()) {
                kept.ledares = vec![Figure {
                    value: figure,
                    ..Figure::default()
                }];
                kept.unit = unit.to_string();
            }
            kept.short = any_over;
            kept
        })
        .collect();
    let made = |line: Line, resting: (String, Vec<Resting>)| Line {
        family: Family::POLY_CURRENTS.into(),
        key: check.to_string(),
        bound: Bound::RATIO.into(),
        resting: resting.0,
        rests_on: resting.1,
        checked_by: checked_by.clone().into(),
        items: items.clone(),
        ..line
    };
    let none = (String::new(), Vec::new());
    if !problems.is_empty() {
        let rests = rests_on(&held_pairs, &taken, Rating::NOT_OK, &short);
        let built = if inh_sentences.is_empty() {
            single(&name, &by, fails(&problems), Rating::NOT_OK)
        } else {
            let mut parts = vec![fails(&problems)];
            parts.extend(inh_sentences);
            line(&name, &by, parts, Rating::NOT_OK)
        };
        return Ok(made(built, rests));
    }
    if !report.unchecked.is_empty() {
        let line = opted_out(&name, check, listed, &report.unchecked);
        return Ok(Line {
            family: Family::POLY_CURRENTS.into(),
            bound: Bound::RATIO.into(),
            items,
            ..line
        });
    }
    if report.poly_shapes == 0 {
        return Ok(Line {
            family: Family::POLY_CURRENTS.into(),
            key: check.to_string(),
            bound: Bound::RATIO.into(),
            items,
            ..absent(&name, INVENTORY, NO_POLY)
        });
    }
    if let Some(found) = estimated
        .iter()
        .find(|e| taken.declined.contains(&e.estimate))
    {
        let line = single(&name, &by, declined(found, &taken)?, Rating::UNCHECKED);
        return Ok(made(line, none));
    }
    let mut parts: Vec<Sentence> = Vec::new();
    let nets: Vec<(&str, f64, bool, f64)> = items
        .iter()
        .map(|i| (i.item.as_str(), i.ratio, i.over, i.limit))
        .collect();
    let critical = !narrow && !nets.is_empty() || nets.iter().any(|n| n.1 > 0.0);
    if critical {
        parts.extend(worst_part(&nets, narrow)?);
    } else if !report.nets.is_empty() {
        parts.push(note(format!(
            "No run of poly whose DC drop is {} mV or more",
            format_g(report.drop_limit_mv)
        )));
    } else if !report.states.is_empty() {
        parts.push(note("No run of poly carries a DC current"));
    }
    parts.extend(listing(check, listed, &HashMap::new(), narrow)?);
    parts.extend(inh_sentences);
    parts.extend(given_sentences);
    if !report.activities.is_empty() {
        let words = activities_words(&report.activities, &report.activities_unchecked);
        parts.push(sentence(
            words,
            LeftOut {
                what: report.activities.clone(),
                why: report.activities_unchecked.clone(),
                whose: Whose::REPORT.into(),
                ..LeftOut::default()
            },
        ));
    }
    parts.extend(refusals(&report.no_operating_point, ""));
    // Rated on what the figures hold, at the DC states; where no DC state
    // was read, as the spec refuses them, unchecked, as the block could
    // declare one.
    let rating = if any_over {
        Rating::NOT_OK
    } else if !report.states.is_empty() {
        Rating::OK
    } else {
        Rating::UNCHECKED
    };
    let rests = rests_on(&held_pairs, &taken, rating, &short);
    Ok(made(line(&name, &by, parts, rating), rests))
}

/// Whether a figure holds a net's run: every current's; a narrow run's
/// where its ratio is above 0, as the narrow check gives none of a run
/// that it doesn't hold; of the composer and of the gate.
fn figure_holds(narrow: bool, ratio: f64) -> bool {
    !narrow || ratio > 0.0
}

/// What is inconsistent in a poly check's line, beside what every line
/// holds (gate.rs, `consistent`), of what its words or its other structure
/// decide:
///
/// - each item: a net, at most its worst run's place, its name the net's,
///   of nothing else but the instance; of narrow poly a least's, in µm,
///   held where a run's drop is critical, else in mA per µm, held always;
/// - its worst, derived again from its items as the line derives it; none
///   on a line that fails, that the block opts out of, that has no poly or
///   whose estimate the block declines;
/// - each acceptance's items carrying its reason and bound, each item's
///   reason named by one;
/// - what it leaves out of the activities, its words;
/// - what checked it: its source, or its estimates' words, the block's own
///   figure only where the block overrides it, matched clause by clause,
///   then what it measured, the DC states and the conditions where it read
///   them, before a guideline's purposes;
/// - its rating, of a line that neither fails nor is opted out, declined or
///   without poly, Not OK where an item is over and only there;
/// - each estimate's shortfall the items', each clause and note its
///   estimate's.
///
/// What only the report decides (a net's figures, its worst run's place,
/// state, condition and words, an estimate's own figure and unit) its
/// tests hold instead.
/// Nothing of another family's line.
pub fn problems(line: &Line) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    if line.family.as_known() != Some(Family::POLY_CURRENTS) {
        return found;
    }
    let mut say = |problem: &str| {
        if !found.iter().any(|p| p == problem) {
            found.push(problem.to_string());
        }
    };
    let narrow = line.key == NARROW;
    if line.key != CHECK && !narrow {
        say("its key is no poly check's");
    }
    for item in &line.items {
        let unit = if narrow { UM } else { MA_PER_UM };
        if !item.quantity.is_empty()
            || item.least != narrow
            || item.unit != unit
            || item.held != figure_holds(narrow, item.ratio)
            || !item.unchecked.is_empty()
            || item.time_s.is_some()
        {
            say("an item isn't a net's");
        }
        let placed = match item.places.as_slice() {
            [place] => {
                place.nets == [item.item.clone()]
                    && place.devices.is_empty()
                    && place.layer.is_empty()
                    && place.role.is_empty()
                    && if item.accepted_by == INHERITED {
                        !place.cell.is_empty() && !place.child.is_empty()
                    } else {
                        place.child.is_empty()
                    }
                    && place.box_nm.is_unset()
                    && place.x_um.is_some() == place.y_um.is_some()
            }
            _ => false,
        };
        if !placed {
            say("an item's place isn't its net's");
        }
    }
    let failing = line
        .sentences
        .iter()
        .any(|s| matches!(s.of, Some(Says::Failure(_))));
    let opted = line.sentences.iter().any(
        |s| matches!(&s.of, Some(Says::LeftOut(left_out)) if left_out.what == [line.key.clone()]),
    );
    let by = line.checked_by.as_option().cloned().unwrap_or_default();
    let without = !by.inventory.is_empty();
    let declining = line.sentences.iter().any(|s| {
        matches!(&s.of, Some(Says::Estimate(note))
            if note.kind.as_known() == Some(estimate_note::Kind::DECLINED))
    });
    if !failing && !opted && !without && !declining {
        let nets: Vec<(&str, f64, bool, f64)> = line
            .items
            .iter()
            .map(|i| (i.item.as_str(), i.ratio, i.over, i.limit))
            .collect();
        let said = line
            .sentences
            .iter()
            .find(|s| matches!(s.of, Some(Says::Worst(_))));
        match worst_part(&nets, narrow) {
            // By their bytes, as a NaN figure is no figure's equal.
            Ok(at)
                if at.as_ref().map(Message::encode_to_vec) == said.map(Message::encode_to_vec) => {}
            Ok(_) => say("its worst isn't its items'"),
            Err(_) => say("its items' worst is refused"),
        }
        accepted_problems(line, &line.items.iter().collect::<Vec<_>>(), true, &mut say);
        // Rated Not OK (Not followed of a guideline's, or cross-basis via
        // `PdkList.item_basis` when an over item justifies it) where a net is
        // over its figure, and only there.
        if line.items.iter().any(|i| i.over) {
            let expected = crate::pool_shared::rated(line, Rating::NOT_OK);
            if !crate::pool_shared::rating_matches(line, expected) {
                say("its rating isn't its items' over");
            }
        } else if matches!(
            line.rating.as_known(),
            Some(Rating::NOT_OK | Rating::NOT_FOLLOWED)
        ) {
            say("its rating isn't its items' over");
        }
    } else {
        if failing {
            let expected = crate::pool_shared::rated(line, Rating::NOT_OK);
            if !crate::pool_shared::rating_matches(line, expected) {
                say("its rating isn't its items' over");
            }
        }
        accepted_problems(
            line,
            &line.items.iter().collect::<Vec<_>>(),
            false,
            &mut say,
        );
    }
    for sentence in &line.sentences {
        if let Some(Says::LeftOut(left_out)) = &sentence.of
            && left_out.whose.as_known() == Some(Whose::REPORT)
            && sentence.words != activities_words(&left_out.what, &left_out.why)
        {
            say("what it leaves out of the activities isn't its words");
        }
    }
    let unpurposed = unpurposed(line);
    if !opted && !without && unpurposed.as_ref().is_none_or(|by| !by.is_empty()) {
        let unpurposed = unpurposed.unwrap_or_default();
        let tail = if by.states.is_empty() {
            String::new()
        } else {
            let mut scratch = CheckedBy::default();
            format!(
                ": {}, at {}, at {}",
                by.measured,
                hooks(&by.states, &[], &mut scratch),
                by.conditions
            )
        };
        let said = match unpurposed.strip_suffix(&tail) {
            None => false,
            Some(head) if by.estimates.is_empty() => match by.sources.as_slice() {
                [source] => head == qualified(&source.words, source.guideline).0,
                _ => false,
            },
            // Each estimate's words in turn, the block's own figure's where
            // the block overrides it, which a held count of none leaves
            // Ledare's: matched clause by clause, the first's first
            // character upper-cased.
            Some(head) => {
                let mut rest = head;
                let mut alike = true;
                for (at, held) in by.estimates.iter().enumerate() {
                    let (figure, _) = figure_of(held);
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
        };
        if !said {
            say("what checked it isn't its source's or estimates', states' and conditions'");
        }
    }
    let over = line.items.iter().any(|i| i.over);
    for held in &by.estimates {
        if held.short != over {
            say("an estimate's shortfall isn't its items'");
        }
    }
    estimate_problems(line, "item", &mut say);
    found
}
