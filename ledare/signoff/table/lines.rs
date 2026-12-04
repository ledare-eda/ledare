// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The table's lines on a process, in table.py's order (`lines`): DRC, LVS,
//! matching and its guidance, symmetry, the drops and the gaps held equal,
//! the blocks' fill that gave way under its metal, of a block with a layout, or
//! a line that it has none; each hazard of the
//! catalogue in its order, the voltages' five rows in the voltages' place;
//! the spec, or a line that the block has none; then, of a block with a
//! layout, the guideline deck's outputs, G13's lines, the rows' and the
//! guidelines that only a spec's limit holds.
//!
//! Each place is a `Slot`: what kind of line it is, its key and its part,
//! and the line that its family's port composed, which `Slot::line` takes
//! as table.py's `lines` does its families' lines: a guideline's Not OK
//! made Not followed, the flags that the heading reads set from what its
//! rating rests on (`heading::marked`), and a line rated Unlisted kept as
//! one, which the table neither lists nor counts. Every family is ported
//! (MRs 4 to 13): a hazard's line, in the hazard loop, which the loop makes
//! a guideline's where the answer says so (`as_guideline`) before
//! `Slot::line`; and a check of the electromigration check's pool, its arm
//! of `own` (proposals/done/signoff_table_in_rust.md, "MRs 4 to 13: the
//! families").
//!
//! The refusals of a report that the block has but its arguments don't
//! name are table.py's (`need`), at its places, so that the first refusal
//! is the Python's.

use std::collections::{HashMap, HashSet};

use catalogue::{Answer, hazards, read as read_catalogue, source_of};
use list_rust_proto::ledare::{
    CheckBasis, CheckOmission, CheckToolShape, PdkList, SpecHeldPurposeKind, SpecHeldPurposeSource,
    check_entry::Kind as CheckKind,
};
use rules_rust_proto::drc::{GuidelinePurpose, PurposeAttribution, PurposeSource};
use signoff_rust_proto::ledare::{Omission, Signoff, SpecHeldGuideline};
use signoff_table_rust_proto::ledare::signoff::table::{
    Basis, Family, Item, Line, Purpose, Rating, UnimplementedEntry,
};

use crate::arguments::Block;
use crate::deck_guidelines::{intent_scope, package_guidelines, package_of, scoped};
use crate::diode_bias::diode_bias_line;
use crate::drc::{deck_line, drc_line_with_omissions, drc_verdict};
use crate::electromigration::electromigration_line;
use crate::fill::{fill_mirrored_line, fill_removed_line};
use crate::heading::marked;
use crate::high_voltage_wells::high_voltage_wells_line;
use crate::hot_carriers::hot_carriers_line;
use crate::inputs::{ProcessInputs, Reports};
use crate::matching::matching_lines_with_list;
use crate::poly::poly_currents_line;
use crate::relaxed::{G13, ROWS, g13_line, gaps_alike_line, rows_line};
use crate::resistor_currents::resistor_currents_line;
use crate::signoff::{signoff_line, unanswered_line};
use crate::spec::spec_line;
use crate::spec_held::spec_held_lines;
use crate::symmetry::symmetry_lines;
use crate::voltages::voltages_lines;
use crate::words::{UNLISTED, and, capitalize, failing, note, purposes, single, title};

#[cfg(test)]
#[path = "lines_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "whole_table_tests.rs"]
pub(crate) mod whole_table_tests;

/// What a slot holds: its family's line, listed, or Unlisted, which the
/// table neither lists nor counts.
#[derive(Clone, Debug, PartialEq)]
pub enum Composed {
    Listed(Box<Line>),
    Unlisted,
}

/// A place of the table's lines on a process: its family, key, part and
/// check, listed or not, and what its family composed.
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub family: Family,
    pub key: String,
    pub basis: Basis,
    pub check: String,
    pub composed: Composed,
}

