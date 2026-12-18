// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The line of the high-voltage wells' check, as table.py writes it
//! (`high_voltage_wells_line`): each net that a well is on, at the supply
//! that the PDK's rule states, against the rule, and the marker over its
//! wells, by the high-voltage wells' test's verdict
//! (`high_voltage_wells_reading::judge`, its marks made on a copy of the
//! report by `apply_marks`, as high_voltage_wells_reading.py makes them on
//! its message).
//!
//! Its items are each net that a well is on, in the report's order. The
//! check is a rule about marking, not a figure: no item is held to one
//! (`held` false, its value, limit, ratio and unit unset). What a view reads
//! of an item: whether the rule reaches its net, `role` "above" where the
//! net is above the rule's voltage (`WellFinding.high`), so that the marker
//! must cover its wells, else "within"; whether it falls short, a well on
//! it unmarked, `over`, at the first such well's corner (`Place.x_um`,
//! `y_um`); its net (`Place.nets`); what the block accepts of it; and, in
//! words, its voltage, the rule's and its wells' counts (`detail`).

use std::collections::HashMap;

use high_voltage_wells_reading::{
    Marks, apply_marks, known_problems_with_section, preflight_with_section,
};
use high_voltage_wells_report_rust_proto::ledare::{HighVoltageWellsReport as Report, WellFinding};
use pool_inheritance::{
    InheritedWellPart, PoolInheritanceInputs, PoolOutcome, inherit_high_voltage_wells,
    well_part_parent_origin_um,
};
use python_format::format_g;
use signoff_table_rust_proto::ledare::signoff::table::{
    CheckedBy, Family, Item, Line, Place, Rating, Sentence, sentence::Of as Says,
};

use crate::accepts::{INHERITED, KNOWN_VIOLATION, absent, listing, opted_out};
use crate::arguments::Block;
use crate::inputs::Listed;
use crate::pool_shared::{
    Shape, acceptance_problems, by_is, checked_by, inherited_sentences, known, rating_of, shape,
};
use crate::words::{WELL, and, code, failing, fails, hooks, line, note, single, title};

#[cfg(test)]
#[path = "high_voltage_wells_tests.rs"]
mod tests;

/// The check's key.
const CHECK: &str = high_voltage_wells_reading::CHECK;

/// Whether the rule reaches a net (`Item.role`): above its voltage, so
/// that the marker must cover its wells, or within it.
pub const ABOVE: &str = "above";
pub const WITHIN: &str = "within";

/// Where a net's wells are: the net, and, where one falls short, the first
/// such well's lower left corner, in µm.
fn places(finding: &WellFinding) -> Vec<Place> {
    vec![Place {
        nets: vec![finding.item.clone()],
        x_um: finding.falls_short.then_some(finding.x_um),
        y_um: finding.falls_short.then_some(finding.y_um),
        ..Place::default()
    }]
}

/// A net's voltage against the rule's, and how many wells it has and how
/// many the marker covers: "3.3 V, above 1.8 V; 2 wells (1 marked)".
fn counted(finding: &WellFinding) -> String {
    let s = if finding.wells == 1 { "" } else { "s" };
    let relation = if finding.high { ABOVE } else { WITHIN };
    format!(
        "{} V, {relation} {} V; {} well{s} ({} marked)",
        format_g(finding.volts),
        format_g(finding.above_v),
        finding.wells,
        finding.marked
    )
}

