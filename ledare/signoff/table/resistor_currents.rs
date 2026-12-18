// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The lines of the resistor current check and of its guideline beside it,
//! the current that the PDK prefers, as table.py writes them
//! (`resistor_currents_line`): each resistor's current per µm of its width
//! at the DC states, against the PDK's figure, of its kind, a guideline's
//! where the PDK states it so, by the resistor current test's verdict
//! (`resistor_currents_reading::judge`, its marks made on a copy of the
//! report by `apply_marks`, as resistor_currents_reading.py makes them on
//! its message).
//!
//! Its items are each resistor's worst at the DC states, in the report's
//! order, with what the block lists of it (`Item.role` "state"), then each
//! one's peak over the activities ("peak"), which no figure holds.

use std::collections::HashMap;

use ledare_literals::quoted;
use pool_inheritance::{
    InheritedResistor, PoolInheritanceInputs, PoolOutcome, inherit_resistor_currents,
};
use python_format::format_g;
use resistor_currents_reading::{
    Marks, PREFERRED, apply_marks, kind, known_problems_with_section, preflight_with_section,
};
use resistor_currents_report_rust_proto::ledare::{
    ResistorCurrentFinding as Finding, ResistorCurrentsReport as Report,
};
use signoff_table_rust_proto::ledare::signoff::table::{
    Bound, CheckedBy, Family, Item, LeftOut, Line, Place, Rating, Sentence, left_out::Whose,
    sentence::Of as Says,
};

use crate::accepts::{INHERITED, KNOWN_VIOLATION, absent, listing, opted_out};
use crate::arguments::Block;
use crate::inputs::Listed;
use crate::pool_shared::{
    Shape, acceptance_problems, activities_words, alike, by_is, checked_by, device,
    inherited_sentences, known, limits_at, rated, rating_of, shape, unchecked_groups,
    unchecked_words,
};
use crate::words::{
    UNLISTED, failing, fails, hooks, line, note, qualified, refusals, sentence, single, title,
};
use crate::worst::{Of, at_worst, figure_holds, worst};

#[cfg(test)]
#[path = "resistor_currents_tests.rs"]
mod tests;

/// The unit of a resistor's current per µm of its width, as the line
/// writes its figure: "0.5 mA per µm".
pub const UNIT: &str = "mA per µm";

/// The unit of an item's figures and of its worst's, as the report states
/// them (`ResistorCurrentFinding.ma_per_um`, "mA per um"), not as the
/// words write them (`UNIT`).
pub const ITEM_UNIT: &str = "mA per um";

/// What the check measured, as "What checked it" says it.
const MEASURED: &str = "each resistor's current per µm of its width";

/// What an item is of the check (`Item.role`): a resistor's worst at the
/// DC states, which a figure holds, or its peak over the activities, which
/// none does.
pub const STATE: &str = "state";
pub const PEAK: &str = "peak";

/// What the line of a block without a resistor says, and what counted so.
const NO_RESISTORS: &str = "No resistors";
const INVENTORY: &str = "Circuit inventory: no resistor";

/// Whether a figure holds `finding`: one that the PDK gives (`unchecked`
/// "") and isn't nought, as table.py's `held` reads `limit_ma_per_um`.
fn is_held(finding: &Finding) -> bool {
    figure_holds(&finding.unchecked, finding.limit_ma_per_um)
}

/// A resistor's width, as its item's detail says it.
fn wide(finding: &Finding) -> String {
    format!("{} µm wide", format_g(finding.width_um))
}