impl Slot {
    /// A line's slot, as table.py's `lines` takes a family's line: in the
    /// Guidelines part, Not OK is Not followed; the flags that the heading
    /// and the introduction read are set from what its rating rests on
    /// (`heading::marked`), here alone, so that no family sets them; a line
    /// rated Unlisted (`words::UNLISTED`) is held as one, no row; and each
    /// item names the sentence that accepts it (`accepts::link`), here alone
    /// too.
    pub fn line(mut line: Line) -> Slot {
        let basis = line.basis.as_known().unwrap_or_default();
        if basis == Basis::GUIDELINE && line.rating.as_known() == Some(Rating::NOT_OK) {
            line.rating = Rating::NOT_FOLLOWED.into();
        }
        marked(&mut line);
        // Each item names the sentence that accepts it.
        let line = crate::accepts::link(line);
        Slot {
            family: line.family.as_known().unwrap_or_default(),
            key: line.key.clone(),
            basis,
            check: line.check.clone(),
            composed: if line.rating.as_known() == Some(UNLISTED) {
                Composed::Unlisted
            } else {
                Composed::Listed(Box::new(line))
            },
        }
    }

    /// The line, where it has a row.
    pub fn listed(&self) -> Option<&Line> {
        match &self.composed {
            Composed::Listed(line) => Some(line.as_ref()),
            Composed::Unlisted => None,
        }
    }
}

/// Whether `reports` carries a pool check report for `hazard`.
fn has_own_report(hazard: &str, reports: &Reports) -> bool {
    match hazard {
        "electromigration" => reports.electromigration.is_some(),
        "resistor_currents" => reports.resistor_currents.is_some(),
        "preferred_resistor_currents" => reports.preferred_resistor_currents.is_some(),
        "high_voltage_wells" => reports.high_voltage_wells.is_some(),
        "poly_currents" => reports.poly_currents.is_some(),
        "narrow_poly" => reports.narrow_poly.is_some(),
        "hot_carriers" => reports.hot_carriers.is_some(),
        "diode_bias" => reports.diode_bias.is_some(),
        _ => false,
    }
}

/// Convert omissions from a `PdkList` entry into the `Omission` messages
/// that `drc` and `matching` format.
fn omissions_from_list(omissions: &[CheckOmission]) -> Vec<Omission> {
    omissions
        .iter()
        .map(|o| Omission {
            what: o.what.clone(),
            reason: o.reason.clone(),
            guideline: o.guideline,
            ..Omission::default()
        })
        .collect()
}

/// Omissions recorded on `PdkList` for Ledare's invariant `matching` check.
fn matching_omissions_from_list(list: &PdkList) -> Vec<Omission> {
    list.invariant_left_out
        .iter()
        .find(|entry| entry.key == "matching")
        .map(|entry| omissions_from_list(&entry.left_out))
        .unwrap_or_default()
}

fn purpose_kind_from_list(kind: Option<SpecHeldPurposeKind>) -> GuidelinePurpose {
    match kind {
        Some(SpecHeldPurposeKind::SPEC_HELD_PURPOSE_MANUFACTURING_YIELD) => {
            GuidelinePurpose::manufacturing_yield
        }
        Some(SpecHeldPurposeKind::SPEC_HELD_PURPOSE_MATCHING_VARIATION) => {
            GuidelinePurpose::matching_variation
        }
        Some(SpecHeldPurposeKind::SPEC_HELD_PURPOSE_ELECTRICAL_PERFORMANCE) => {
            GuidelinePurpose::electrical_performance
        }
        Some(SpecHeldPurposeKind::SPEC_HELD_PURPOSE_RELIABILITY) => GuidelinePurpose::reliability,
        Some(SpecHeldPurposeKind::SPEC_HELD_PURPOSE_RF_NOISE) => GuidelinePurpose::rf_noise,
        Some(SpecHeldPurposeKind::SPEC_HELD_PURPOSE_OTHER) => GuidelinePurpose::other_purpose,
        _ => GuidelinePurpose::purpose_unspecified,
    }
}

fn purpose_source_from_list(source: Option<SpecHeldPurposeSource>) -> PurposeSource {
    match source {
        Some(SpecHeldPurposeSource::SPEC_HELD_PURPOSE_SOURCE_STATED) => PurposeSource::stated,
        Some(SpecHeldPurposeSource::SPEC_HELD_PURPOSE_SOURCE_PACKAGE_READING) => {
            PurposeSource::package_reading
        }
        _ => PurposeSource::purpose_source_unspecified,
    }
}