/// Each item of the line: each net that a well is on, with what the block
/// lists of it by its name, splitting inherited unmarked `WellPart`s into
/// separate `INHERITED` items (alongside a parent-owned item when the same
/// net also has parent-owned unmarked wells).
fn items(
    report: &Report,
    residual: &Report,
    listed: &Listed,
    inherited: &[InheritedWellPart],
) -> Vec<Item> {
    let entries = listed.entries(CHECK);
    let mut inh_by_finding: HashMap<usize, Vec<&InheritedWellPart>> = HashMap::new();
    for inh in inherited {
        inh_by_finding.entry(inh.finding).or_default().push(inh);
    }
    let own_item = |f: &WellFinding| {
        let entry = entries.get(&f.item);
        Item {
            item: f.item.clone(),
            role: if f.high { ABOVE } else { WITHIN }.to_string(),
            over: f.falls_short,
            state: f.state.clone(),
            condition: f.condition.clone(),
            time_s: f.time_s,
            accepted: entry.map(|e| e.why.clone()).unwrap_or_default(),
            accepted_by: entry.map_or(String::new(), |_| KNOWN_VIOLATION.to_string()),
            at_most: entry.and_then(|e| e.at_most),
            places: places(f),
            detail: counted(f),
            ..Item::default()
        }
    };
    let mut found = Vec::new();
    for (f_idx, f) in report.wells.iter().enumerate() {
        let Some(inh_parts) = inh_by_finding.get(&f_idx) else {
            found.push(own_item(f));
            continue;
        };
        if let Some(res_f) = residual.wells.get(f_idx)
            && res_f.falls_short
        {
            found.push(own_item(res_f));
        }
        for inh in inh_parts {
            let (x_um, y_um) = f
                .parts
                .get(inh.part)
                .and_then(well_part_parent_origin_um)
                .unwrap_or((f.x_um, f.y_um));
            found.push(Item {
                item: f.item.clone(),
                role: ABOVE.to_string(),
                over: true,
                state: f.state.clone(),
                condition: f.condition.clone(),
                time_s: f.time_s,
                accepted: String::new(),
                accepted_by: INHERITED.to_string(),
                at_most: None,
                places: vec![Place {
                    nets: vec![f.item.clone()],
                    cell: inh.instance.clone(),
                    child: inh.child.clone(),
                    x_um: Some(x_um),
                    y_um: Some(y_um),
                    ..Place::default()
                }],
                detail: counted(f),
                ..Item::default()
            });
        }
    }
    found
}

/// The nets above the rule's voltage that the marker covers, `covered`, as
/// the line names them: "Every `nwell` on a net above 1.8 V covered: `vdd`".
fn covered_words(well: &str, above: f64, covered: &[String]) -> String {
    let named: Vec<String> = covered.iter().map(|net| code(net)).collect();
    format!(
        "Every {} on a net above {} V covered: {}",
        code(well),
        format_g(above),
        and(&named)
    )
}

/// The high-voltage wells' check's line (`high_voltage_wells_line`): each
/// net that a well is on, at the supply that the PDK's rule states, against
/// the rule, and the marker over its wells. Refused where table.py raises,
/// in Python's words and its order: a mark that the message refuses, the
/// rule's voltage where it doesn't convert to volts (`value_in`'s
/// QuantityError), and what the block lists (`listing`).
pub fn high_voltage_wells_line(
    report: &Report,
    block: &Block,
    listed: &Listed,
) -> Result<Line, String> {
    high_voltage_wells_line_with_inheritance(
        report,
        block,
        listed,
        &PoolInheritanceInputs::default(),
    )
}

/// Like [`high_voltage_wells_line`], applying verified direct-child inheritance
/// via `pool_inheritance::inherit_high_voltage_wells`.
pub fn high_voltage_wells_line_with_inheritance(
    report: &Report,
    block: &Block,
    listed: &Listed,
    inheritance: &PoolInheritanceInputs<'_, Report>,
) -> Result<Line, String> {
    high_voltage_wells_line_with_section(report, block, listed, inheritance, &|_| {
        pool_reading::Section::KnownViolations
    })
}