/// Each item of the line, from the report as the test marked it: each
/// resistor's worst at the DC states, with what the block lists of it by
/// its name, as the test matches an entry; then each one's peak over the
/// activities, which no figure holds, for the report's reason where the
/// finding gives none.
fn items(
    report: &Report,
    listed: &Listed,
    check: &str,
    inherited: &[InheritedResistor],
) -> Vec<Item> {
    let entries = listed.entries(check);
    let inh_map: HashMap<usize, &InheritedResistor> =
        inherited.iter().map(|inh| (inh.index, inh)).collect();
    let mut found: Vec<Item> = report
        .resistors
        .iter()
        .enumerate()
        .map(|(idx, f)| {
            if let Some(inh) = inh_map.get(&idx) {
                Item {
                    item: f.item.clone(),
                    role: STATE.to_string(),
                    held: is_held(f),
                    value: f.ma_per_um,
                    limit: f.limit_ma_per_um,
                    ratio: f.ratio,
                    unit: ITEM_UNIT.to_string(),
                    over: f.over,
                    state: f.state.clone(),
                    condition: f.condition.clone(),
                    accepted: String::new(),
                    accepted_by: INHERITED.to_string(),
                    at_most: None,
                    unchecked: f.unchecked.clone(),
                    places: vec![Place {
                        devices: vec![f.item.clone()],
                        cell: inh.instance.clone(),
                        child: inh.child.clone(),
                        ..Place::default()
                    }],
                    detail: wide(f),
                    ..Item::default()
                }
            } else {
                let entry = entries.get(&f.item);
                Item {
                    item: f.item.clone(),
                    role: STATE.to_string(),
                    held: is_held(f),
                    value: f.ma_per_um,
                    limit: f.limit_ma_per_um,
                    ratio: f.ratio,
                    unit: ITEM_UNIT.to_string(),
                    over: f.over,
                    state: f.state.clone(),
                    condition: f.condition.clone(),
                    accepted: entry.map(|e| e.why.clone()).unwrap_or_default(),
                    accepted_by: entry.map_or(String::new(), |_| KNOWN_VIOLATION.to_string()),
                    at_most: entry.and_then(|e| e.at_most),
                    unchecked: f.unchecked.clone(),
                    places: device(&f.item),
                    detail: wide(f),
                    ..Item::default()
                }
            }
        })
        .collect();
    found.extend(report.transients.iter().map(|f| Item {
        item: f.item.clone(),
        role: PEAK.to_string(),
        value: f.ma_per_um,
        limit: f.limit_ma_per_um,
        ratio: f.ratio,
        unit: ITEM_UNIT.to_string(),
        // No figure holds a peak over the activities, so none falls short
        // (`Item.over`): the report's `over` of one is no verdict.
        over: false,
        state: f.state.clone(),
        condition: f.condition.clone(),
        unchecked: if f.unchecked.is_empty() {
            report.transients_unchecked.clone()
        } else {
            f.unchecked.clone()
        },
        places: device(&f.item),
        detail: wide(f),
        ..Item::default()
    }));
    found
}

/// The figure of the worst, `limits`, those of the items at it, each once
/// as a set of floats holds them (a NaN apart from every other): "0.5 mA
/// per µm" of one, else "their figures".
fn figure_of(limits: &[f64]) -> Of {
    match limits {
        [one] => Of::figure(format!("{} {UNIT}", format_g(*one)), *one, ITEM_UNIT),
        _ => Of::words("their figures"),
    }
}

/// The resistor current check's line, or its guideline's beside it, the
/// current that the PDK prefers, of `check`, its key
/// (`resistor_currents_line`): each resistor's current per µm of its width
/// at the DC states, against the PDK's figure, of its kind, a guideline
/// where the PDK states it so. Refused where table.py raises, in Python's
/// words and its order: a check that isn't one of the two where the
/// verdict names it, a mark that the message refuses, the title, a ratio
/// (`worst`), and what the block lists (`listing`).
pub fn resistor_currents_line(
    report: &Report,
    block: &Block,
    listed: &Listed,
    check: &str,
) -> Result<Line, String> {
    resistor_currents_line_with_inheritance(
        report,
        block,
        listed,
        check,
        &PoolInheritanceInputs::default(),
    )
}