/// Convert `SpecHeldCheck` entries from `PdkList` into the
/// `SpecHeldGuideline` messages that `spec_held_lines` reads.
fn spec_held_from_list(list: &PdkList) -> Vec<SpecHeldGuideline> {
    list.checks
        .iter()
        .filter_map(|entry| match entry.kind.as_ref()? {
            CheckKind::SpecHeld(spec_held) => Some(SpecHeldGuideline {
                holds: spec_held.holds,
                title: entry.title.clone(),
                source: spec_held.source.clone(),
                ledger_key: spec_held.ledger_key.clone(),
                purposes: spec_held
                    .purposes
                    .iter()
                    .map(|p| PurposeAttribution {
                        purpose: purpose_kind_from_list(p.purpose.as_known()).into(),
                        source: purpose_source_from_list(p.source.as_known()).into(),
                        reason: p.reason.clone(),
                        manual_words: p.manual_words.clone(),
                        ..PurposeAttribution::default()
                    })
                    .collect(),
                ..SpecHeldGuideline::default()
            }),
            _ => None,
        })
        .collect()
}

/// The line of a block without a layout (`lines`): Unchecked, as the block
/// leaves its layout's checks out.
pub fn layout_line() -> Line {
    let result = "None, so DRC, LVS and every check of a layout don't apply";
    Line {
        family: Family::LAYOUT.into(),
        key: "layout".to_string(),
        ..single("Layout", "", note(result), Rating::UNCHECKED)
    }
}

/// LVS (`lvs_line`): whether the layout's devices, sizes, connections and
/// bodies are the schematic's, as its test holds them; each size that
/// differs an item, which falls short.
pub fn lvs_line(report: &lvs_report_rust_proto::ledare::LvsReport) -> Line {
    let by = "Magic's extraction, compared with the schematic by netgen";
    let made = if report.netlists_match && report.properties_match {
        let result = "Devices, sizes, connections and bodies match";
        single("LVS", by, note(result), Rating::OK)
    } else {
        let mut problems = vec![report.result.clone()];
        if !report.properties_match {
            problems.push("device sizes differ".to_string());
        }
        problems.extend(report.unlike_sizes.iter().cloned());
        Line {
            items: report
                .unlike_sizes
                .iter()
                .map(|size| Item {
                    item: size.clone(),
                    detail: size.clone(),
                    over: true,
                    ..Default::default()
                })
                .collect(),
            ..failing("LVS", by, &problems)
        }
    };
    Line {
        family: Family::LVS.into(),
        key: "lvs".to_string(),
        ..made
    }
}

/// The line of a block without a spec (`lines`): Unchecked, as nothing
/// judges it.
pub fn no_spec_line() -> Line {
    let result = "None: nothing judges the block, so no other block can use it";
    Line {
        family: Family::SPEC.into(),
        key: "spec".to_string(),
        ..single("Spec", "", note(result), Rating::UNCHECKED)
    }
}

/// The line of a hazard that the PDK's descriptor doesn't answer (`lines`):
/// Unsupported, as `DescriptorTest` refuses it.
pub fn unanswered_by_descriptor(hazard: &str) -> Result<Line, String> {
    let result = "Unanswered by the PDK's descriptor";
    Ok(Line {
        family: Family::UNANSWERED.into(),
        key: hazard.to_string(),
        ..single(&title(hazard)?, "", note(result), Rating::UNSUPPORTED)
    })
}

/// The report of `check`, or table.py's refusal of a check that the block
/// has without one (`need`).
fn need<'a, T>(found: &'a Option<T>, check: &str) -> Result<&'a T, String> {
    found
        .as_ref()
        .ok_or_else(|| format!("no report of {check}"))
}