/// Like [`high_voltage_wells_line_with_inheritance`], naming each item's
/// exceptions section via `section` (`Section::listed` against `PdkList`).
pub fn high_voltage_wells_line_with_section(
    report: &Report,
    block: &Block,
    listed: &Listed,
    inheritance: &PoolInheritanceInputs<'_, Report>,
    section: &pool_reading::CheckSection<'_>,
) -> Result<Line, String> {
    let name = title(CHECK)?;
    let mut report = report.clone();
    let entries = known(listed, CHECK);
    let (verdict, unchecked) = preflight_with_section(
        &report,
        &block.label,
        listed.why_unchecked(CHECK),
        &entries,
        section,
    );
    let mut marks = Marks {
        unchecked,
        ..Marks::default()
    };
    let (problems, outcome) = if let Some(verdict) = verdict {
        (verdict, PoolOutcome::default())
    } else {
        let out = inherit_high_voltage_wells(&report, inheritance);
        let notes = out.notes();
        let (problems, known_marks) =
            known_problems_with_section(&out.residual, &entries, &notes, section);
        marks.known = known_marks;
        (problems, out)
    };
    apply_marks(&mut report, &marks).map_err(|raised| raised.python().1)?;
    let rule = report.rule.as_option().cloned().unwrap_or_default();
    let above = match rule.above.as_option() {
        Some(above) => quantity::value_in(above, "V").map_err(|e| e.to_string())?,
        None => 0.0,
    };
    let mut by = String::new();
    let mut checked = CheckedBy::default();
    if !report.source.is_empty() && report.unchecked.is_empty() && report.error.is_empty() {
        let measured = format!(
            "every {} on a net above {} V covered by {}",
            code(&rule.well),
            format_g(above),
            code(&rule.marker)
        );
        by = format!("{}: {measured}", report.source);
        checked.sources = vec![crate::words::qualified(&report.source, false).1];
        checked.measured = measured;
        if !report.wells.is_empty() && !report.conditions.is_empty() {
            let at = hooks(&report.states, &report.activities, &mut checked);
            by += &format!("; at {at}, at {}", report.conditions);
            checked.conditions = report.conditions.clone();
        }
    }
    let found = items(&report, &outcome.residual, listed, &outcome.inherited);
    let inh_sentences = inherited_sentences(block, &outcome.inherited_children);
    let made = |line: Line| Line {
        family: Family::HIGH_VOLTAGE_WELLS.into(),
        key: CHECK.to_string(),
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
        return Ok(made(opted_out(&name, CHECK, listed, &report.unchecked)));
    }
    if report.well_count == 0 {
        let well = code(WELL);
        return Ok(made(absent(
            &name,
            &format!("Flattened layout: no {well}"),
            &format!("No {well}"),
        )));
    }
    if report.wells.is_empty() {
        let none = note(format!("No {}", code(&rule.well)));
        return Ok(made(single(&name, &by, none, Rating::OK)));
    }
    let high = report.wells.iter().any(|f| f.high);
    let covered: Vec<String> = report
        .wells
        .iter()
        .filter(|f| f.high && !f.falls_short)
        .map(|f| f.item.clone())
        .collect();
    let mut parts: Vec<Sentence> = Vec::new();
    if !high {
        parts.push(note(format!(
            "No {} on a net above {} V",
            code(&rule.well),
            format_g(above)
        )));
    } else if !covered.is_empty() {
        parts.push(note(covered_words(&rule.well, above, &covered)));
    }
    parts.extend(listing(CHECK, listed, &HashMap::new(), false)?);
    parts.extend(inh_sentences);
    let short = report.wells.iter().any(|f| f.falls_short);
    let rating = if short { Rating::NOT_OK } else { Rating::OK };
    Ok(made(line(&name, &by, parts, rating)))
}

