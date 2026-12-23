// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The table's lines on a process, in table.py's order (`lines`): DRC, LVS,
//! matching and its guidance, symmetry, the drops and the gaps held equal,
//! the blocks' fill that gave way under its metal, of a block with a layout, or
//! a line that it has none; each entry of the PDK's list in its order, the
//! voltages' five rows in the voltages' place;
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

use std::collections::HashSet;

use cell_rust_proto::ledare::RelaxedKind;
use guidelines::{RELAXED_SPECS, ROWS_SPECS, RowsKind};
use list_rust_proto::ledare::{
    CheckBasis, CheckEntry, CheckOmission, CheckToolShape, PdkList, SpecHeldPurposeKind,
    SpecHeldPurposeSource, check_entry::Kind as CheckKind,
};
use rules_rust_proto::drc::{GuidelinePurpose, PurposeAttribution, PurposeSource};
use signoff_rust_proto::ledare::{Omission, SpecHeldGuideline};
use signoff_table_rust_proto::ledare::signoff::table::{
    Basis, Family, Item, Line, Purpose, Rating, UnimplementedEntry, note::Kind as NoteKind,
    sentence::Of as Says,
};
use signoff_tool_rust_proto::ledare::SignoffToolConfig;

use crate::arguments::Block;
use crate::deck_guidelines::{
    intent_scope_and_disagreements, package_guidelines_with_inheritance, package_of, scoped,
};
use crate::diode_bias::diode_bias_line_with_section;
use crate::drc::{deck_line, drc_line_with_omissions, drc_verdict};
use crate::electromigration::electromigration_line_with_section;
use crate::fill::{fill_mirrored_line, fill_removed_line};
use crate::heading::marked;
use crate::high_voltage_wells::high_voltage_wells_line_with_section;
use crate::hot_carriers::hot_carriers_line_with_section;
use crate::inputs::ProcessInputs;
use crate::matching::matching_lines_with_list;
use crate::poly::poly_currents_line_with_section;
use crate::relaxed::{g13_line_with_inheritance, gaps_alike_line, rows_line};
use crate::resistor_currents::resistor_currents_line_with_section;
use crate::signoff::{Section, signoff_line_with_inheritance_and_problems};
use crate::spec::spec_line;
use crate::spec_held::spec_held_lines;
use crate::symmetry::{coupling_placement_line, symmetry_lines};
use crate::voltages::voltages_lines_with_section;
use crate::words::{
    UNLISTED, and, capitalize, failing, note, purpose_name, purposes, single, title,
};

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
    pub fn line(line: Line) -> Slot {
        Self::from_line(line, None, true)
    }

    /// Like [`Slot::line`], setting the line's bound kind authoritatively from
    /// its `PdkList` `entry`.
    pub fn line_for(
        line: Line,
        entry: Option<&CheckEntry>,
        convert_guideline_not_ok: bool,
    ) -> Slot {
        Self::from_line(line, entry, convert_guideline_not_ok)
    }

    fn from_line(
        mut line: Line,
        entry: Option<&CheckEntry>,
        convert_guideline_not_ok: bool,
    ) -> Slot {
        let basis = line.basis.as_known().unwrap_or_default();
        if convert_guideline_not_ok
            && basis == Basis::GUIDELINE
            && line.rating.as_known() == Some(Rating::NOT_OK)
        {
            line.rating = Rating::NOT_FOLLOWED.into();
        }
        marked(&mut line);
        // Each item names the sentence that accepts it.
        let line = match entry {
            Some(_) => crate::accepts::link_for(line, entry),
            None => crate::accepts::link(line),
        };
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
/// differs, and each warning of the extraction's, an item, which falls
/// short.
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
        let mut found = report.unlike_sizes.clone();
        found.extend(
            (report.warnings.iter())
                .map(layout_reading::extraction_warning)
                .map(|warning| format!("the extraction warns of {warning}")),
        );
        problems.extend(found.iter().cloned());
        Line {
            items: found
                .into_iter()
                .map(|item| Item {
                    detail: item.clone(),
                    item,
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

/// Builds `GuidelineInheritanceInputs` for package-deck guideline and G13
/// inheritance from the parent's `self_inputs` and loaded direct child
/// baselines on this process.
fn guideline_inheritance_for(inputs: &ProcessInputs) -> guidelines::GuidelineInheritanceInputs<'_> {
    guidelines::GuidelineInheritanceInputs {
        self_inputs: inputs.self_inputs.as_ref(),
        children: inputs
            .child_baselines
            .iter()
            .map(|cb| guidelines::GuidelineChildBaseline {
                field: cb.field.as_str(),
                target: cb.target.as_str(),
                inputs: &cb.inputs,
                drc: cb.drc.as_ref(),
                signoff: cb.signoff.as_ref(),
            })
            .collect(),
    }
}

/// Builds `PoolInheritanceInputs` for one pool report type `R` from the
/// parent's `SignoffReport.tested_children`, `self_inputs`, and loaded child
/// baselines on this process.
fn pool_inheritance_for<'a, R>(
    inputs: &'a ProcessInputs,
    pick: impl Fn(&'a crate::inputs::ChildBaselineInputs) -> Option<&'a R>,
) -> pool_inheritance::PoolInheritanceInputs<'a, R> {
    let tested_children = inputs
        .reports
        .signoff
        .as_ref()
        .map_or(&[][..], |r| r.tested_children.as_slice());
    pool_inheritance::PoolInheritanceInputs {
        tested_children,
        self_inputs: inputs.self_inputs.as_ref(),
        children: inputs
            .child_baselines
            .iter()
            .filter_map(|cb| {
                Some(pool_inheritance::PoolChildBaseline {
                    field: cb.field.as_str(),
                    target: cb.target.as_str(),
                    inputs: &cb.inputs,
                    report: pick(cb)?,
                })
            })
            .collect(),
    }
}

/// The line of a check of the electromigration check's pool, `hazard`, as
/// table.py's `own[hazard]()` makes it where `lines` calls it: its report
/// refused where the block lacks it (`need`), then its family's line (MR
/// 12's: both resistor currents, the high-voltage wells, hot carriers and
/// diode bias; MR 13's: electromigration, poly currents and narrow poly).
/// None of a hazard that isn't one of the pool's (`OWN`).
fn own(entry: &CheckEntry, block: &Block, inputs: &ProcessInputs) -> Result<Option<Line>, String> {
    let hazard = entry.key.as_str();
    let reports = &inputs.reports;
    let section = |item: &str| Section::listed(entry, item);
    Ok(Some(match hazard {
        "electromigration" => {
            let report = need(&reports.electromigration, "electromigration")?;
            let limits = &inputs.electromigration;
            let inh = pool_inheritance_for(inputs, |cb| cb.electromigration.as_ref());
            electromigration_line_with_section(
                report,
                &limits.source,
                limits.guideline,
                &inputs.listed,
                block,
                &inh,
                &section,
            )?
        }
        "resistor_currents" => {
            let report = need(&reports.resistor_currents, "resistor_currents")?;
            let inh = pool_inheritance_for(inputs, |cb| cb.resistor_currents.as_ref());
            resistor_currents_line_with_section(
                report,
                block,
                &inputs.listed,
                resistor_currents_reading::CHECK,
                &inh,
                &section,
            )?
        }
        "preferred_resistor_currents" => {
            let report = need(
                &reports.preferred_resistor_currents,
                "preferred_resistor_currents",
            )?;
            let inh = pool_inheritance_for(inputs, |cb| cb.preferred_resistor_currents.as_ref());
            resistor_currents_line_with_section(
                report,
                block,
                &inputs.listed,
                resistor_currents_reading::PREFERRED,
                &inh,
                &section,
            )?
        }
        "high_voltage_wells" => {
            let report = need(&reports.high_voltage_wells, "high_voltage_wells")?;
            let inh = pool_inheritance_for(inputs, |cb| cb.high_voltage_wells.as_ref());
            high_voltage_wells_line_with_section(report, block, &inputs.listed, &inh, &section)?
        }
        "poly_currents" => {
            let report = need(&reports.poly_currents, "poly_currents")?;
            let inh = pool_inheritance_for(inputs, |cb| cb.poly_currents.as_ref());
            poly_currents_line_with_section(
                report,
                &inputs.listed,
                block,
                "poly_currents",
                &inh,
                &section,
            )?
        }
        "narrow_poly" => {
            let report = need(&reports.narrow_poly, "narrow_poly")?;
            let inh = pool_inheritance_for(inputs, |cb| cb.narrow_poly.as_ref());
            poly_currents_line_with_section(
                report,
                &inputs.listed,
                block,
                "narrow_poly",
                &inh,
                &section,
            )?
        }
        "hot_carriers" => {
            let report = need(&reports.hot_carriers, "hot_carriers")?;
            let inh = pool_inheritance_for(inputs, |cb| cb.hot_carriers.as_ref());
            hot_carriers_line_with_section(report, block, &inputs.listed, &inh, &section)?
        }
        "diode_bias" => {
            let report = need(&reports.diode_bias, "diode_bias")?;
            diode_bias_line_with_section(report, block, &inputs.listed, &section)?
        }
        _ => return Ok(None),
    }))
}

/// The line of `entry`, whose basis in the PDK's list is a guideline, as
/// table.py's `lines` makes every hazard's line so, whichever family
/// composed it: in the Guidelines part, and its purposes after its "What
/// checked it", "<by>; for <purposes>", or "For <purposes>" capitalized as
/// Python's `str.capitalize` writes it where it has none, a purpose not
/// stated as it is; its purposes the sign-off tool's configuration's own of
/// contact coverage, `config`'s, where it gives any (`_purposes`), else
/// `entry.purposes` from `PdkList` in declaration order. Its Not OK is made
/// Not followed by `Slot::line_for`, which takes every guideline's so.
/// Refused where `_purposes` raises, an unknown/unspecified purpose enum
/// appears on `entry.purposes`, or `capitalize` refuses the words.
pub fn as_guideline(
    entry: &CheckEntry,
    config: &SignoffToolConfig,
    mut line: Line,
) -> Result<Line, String> {
    let (purpose, structure) = match config.contact_coverage.as_option() {
        Some(coverage) if entry.key == "contact_coverage" && !coverage.purposes.is_empty() => {
            purposes(&coverage.purposes)?
        }
        _ if !entry.purposes.is_empty() => {
            let mut names: Vec<&'static str> = Vec::with_capacity(entry.purposes.len());
            let mut structure: Vec<Purpose> = Vec::with_capacity(entry.purposes.len());
            for raw in &entry.purposes {
                let kind = raw.as_known().ok_or_else(|| {
                    format!(
                        "Enum SpecHeldPurposeKind has no name defined for value {}",
                        raw.to_i32()
                    )
                })?;
                let gp = purpose_kind_from_list(Some(kind));
                if gp == GuidelinePurpose::purpose_unspecified {
                    return Err(format!(
                        "{}: CheckEntry.purposes contains SPEC_HELD_PURPOSE_UNSPECIFIED",
                        entry.key
                    ));
                }
                let words = purpose_name(gp);
                names.push(words);
                structure.push(Purpose {
                    words: words.to_string(),
                    ..Purpose::default()
                });
            }
            (and(&names), structure)
        }
        _ => (String::new(), Vec::new()),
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

/// Families whose per-item basis overrides (`PdkList.item_basis`) determine
/// whether a shortfall line keeps `Rating::NOT_OK` on a guideline check or
/// becomes `Rating::NOT_FOLLOWED` on a rule check.
fn supports_item_basis_rating(family: Option<Family>) -> bool {
    matches!(
        family,
        Some(
            Family::SIGNOFF
                | Family::ELECTROMIGRATION
                | Family::VOLTAGES
                | Family::RESISTOR_CURRENTS
                | Family::POLY_CURRENTS
                | Family::HOT_CARRIERS
                | Family::DIODE_BIAS
                | Family::HIGH_VOLTAGE_WELLS
        )
    )
}

/// The exceptions section for `item` under `entry`, consulting `item_basis`
/// on `item.item` first and falling back to `item.accepted_as` (for example a
/// voltage node-cause entry `"out: overshoot"`).
fn item_section(entry: &CheckEntry, item: &Item) -> Section {
    if !item.accepted_as.is_empty() && !entry.item_basis.contains_key(&item.item) {
        Section::listed(entry, &item.accepted_as)
    } else {
        Section::listed(entry, &item.item)
    }
}

/// Finalizes a listed check's `Line` into a `Slot`, applying check basis and
/// symmetric `PdkList.item_basis` rating rules for both `Family::SIGNOFF` and
/// pool-check lines:
/// - On a guideline check, any rated over item with rule basis keeps
///   `Rating::NOT_OK` (`Slot::line_for(..., false)`).
/// - On a rule check with no `Failure` or `STALE_FORWARD_BIAS` sentence and
///   at least one rated over item, if every rated over item has guideline
///   basis, the rating becomes `Rating::NOT_FOLLOWED`.
fn finish_listed_slot(
    entry: &CheckEntry,
    signoff_tool: &SignoffToolConfig,
    mut line: Line,
) -> Result<Slot, String> {
    let is_guideline = entry.basis.as_known() == Some(CheckBasis::CHECK_BASIS_GUIDELINE);
    let family = line.family.as_known();
    let rated_over =
        |i: &Item| i.over && (family != Some(Family::VOLTAGES) || crate::voltages::rated(i));
    let mut preserve_not_ok = false;
    if is_guideline {
        line = as_guideline(entry, signoff_tool, line)?;
        if supports_item_basis_rating(family)
            && line.rating.as_known() == Some(Rating::NOT_OK)
            && line
                .items
                .iter()
                .filter(|i| rated_over(i))
                .any(|i| item_section(entry, i) == Section::KnownViolations)
        {
            preserve_not_ok = true;
        }
    } else if supports_item_basis_rating(family)
        && line.rating.as_known() == Some(Rating::NOT_OK)
        && !line
            .sentences
            .iter()
            .any(|s| matches!(s.of, Some(Says::Failure(_))))
        && !(family == Some(Family::VOLTAGES) && line.sentences.iter().any(|s| {
            matches!(
                &s.of,
                Some(Says::Note(note)) if note.kind.as_known() == Some(NoteKind::STALE_FORWARD_BIAS)
            )
        }))
        && line.items.iter().any(rated_over)
        && line
            .items
            .iter()
            .filter(|i| rated_over(i))
            .all(|i| item_section(entry, i) == Section::GuidelineDeclines)
    {
        line.rating = Rating::NOT_FOLLOWED.into();
    }
    Ok(Slot::line_for(line, Some(entry), !preserve_not_ok))
}

/// Every place of the table's lines on a process, in the PDK list's order.
pub fn slots(block: &Block, inputs: &ProcessInputs) -> Result<Vec<Slot>, String> {
    let reports = &inputs.reports;
    let mut found: Vec<Slot> = Vec::new();
    let listed_tool_keys: HashSet<&str> = inputs
        .list
        .checks
        .iter()
        .filter(|entry| matches!(entry.kind, Some(CheckKind::Tool(_))))
        .map(|entry| entry.key.as_str())
        .collect();
    // Every hazard that the DRC tool's judge configuration answers by a
    // deck owns its rules through classification, so that rules of a decked
    // hazard that the PDK's list omits do not fall back onto `drc`; findings
    // of omitted checks are dropped by simply emitting no slot for them.
    let decked = signoff_configs::decked(&inputs.drc_judge);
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
    let package = package_of(&inputs.drc_judge);
    let mut matched_scope: Option<String> = None;
    let mut matched_disagreements: Vec<String> = Vec::new();
    let mut verdict = Vec::new();
    if block.layout {
        if !package.matched.is_empty()
            && (listed_tool_keys.contains("drc") || listed_tool_keys.contains("matched_cuts"))
            && let (Some(drc), Some(signoff)) = (reports.drc.as_ref(), reports.signoff.as_ref())
        {
            let (scope, disagreements) =
                intent_scope_and_disagreements(drc, signoff, &package.matched)?;
            if listed_tool_keys.contains("matched_cuts") {
                matched_scope = scope;
            }
            matched_disagreements = disagreements;
        }
        if has_drc_tool {
            let drc = need(&reports.drc, "drc")?;
            // DRC's verdict before the lines, as table.py computes it.
            verdict = drc_verdict(drc, &decked, &inputs.listed, &reports.drc_rules)?;
        }
        if !matched_disagreements.is_empty() && listed_tool_keys.contains("drc") {
            if let Some((_, problems)) = verdict.iter_mut().find(|(k, _)| k == "drc") {
                problems.extend(matched_disagreements.iter().cloned());
            } else {
                verdict.push(("drc".to_owned(), matched_disagreements.clone()));
            }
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
            found.push(finish_listed_slot(entry, &inputs.signoff_tool, line)?);
        }
        let lvs = lvs_line(need(&reports.lvs, "lvs")?);
        found.push(Slot::line(lvs));
        let matching = need(&reports.matching, "matching")?;
        let matching_omissions = matching_omissions_from_list(&inputs.list);
        for line in matching_lines_with_list(
            matching,
            &inputs.matching,
            &matching_omissions,
            &inputs.list.guideline_matching_rules,
            &inputs.listed,
            block,
        )? {
            found.push(Slot::line(line));
        }
        let symmetry_report = need(&reports.symmetry, "symmetry")?;
        let (symmetry, drops) = symmetry_lines(symmetry_report, &inputs.listed)?;
        found.push(Slot::line(symmetry));
        found.push(Slot::line(drops));
        if let Some(signoff) = &reports.signoff {
            found.push(Slot::line(gaps_alike_line(signoff)));
            found.push(Slot::line(fill_removed_line(signoff)));
            found.push(Slot::line(fill_mirrored_line(signoff)));
        }
        found.push(Slot::line(coupling_placement_line(symmetry_report)?));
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
        let mut line = match &entry.kind {
            Some(CheckKind::SpecHeld(_)) => continue,
            Some(CheckKind::Unimplemented(_)) => {
                // Decision 27 of proposals/done/pdk_packages.md: a key the PDK
                // lists as unimplemented gets no row among findings, whatever
                // reports or exceptions exist; it is carried only in
                // `ProcessTable.unimplemented` for the closed bottom section.
                if !block.layout && entry.reads_layout {
                    continue;
                }
                let check = if entry.title.is_empty() {
                    title(hazard)?
                } else {
                    entry.title.clone()
                };
                let basis = if is_guideline {
                    Basis::GUIDELINE
                } else {
                    Basis::RULE
                };
                found.push(Slot {
                    family: Family::UNANSWERED,
                    key: entry.key.clone(),
                    basis,
                    check,
                    composed: Composed::Unlisted,
                });
                continue;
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
                    let inh = pool_inheritance_for(inputs, |cb| cb.voltages.as_ref());
                    for line in voltages_lines_with_section(
                        report,
                        block,
                        &inputs.listed,
                        circuit,
                        &inh,
                        &|item| Section::listed(entry, item),
                    )? {
                        let line = titled_voltage_line(line, &entry.title);
                        found.push(finish_listed_slot(entry, &inputs.signoff_tool, line)?);
                    }
                    continue;
                } else {
                    match tool.shape.as_known() {
                        Some(CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK) => {
                            own(entry, block, inputs)?
                                .ok_or_else(|| format!("no line of the pool's check {hazard}"))?
                        }
                        Some(CheckToolShape::CHECK_TOOL_SHAPE_DRC) => {
                            let drc = need(&reports.drc, "drc")?;
                            let source = signoff_configs::deck_source(&inputs.drc_judge, hazard)
                                .ok_or("a deck's hazard without an answer")?;
                            deck_line(hazard, source, drc, &decked, &inputs.listed, &verdict)?
                        }
                        Some(CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF) => {
                            let answer =
                                signoff_configs::signoff_answer(&inputs.signoff_tool, hazard);
                            if !answer.is_some_and(|a| a.answered) {
                                unanswered_by_descriptor(hazard)?
                            } else {
                                let report = need(&reports.signoff, "signoff")?;
                                let (source, guideline) =
                                    answer.map_or(("", false), |a| (a.source, a.guideline));
                                let inheritance = answers_reading::InheritanceInputs {
                                    self_inputs: inputs.self_inputs.as_ref(),
                                    children: inputs
                                        .child_baselines
                                        .iter()
                                        .filter_map(|cb| {
                                            Some(answers_reading::ChildBaseline {
                                                field: cb.field.as_str(),
                                                target: cb.target.as_str(),
                                                inputs: &cb.inputs,
                                                report: cb.signoff.as_ref()?,
                                            })
                                        })
                                        .collect(),
                                };
                                let extra_problems = if hazard == "matched_cuts"
                                    && !listed_tool_keys.contains("drc")
                                {
                                    matched_disagreements.as_slice()
                                } else {
                                    &[]
                                };
                                signoff_line_with_inheritance_and_problems(
                                    hazard,
                                    source,
                                    guideline,
                                    &|item| Section::listed(entry, item),
                                    report,
                                    &inputs.listed,
                                    block,
                                    &inheritance,
                                    extra_problems,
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
        found.push(finish_listed_slot(entry, &inputs.signoff_tool, line)?);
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
        if let Some(scope) = &matched_scope {
            for slot in &mut found {
                if let Composed::Listed(line) = &mut slot.composed {
                    **line = scoped((**line).clone(), scope);
                }
            }
        }
        let guideline_inh = guideline_inheritance_for(inputs);
        if has_drc_tool {
            let drc = need(&reports.drc, "drc")?;
            for line in package_guidelines_with_inheritance(
                drc,
                &accepted,
                &package,
                reports.signoff.as_ref(),
                block,
                &guideline_inh,
            )? {
                found.push(Slot::line(line));
            }
        }
        if let Some(rules) = inputs.descriptor.layout.as_option() {
            for spec in &RELAXED_SPECS {
                let (percent, source) = match spec.kind {
                    RelaxedKind::RELAXED_WIDTH => (
                        rules.relaxed_line_width_percent,
                        &rules.relaxed_line_width_source,
                    ),
                    RelaxedKind::RELAXED_END_CAP => {
                        (rules.relaxed_end_cap_percent, &rules.relaxed_end_cap_source)
                    }
                    RelaxedKind::RELAXED_ENCLOSURE => (
                        rules.relaxed_enclosure_percent,
                        &rules.relaxed_enclosure_source,
                    ),
                    RelaxedKind::RELAXED_SPACE => {
                        (rules.relaxed_space_percent, &rules.relaxed_space_source)
                    }
                    RelaxedKind::RELAXED_KIND_UNSPECIFIED => {
                        unreachable!("RELAXED_SPECS contains only specified kinds")
                    }
                };
                if let Some(percent) = percent {
                    let signoff = need(&reports.signoff, "signoff")?;
                    let made = g13_line_with_inheritance(
                        signoff,
                        reports.drc.as_ref(),
                        &accepted,
                        percent,
                        source,
                        spec.kind,
                        block,
                        &guideline_inh,
                    )?;
                    found.push(Slot::line(made));
                }
            }
            for spec in &ROWS_SPECS {
                let (percent, source) = match spec.kind {
                    RowsKind::PolyToDiffusion => (
                        rules.relaxed_poly_to_diffusion_percent,
                        &rules.relaxed_poly_to_diffusion_source,
                    ),
                    RowsKind::StepGateEnd => {
                        (rules.relaxed_step_percent, &rules.relaxed_step_source)
                    }
                };
                if let Some(percent) = percent {
                    let signoff = need(&reports.signoff, "signoff")?;
                    found.push(Slot::line(rows_line(signoff, percent, source, spec.layer)?));
                }
            }
        }
        let spec_held = spec_held_from_list(&inputs.list);
        if !spec_held.is_empty() {
            let held = spec_held_lines(
                &spec_held,
                need(&reports.circuit, "circuit")?,
                &inputs.facts,
                &reports.spec,
                &reports.postlayout,
                &inputs.listed,
                block.spec,
            )?;
            found.extend(held.into_iter().map(Slot::line));
        }
    }
    // Decision 27 holds on every path, not only the list's own entries: a row
    // that another family keys by an unimplemented entry's key, such as the
    // output of a DRC guideline deck whose guideline ID is that key, has no
    // place among findings either. The entry's own slot is Unlisted.
    let unimplemented: HashSet<&str> = inputs
        .list
        .checks
        .iter()
        .filter(|entry| matches!(entry.kind, Some(CheckKind::Unimplemented(_))))
        .map(|entry| entry.key.as_str())
        .collect();
    found.retain(|slot| slot.listed().is_none() || !unimplemented.contains(slot.key.as_str()));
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