/// The line of a check of the electromigration check's pool, `hazard`, as
/// table.py's `own[hazard]()` makes it where `lines` calls it: its report
/// refused where the block lacks it (`need`), then its family's line (MR
/// 12's: both resistor currents, the high-voltage wells, hot carriers and
/// diode bias; MR 13's: electromigration, poly currents and narrow poly).
/// None of a hazard that isn't one of the pool's (`OWN`).
fn own(hazard: &str, block: &Block, inputs: &ProcessInputs) -> Result<Option<Line>, String> {
    let reports = &inputs.reports;
    Ok(Some(match hazard {
        "electromigration" => {
            let report = need(&reports.electromigration, "electromigration")?;
            let answer = &inputs.answers.electromigration;
            electromigration_line(
                report,
                &answer.source,
                answer.guideline,
                &inputs.listed,
                block,
            )?
        }
        "resistor_currents" => {
            let report = need(&reports.resistor_currents, "resistor_currents")?;
            resistor_currents_line(
                report,
                block,
                &inputs.listed,
                resistor_currents_reading::CHECK,
            )?
        }
        "preferred_resistor_currents" => {
            let report = need(
                &reports.preferred_resistor_currents,
                "preferred_resistor_currents",
            )?;
            resistor_currents_line(
                report,
                block,
                &inputs.listed,
                resistor_currents_reading::PREFERRED,
            )?
        }
        "high_voltage_wells" => {
            let report = need(&reports.high_voltage_wells, "high_voltage_wells")?;
            high_voltage_wells_line(report, block, &inputs.listed)?
        }
        "poly_currents" => {
            let report = need(&reports.poly_currents, "poly_currents")?;
            poly_currents_line(report, &inputs.listed, block, "poly_currents")?
        }
        "narrow_poly" => {
            let report = need(&reports.narrow_poly, "narrow_poly")?;
            poly_currents_line(report, &inputs.listed, block, "narrow_poly")?
        }
        "hot_carriers" => {
            let report = need(&reports.hot_carriers, "hot_carriers")?;
            hot_carriers_line(report, block, &inputs.listed)?
        }
        "diode_bias" => {
            let report = need(&reports.diode_bias, "diode_bias")?;
            diode_bias_line(report, block, &inputs.listed)?
        }
        _ => return Ok(None),
    }))
}

/// The purposes that `lines` names after the "What checked it" of a hazard
/// that the PDK's answer makes a guideline (`lines`' `purposes`), each in
/// words.
const PURPOSES: [(&str, &[&str]); 14] = [
    ("well_bias", &["reliability"]),
    ("tap_contacts", &["reliability"]),
    (
        "preferred_resistor_currents",
        &["reliability", "electrical performance"],
    ),
    ("narrow_poly", &["electrical performance"]),
    ("hot_carriers", &["reliability"]),
    ("redundant_cuts", &["manufacturing yield", "reliability"]),
    (
        "matched_cuts",
        &["matching variation", "electrical performance"],
    ),
    ("mos_capacitor_area", &["manufacturing yield"]),
    ("speed_critical_fanout", &["reliability"]),
    ("butted_taps", &["reliability"]),
    ("source_tap_distance", &["reliability"]),
    ("guard_rings", &["reliability"]),
    ("u_shaped_diffusion", &["manufacturing yield"]),
    ("routing_over_resistors", &["electrical performance"]),
];

/// The line of `hazard`, whose answer in `answers` makes it a guideline
/// (`answer.guideline`), as table.py's `lines` makes every hazard's line
/// so, whichever family composed it: in the Guidelines part, and its
/// purposes after its "What checked it", "<by>; for <purposes>", or "For
/// <purposes>" capitalized as Python's `str.capitalize` writes it where it
/// has none, a purpose not stated as it is; its purposes the answer's own
/// of contact coverage where it gives any (`_purposes`), else `PURPOSES`'.
/// Its Not OK is made Not followed by `Slot::line`, which takes every
/// guideline's so. Refused where `_purposes` raises, or of words that
/// `capitalize` doesn't write.
pub fn as_guideline(hazard: &str, answers: &Signoff, mut line: Line) -> Result<Line, String> {
    let (purpose, structure) = match answers.contact_coverage.as_option() {
        Some(coverage) if hazard == "contact_coverage" && !coverage.purposes.is_empty() => {
            purposes(&coverage.purposes)?
        }
        _ => PURPOSES
            .iter()
            .find(|(key, _)| *key == hazard)
            .map(|(_, names)| {
                let structure = names
                    .iter()
                    .map(|name| Purpose {
                        words: (*name).to_string(),
                        ..Purpose::default()
                    })
                    .collect();
                (and(names), structure)
            })
            .unwrap_or_default(),
    };
    if !purpose.is_empty() {
        let suffix = if purpose.starts_with("purpose not stated") {
            purpose
        } else {
            format!("for {purpose}")
        };
        line.by = if line.by.is_empty() {
            capitalize(&suffix)?
        } else {
            format!("{}; {suffix}", line.by)
        };
        line.checked_by.get_or_insert_default().purposes = structure;
    }
    line.basis = Basis::GUIDELINE.into();
    Ok(line)
}