/// What is inconsistent in a high-voltage wells' line, beside what every
/// line holds (gate.rs, `consistent`), of what its words or its other
/// structure decide:
///
/// - each item: a net, at itself alone, at a point where it falls short and
///   at none elsewhere, held by no figure, its value, limit, ratio and unit
///   unset, whether the rule reaches it its role, "above" or "within", no
///   least, estimate or reason why none holds it;
/// - each acceptance's items, reasons and bounds (`acceptance_problems`);
/// - its lead, of a line of what it measured: that no net is above the
///   rule's voltage where no item's role says so, the nets above it that the
///   marker covers where any is (`covered_words`' end), else none;
/// - its rating, by its kind of line or by whether an item falls short;
/// - what checked it: its source, then what it measured, then the DC
///   states and activities read, at its conditions, where it says so; or
///   the count that found nothing at risk.
///
/// What only the report decides (an item's voltage, the rule's, whether
/// it is above it or falls short, its counts, state, condition and point)
/// its tests hold instead.
pub fn problems(line: &Line) -> Vec<String> {
    let mut found = Vec::new();
    let mut say = |problem: &str| found.push(problem.to_string());
    let shape = shape(line);
    for item in &line.items {
        let place = match item.places.as_slice() {
            [place] => {
                place.nets == [item.item.clone()]
                    && place.devices.is_empty()
                    && place.layer.is_empty()
                    && if item.accepted_by == INHERITED {
                        !place.cell.is_empty() && !place.child.is_empty()
                    } else {
                        place.cell.is_empty() && place.child.is_empty()
                    }
                    && place.role.is_empty()
                    && place.box_nm.is_unset()
                    && place.x_um.is_some() == item.over
                    && place.y_um.is_some() == item.over
            }
            _ => false,
        };
        let unheld = !item.held
            && item.value == 0.0
            && item.limit == 0.0
            && item.ratio == 0.0
            && item.unit.is_empty();
        if !place
            || !unheld
            || !item.quantity.is_empty()
            || ![ABOVE, WITHIN].contains(&item.role.as_str())
            || item.least
            || !item.estimate.is_empty()
            || !item.unchecked.is_empty()
        {
            say("an item isn't a net's as the report gives it");
        }
    }
    let all: Vec<&Item> = line.items.iter().collect();
    acceptance_problems(line, &all, &mut say);
    let notes: Vec<&str> = line
        .sentences
        .iter()
        .filter(|s| matches!(s.of, Some(Says::Note(_))))
        .map(|s| s.words.as_str())
        .collect();
    if shape == Shape::Measured {
        let covered: Vec<String> = line
            .items
            .iter()
            .filter(|i| i.role == ABOVE && !i.over)
            .map(|i| code(&i.item))
            .collect();
        let lead = match notes.as_slice() {
            [lead] if line.items.is_empty() => lead.starts_with("No "),
            [lead] if !line.items.iter().any(|i| i.role == ABOVE) => lead.starts_with("No "),
            [lead] if !covered.is_empty() => {
                lead.starts_with("Every ")
                    && lead.ends_with(&format!(" covered: {}", and(&covered)))
            }
            [] => line.items.iter().any(|i| i.role == ABOVE) && covered.is_empty(),
            _ => false,
        };
        if !lead {
            say("its lead isn't its items'");
        }
    }
    let expected = rating_of(line, shape).unwrap_or(if line.items.iter().any(|i| i.over) {
        crate::pool_shared::rated(line, Rating::NOT_OK)
    } else {
        Rating::OK
    });
    if !crate::pool_shared::rating_matches(line, expected) {
        say("its rating isn't its items'");
    }
    let by = checked_by(line);
    let base = match (shape, by.sources.as_slice()) {
        (Shape::Absent, _) => by.inventory.clone(),
        (_, []) => String::new(),
        (_, [source]) => {
            let mut base = format!("{}: {}", source.words, by.measured);
            if !by.conditions.is_empty() {
                let mut ignored = CheckedBy::default();
                base += &format!(
                    "; at {}, at {}",
                    hooks(&by.states, &by.activities, &mut ignored),
                    by.conditions
                );
            }
            if source.guideline {
                say("its source is a guideline's, which the line doesn't say");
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
    if !by.estimates.is_empty() {
        say("it names an estimate, which the check holds none of");
    }
    found
}