/// Like [`resistor_currents_line`], applying verified direct-child inheritance
/// via `pool_inheritance::inherit_resistor_currents`.
pub fn resistor_currents_line_with_inheritance(
    report: &Report,
    block: &Block,
    listed: &Listed,
    check: &str,
    inheritance: &PoolInheritanceInputs<'_, Report>,
) -> Result<Line, String> {
    resistor_currents_line_with_section(report, block, listed, check, inheritance, &|_| {
        pool_reading::Section::of(check == PREFERRED)
    })
}

/// Like [`resistor_currents_line_with_inheritance`], naming each item's
/// exceptions section via `section` (`Section::listed` against `PdkList`).
pub fn resistor_currents_line_with_section(
    report: &Report,
    block: &Block,
    listed: &Listed,
    check: &str,
    inheritance: &PoolInheritanceInputs<'_, Report>,
    section: &pool_reading::CheckSection<'_>,
) -> Result<Line, String> {
    let name = title(check)?;
    let mut report = report.clone();
    let entries = known(listed, check);
    let (verdict, unchecked) = preflight_with_section(
        &report,
        &block.label,
        listed.why_unchecked(check),
        &entries,
        check,
        section,
    );
    let mut marks = Marks {
        unchecked,
        ..Marks::default()
    };
    let (problems, outcome) = if let Some(verdict) = verdict {
        (verdict, PoolOutcome::default())
    } else {
        let out = inherit_resistor_currents(&report, check, inheritance);
        let notes = out.notes();
        let (problems, known_marks) =
            known_problems_with_section(&out.residual, &entries, check, &notes, section)
                // `NAMES[check]`'s KeyError, of the check.
                .map_err(|_| quoted(check))?;
        marks.known = known_marks;
        (problems, out)
    };
    apply_marks(&mut report, &marks).map_err(|raised| raised.python().1)?;
    let mut by = String::new();
    let mut checked = CheckedBy::default();
    if !report.source.is_empty() && report.unchecked.is_empty() && report.error.is_empty() {
        let kind = kind(report.kind.to_i32());
        let (source, structure) = qualified(&report.source, report.guideline);
        by = format!("{source} ({kind})");
        checked.sources = vec![structure];
        checked.kind = kind.to_string();
        if !report.states.is_empty() && !report.conditions.is_empty() {
            let at = hooks(&report.states, &[], &mut checked);
            by += &format!(": {MEASURED} at {at}, at {}", report.conditions);
            checked.measured = MEASURED.to_string();
            checked.conditions = report.conditions.clone();
        }
    }
    let found = items(&report, listed, check, &outcome.inherited);
    let inh_sentences = inherited_sentences(block, &outcome.inherited_children);
    let made = |line: Line| Line {
        family: Family::RESISTOR_CURRENTS.into(),
        key: check.to_string(),
        bound: Bound::RATIO.into(),
        checked_by: if line.checked_by.is_set() {
            line.checked_by.clone()
        } else {
            checked.clone().into()
        },
        items: found.clone(),
        ..line
    };
    if !problems.is_empty() {
        let built = if inh_sentences.is_empty() {
            failing(&name, &by, &problems)
        } else {
            let mut parts = vec![fails(&problems)];
            parts.extend(inh_sentences);
            line(&name, &by, parts, Rating::NOT_OK)
        };
        return Ok(made(built));
    }
    if !report.unchecked.is_empty() {
        return Ok(made(opted_out(&name, check, listed, &report.unchecked)));
    }
    if report.resistor_count == 0 {
        return Ok(made(absent(&name, INVENTORY, NO_RESISTORS)));
    }
    if report.resistors.is_empty() && report.transients.is_empty() {
        return Ok(made(single(&name, &by, note(NO_RESISTORS), Rating::OK)));
    }
    let held: Vec<&Finding> = report.resistors.iter().filter(|f| is_held(f)).collect();
    let ratios: Vec<(&str, f64, bool)> = held
        .iter()
        .map(|f| (f.item.as_str(), f.ratio, f.over))
        .collect();
    let mut parts: Vec<Sentence> = Vec::new();
    if let Some(at) = worst(&ratios)? {
        let limits = limits_at(
            held.iter().map(|f| (f.item.as_str(), f.limit_ma_per_um)),
            &at.items,
        );
        parts.push(at_worst(&at, &figure_of(&limits)));
    }
    parts.extend(listing(check, listed, &HashMap::new(), false)?);
    parts.extend(inh_sentences);
    for (why, what) in unchecked_groups(found.iter().filter(|i| i.role == STATE)) {
        parts.push(sentence(
            unchecked_words(&what, &why),
            LeftOut {
                what,
                why,
                whose: Whose::REPORT.into(),
                ..LeftOut::default()
            },
        ));
    }
    if !report.activities.is_empty() {
        parts.push(sentence(
            activities_words(&report.activities, &report.transients_unchecked),
            LeftOut {
                what: report.activities.clone(),
                why: report.transients_unchecked.clone(),
                whose: Whose::REPORT.into(),
                ..LeftOut::default()
            },
        ));
    }
    parts.extend(refusals(&report.no_operating_point, ""));
    // Rated on what a figure holds, at the DC states: Unlisted where none
    // does, as the PDK gives none; Unchecked where no DC state was read,
    // as the spec refuses them, which the block could declare.
    let rating = if held.iter().any(|f| f.over) {
        Rating::NOT_OK
    } else if !held.is_empty() {
        Rating::OK
    } else if !report.resistors.is_empty() {
        UNLISTED
    } else {
        Rating::UNCHECKED
    };
    let mut made = made(line(&name, &by, parts, rating));
    // The activities over which it read each resistor's peak, which no
    // figure holds, as what it left out says.
    made.checked_by.get_or_insert_default().activities = report.activities.clone();
    Ok(made)
}