/// Apply `PdkList`'s title prefix to a voltage row (`"<title>: <part>"`).
fn titled_voltage_line(mut line: Line, check_title: &str) -> Line {
    if !check_title.is_empty() && !line.part.is_empty() {
        line.check = format!("{check_title}: {}", line.part);
    }
    line
}

/// Every place of the table's lines on a process, in the PDK list's order.
pub fn slots(block: &Block, inputs: &ProcessInputs) -> Result<Vec<Slot>, String> {
    let reports = &inputs.reports;
    let mut found: Vec<Slot> = Vec::new();
    let catalogue = read_catalogue(&inputs.answers_bytes)
        .ok_or("the PDK's answers don't decode as its catalogue")?;
    let answers_by_key: HashMap<&str, Option<Answer<'_>>> =
        hazards(&catalogue).into_iter().collect();
    let listed_tool_keys: HashSet<&str> = inputs
        .list
        .checks
        .iter()
        .filter(|entry| matches!(entry.kind, Some(CheckKind::Tool(_))))
        .map(|entry| entry.key.as_str())
        .collect();
    // Keep full catalogue deck ownership through classification so rules owned
    // by a decked hazard that the PDK's list omits (such as `antenna`) do not
    // fall back onto `drc`; findings of omitted checks are dropped by simply
    // emitting no slot for them.
    let decked = catalogue::decked(&catalogue);
    let drc_first = inputs
        .list
        .checks
        .first()
        .is_some_and(|e| e.key == "drc" && matches!(e.kind, Some(CheckKind::Tool(_))));
    let has_drc_tool = inputs.list.checks.iter().any(|entry| {
        matches!(
            &entry.kind,
            Some(CheckKind::Tool(tool))
                if tool.shape.as_known() == Some(CheckToolShape::CHECK_TOOL_SHAPE_DRC)
        )
    });
    let mut verdict = Vec::new();
    if block.layout {
        if has_drc_tool {
            let drc = need(&reports.drc, "drc")?;
            // DRC's verdict before the lines, as table.py computes it.
            verdict = drc_verdict(drc, &decked, &inputs.listed, &reports.drc_rules)?;
        }
        if drc_first && let Some(entry) = inputs.list.checks.first() {
            let drc = need(&reports.drc, "drc")?;
            let mut line = drc_line_with_omissions(
                drc,
                &decked,
                &omissions_from_list(&entry.left_out),
                &inputs.listed,
                &verdict,
            )?;
            if !entry.title.is_empty() {
                line.check = entry.title.clone();
            }
            if entry.basis.as_known() == Some(CheckBasis::CHECK_BASIS_GUIDELINE) {
                line = as_guideline(&entry.key, &inputs.answers, line)?;
            }
            found.push(Slot::line(line));
        }
        let lvs = lvs_line(need(&reports.lvs, "lvs")?);
        found.push(Slot::line(lvs));
        let matching = need(&reports.matching, "matching")?;
        let matching_omissions = matching_omissions_from_list(&inputs.list);
        for line in matching_lines_with_list(
            matching,
            &inputs.answers,
            &matching_omissions,
            &inputs.list.guideline_matching_rules,
            &inputs.listed,
            block,
        )? {
            found.push(Slot::line(line));
        }
        let (symmetry, drops) =
            symmetry_lines(need(&reports.symmetry, "symmetry")?, &inputs.listed)?;
        found.push(Slot::line(symmetry));
        found.push(Slot::line(drops));
        if let Some(signoff) = &reports.signoff {
            found.push(Slot::line(gaps_alike_line(signoff)));
            found.push(Slot::line(fill_removed_line(signoff)));
            found.push(Slot::line(fill_mirrored_line(signoff)));
        }
    } else {
        found.push(Slot::line(layout_line()));
    }

    for entry in &inputs.list.checks {
        let hazard = entry.key.as_str();
        if matches!(entry.kind, Some(CheckKind::SpecHeld(_))) {
            continue;
        }
        if hazard == "drc" && block.layout && drc_first {
            continue;
        }
        let is_guideline = entry.basis.as_known() == Some(CheckBasis::CHECK_BASIS_GUIDELINE);
        let answer = answers_by_key.get(hazard).and_then(|a| a.as_ref());
        let mut line = match &entry.kind {
            Some(CheckKind::SpecHeld(_)) => continue,
            Some(CheckKind::Unimplemented(unimpl)) => {
                if !answers_by_key.contains_key(hazard) {
                    // No unimplemented entry ever renders as a row among
                    // findings; it is carried in `ProcessTable.unimplemented`
                    // for the folded bottom section.
                    continue;
                }
                if hazard == "voltages" && block.layout && reports.voltages.is_some() {
                    let report = need(&reports.voltages, "voltages")?;
                    let circuit = reports.circuit.as_ref();
                    for line in voltages_lines(report, block, &inputs.listed, circuit)? {
                        let kept = line.result.starts_with("Fails: ");
                        let rating = if kept { line.rating } else { UNLISTED.into() };
                        let mut line = titled_voltage_line(Line { rating, ..line }, &entry.title);
                        if is_guideline {
                            line = as_guideline(hazard, &inputs.answers, line)?;
                        }
                        found.push(Slot::line(line));
                    }
                    continue;
                }
                let mine = if block.layout && has_own_report(hazard, reports) {
                    own(hazard, block, inputs)?
                } else {
                    None
                };
                unanswered_line(hazard, &unimpl.reason, mine, &inputs.listed, &inputs.pdk)?
            }
            Some(CheckKind::Tool(_)) if !block.layout => continue,
            Some(CheckKind::Tool(tool)) => {
                if hazard == "drc" {
                    let drc = need(&reports.drc, "drc")?;
                    drc_line_with_omissions(
                        drc,
                        &decked,
                        &omissions_from_list(&entry.left_out),
                        &inputs.listed,
                        &verdict,
                    )?
                } else if hazard == "voltages" {
                    let report = need(&reports.voltages, "voltages")?;
                    let circuit = reports.circuit.as_ref();
                    for line in voltages_lines(report, block, &inputs.listed, circuit)? {
                        let mut line = titled_voltage_line(line, &entry.title);
                        if is_guideline {
                            line = as_guideline(hazard, &inputs.answers, line)?;
                        }
                        found.push(Slot::line(line));
                    }
                    continue;
                } else {
                    match tool.shape.as_known() {
                        Some(CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK) => {
                            own(hazard, block, inputs)?
                                .ok_or_else(|| format!("no line of the pool's check {hazard}"))?
                        }
                        Some(CheckToolShape::CHECK_TOOL_SHAPE_DRC) => {
                            let drc = need(&reports.drc, "drc")?;
                            let answer = answer.ok_or("a deck's hazard without an answer")?;
                            deck_line(hazard, answer, drc, &decked, &inputs.listed, &verdict)?
                        }
                        Some(CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF) => {
                            if answer.and_then(|a| a.member).is_none() {
                                unanswered_by_descriptor(hazard)?
                            } else {
                                let report = need(&reports.signoff, "signoff")?;
                                let (source, guideline) = answer.map_or(("", false), source_of);
                                signoff_line(
                                    hazard,
                                    source,
                                    guideline,
                                    report,
                                    &inputs.listed,
                                    block,
                                )?
                            }
                        }
                        _ => return Err(format!("check {hazard} has no tool shape")),
                    }
                }
            }
            None => unanswered_by_descriptor(hazard)?,
        };
        if !entry.title.is_empty() {
            line.check = entry.title.clone();
        }
        if is_guideline {
            line = as_guideline(hazard, &inputs.answers, line)?;
        }
        found.push(Slot::line(line));
    }

    if block.spec {
        let spec = spec_line(
            &reports.spec,
            &reports.postlayout,
            &inputs.listed,
            block.layout,
        )?;
        found.push(Slot::line(spec));
    } else {
        found.push(Slot::line(no_spec_line()));
    }

    if block.layout {
        let accepted = inputs.declines.clone()?;
        let package = package_of(&inputs.answers);
        if listed_tool_keys.contains("matched_cuts")
            && let (Some(drc), Some(signoff)) = (reports.drc.as_ref(), reports.signoff.as_ref())
            && let Some(scope) = intent_scope(drc, signoff, &package.matched)?
        {
            for slot in &mut found {
                if let Composed::Listed(line) = &mut slot.composed {
                    **line = scoped((**line).clone(), &scope);
                }
            }
        }
        if has_drc_tool {
            let drc = need(&reports.drc, "drc")?;
            for line in package_guidelines(drc, &accepted, &package, reports.signoff.as_ref())? {
                found.push(Slot::line(line));
            }
        }
        if let Some(rules) = inputs.descriptor.layout.as_option() {
            let g13 = [
                (
                    rules.relaxed_line_width_percent,
                    &rules.relaxed_line_width_source,
                ),
                (rules.relaxed_end_cap_percent, &rules.relaxed_end_cap_source),
                (
                    rules.relaxed_enclosure_percent,
                    &rules.relaxed_enclosure_source,
                ),
                (rules.relaxed_space_percent, &rules.relaxed_space_source),
            ];
            for (of, (percent, source)) in G13.iter().zip(g13) {
                if let Some(percent) = percent {
                    let signoff = need(&reports.signoff, "signoff")?;
                    let made = g13_line(signoff, &accepted, percent, source, of.kind)?;
                    found.push(Slot::line(made));
                }
            }
            let rows = [
                (
                    rules.relaxed_poly_to_diffusion_percent,
                    &rules.relaxed_poly_to_diffusion_source,
                ),
                (rules.relaxed_step_percent, &rules.relaxed_step_source),
            ];
            for ((layer, _, _, _), (percent, source)) in ROWS.iter().zip(rows) {
                if let Some(percent) = percent {
                    let signoff = need(&reports.signoff, "signoff")?;
                    found.push(Slot::line(rows_line(signoff, percent, source, layer)?));
                }
            }
        }
        let spec_held = spec_held_from_list(&inputs.list);
        if !spec_held.is_empty() {
            let held = spec_held_lines(
                &spec_held,
                need(&reports.circuit, "circuit")?,
                &inputs.descriptor,
                &reports.spec,
                &reports.postlayout,
                &inputs.listed,
                block.spec,
            )?;
            found.extend(held.into_iter().map(Slot::line));
        }
    }
    Ok(found)
}

/// Every unimplemented check entry declared on `inputs.list` that applies to
/// `block` (skipping `reads_layout` entries when `block.layout` is false), in
/// `PdkList` order, for the closed bottom section of the sign-off table and
/// view.
pub fn unimplemented_entries(
    block: &Block,
    inputs: &ProcessInputs,
) -> Result<Vec<UnimplementedEntry>, String> {
    let mut out = Vec::new();
    for entry in &inputs.list.checks {
        let Some(CheckKind::Unimplemented(unimpl)) = &entry.kind else {
            continue;
        };
        if !block.layout && entry.reads_layout {
            continue;
        }
        let check = if entry.title.is_empty() {
            title(&entry.key)?
        } else {
            entry.title.clone()
        };
        out.push(UnimplementedEntry {
            key: entry.key.clone(),
            check,
            reason: unimpl.reason.clone(),
            ..Default::default()
        });
    }
    Ok(out)
}