/// What is inconsistent in a resistor current line, beside what every line
/// holds (gate.rs, `consistent`), of what its words or its other structure
/// decide:
///
/// - each item: a resistor's worst at a DC state (`role` "state") held where
///   a figure holds it, unless it says why none does, and its figure not
///   nought; a peak, held by none, carrying no reason or bound of the
///   block's; each in `UNIT`, at its device alone, of no estimate;
/// - its worst, derived again from its held items, of their figure where
///   one is at it, as `resistor_currents_line` derives it from the
///   findings, words and structure; none but on a line of what it measured;
/// - each acceptance's items, reasons and bounds (`acceptance_problems`);
/// - what it left out, as the report says: each reason's resistors, in
///   their order, then, where it read any activity (`CheckedBy.activities`),
///   the peaks over them that no figure holds, each its owner's and its
///   words; no other omission but the spec's refusals; no estimate;
/// - its rating, by its kind of line or by its held items;
/// - what checked it: its source with its kind, then what it measured at
///   the DC states, at its conditions, where it says so; or the count that
///   found nothing at risk; then at most a guideline's purposes.
///
/// What only the report decides (an item's value, figure, ratio, verdict,
/// state, condition, width and reason) its tests hold instead.
pub fn problems(line: &Line) -> Vec<String> {
    let mut found = Vec::new();
    let mut say = |problem: &str| found.push(problem.to_string());
    let shape = shape(line);
    let states: Vec<&Item> = line.items.iter().filter(|i| i.role == STATE).collect();
    for item in &line.items {
        let places = if item.role == STATE && item.accepted_by == INHERITED {
            matches!(
                item.places.as_slice(),
                [place]
                    if place.devices == [item.item.clone()]
                        && place.nets.is_empty()
                        && place.layer.is_empty()
                        && !place.cell.is_empty()
                        && !place.child.is_empty()
                        && place.role.is_empty()
                        && place.drawing.is_empty()
                        && place.x_um.is_none()
                        && place.y_um.is_none()
                        && place.box_nm.is_unset()
            )
        } else {
            item.places == device(&item.item)
        };
        let fine = item.quantity.is_empty()
            && match item.role.as_str() {
                STATE => item.held == figure_holds(&item.unchecked, item.limit),
                PEAK => {
                    !item.held
                        && !item.over
                        && item.accepted_by.is_empty()
                        && item.accepted.is_empty()
                        && item.at_most.is_none()
                }
                _ => false,
            };
        if !fine
            || item.unit != ITEM_UNIT
            || !places
            || item.least
            || item.time_s.is_some()
            || !item.estimate.is_empty()
        {
            say("an item isn't a resistor's as the report gives it");
        }
    }
    // Its worst, of its held items.
    let held: Vec<&&Item> = states.iter().filter(|i| i.held).collect();
    let ratios: Vec<(&str, f64, bool)> = held
        .iter()
        .map(|i| (i.item.as_str(), i.ratio, i.over))
        .collect();
    let derived = if shape == Shape::Measured {
        worst(&ratios).map(|at| {
            at.map(|at| {
                let limits = limits_at(held.iter().map(|i| (i.item.as_str(), i.limit)), &at.items);
                at_worst(&at, &figure_of(&limits))
            })
        })
    } else {
        Ok(None)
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
    acceptance_problems(line, &states, &mut say);
    // What it left out, as the report says: of a line of what it measured,
    // each reason's resistors in their order, then, where it read any
    // activity, the peaks over them; nothing else but the spec's refusals.
    let left: Vec<(&Sentence, &LeftOut)> = line
        .sentences
        .iter()
        .filter_map(|s| match &s.of {
            Some(Says::LeftOut(left)) if left.whose != Whose::SPEC => Some((s, left.as_ref())),
            _ => None,
        })
        .collect();
    let by = checked_by(line);
    let mut expected: Vec<(String, Vec<String>, String)> = Vec::new();
    if shape == Shape::Measured {
        for (why, what) in unchecked_groups(states.iter().copied()) {
            let words = unchecked_words(&what, &why);
            expected.push((why, what, words));
        }
        if !by.activities.is_empty() {
            let why = left
                .last()
                .map(|(_, left)| left.why.clone())
                .unwrap_or_default();
            let words = activities_words(&by.activities, &why);
            expected.push((why, by.activities.clone(), words));
        }
    }
    let alike = match shape {
        Shape::Measured => {
            left.len() == expected.len()
                && left
                    .iter()
                    .zip(&expected)
                    .all(|((s, left), (why, what, words))| {
                        left.whose == Whose::REPORT
                            && left.why == *why
                            && left.what == *what
                            && s.words == *words
                    })
        }
        // An opt-out's reason, the block's or the PDK's, alone.
        Shape::OptedOut => left.len() == 1,
        _ => left.is_empty(),
    };
    if !alike {
        say("what it left out isn't its items' and activities'");
    }
    if !by.estimates.is_empty() {
        say("it names an estimate, which the check holds none of");
    }
    let expected = rating_of(line, shape).unwrap_or_else(|| {
        if held.iter().any(|i| i.over) {
            rated(line, Rating::NOT_OK)
        } else if !held.is_empty() || line.items.is_empty() {
            Rating::OK
        } else if !states.is_empty() {
            UNLISTED
        } else {
            Rating::UNCHECKED
        }
    });
    if !crate::pool_shared::rating_matches(line, expected) {
        say("its rating isn't its items'");
    }
    // What checked it.
    let by = checked_by(line);
    let base = match (shape, by.sources.as_slice()) {
        (Shape::Absent, _) => by.inventory.clone(),
        (_, []) => String::new(),
        (_, [source]) => {
            let mut base = format!(
                "{} ({})",
                qualified(&source.words, source.guideline).0,
                by.kind
            );
            if !by.measured.is_empty() {
                let mut ignored = CheckedBy::default();
                base += &format!(
                    ": {} at {}, at {}",
                    by.measured,
                    hooks(&by.states, &[], &mut ignored),
                    by.conditions
                );
            }
            base
        }
        _ => {
            say("it names more than one source");
            String::new()
        }
    };
    if !by_is(line, &base) {
        say("what checked it isn't its structure's");
    }
    found
}
