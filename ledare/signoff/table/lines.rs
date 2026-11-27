//! The table's lines on a process, in table.py's order (`lines`): DRC, LVS,
//! matching and its guidance, symmetry, the drops and the gaps held equal,
//! of a block with a layout, or a line that it has none; each hazard of the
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
//! one, which the table neither lists nor counts. Or, of a family not
//! ported yet, what its rows may say, the check's words or how their "What
//! checked it" begins, by which the parity test tells table.py's rows of it
//! from the ported ones' (gate.rs). A family's MR replaces its `unported`
//! slots with `Slot::line` of its lines, made with words.rs's constructors;
//! a hazard's line, in the hazard loop, with `Made::Line`, which the loop
//! makes a guideline's where the answer says so (`as_guideline`) before
//! `Slot::line`; and a check of the electromigration check's pool, its arm
//! of `own` (proposals/signoff_table_in_rust.md, "MRs 4 to 13: the
//! families").
//!
//! The refusals of a report that the block has but its arguments don't
//! name are table.py's (`need`), at its places, so that the first refusal
//! is the Python's.

use catalogue::{hazards, read as read_catalogue, source_of};
use signoff_rust_proto::ledare::Signoff;
use signoff_table_rust_proto::ledare::signoff::table::{
    Basis, Family, Item, Line, Purpose, Rating,
};

use crate::arguments::Block;
use crate::deck_guidelines::{intent_scope, package_guidelines, package_of, scoped};
use crate::drc::{deck_line, drc_line, drc_verdict};
use crate::electromigration::electromigration_line;
use crate::heading::marked;
use crate::inputs::ProcessInputs;
use crate::matching::matching_lines;
use crate::poly::poly_currents_line;
use crate::relaxed::{G13, ROWS, g13_line, gaps_alike_line, rows_line};
use crate::signoff::{signoff_line, unanswered_line, unchecked_reason};
use crate::spec::spec_line;
use crate::spec_held::spec_held_lines;
use crate::symmetry::symmetry_lines;
use crate::words::{UNLISTED, and, capitalize, failing, note, purposes, single, title};

#[cfg(test)]
#[path = "lines_tests.rs"]
mod tests;

/// What a slot holds: its family's line, listed; ported, but Unlisted,
/// which the table neither lists nor counts; or of a family not ported yet.
#[derive(Clone, Debug, PartialEq)]
pub enum Composed {
    Listed(Box<Line>),
    Unlisted,
    Unported,
}

/// A place of the table's lines on a process: its family, key and part,
/// what its rows may say, the check's words, any of `checks`, or a "What
/// checked it" that begins with `by_prefix`, and what its family's port
/// composed.
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub family: Family,
    pub key: String,
    pub basis: Basis,
    pub checks: Vec<String>,
    pub by_prefix: Option<String>,
    pub composed: Composed,
}

impl Slot {
    /// A slot of a family not ported yet, whose rows say one of `checks`.
    pub fn unported(family: Family, key: &str, basis: Basis, checks: Vec<String>) -> Slot {
        Slot {
            family,
            key: key.to_string(),
            basis,
            checks,
            by_prefix: None,
            composed: Composed::Unported,
        }
    }

    /// A slot of a family not ported yet, whose rows' "What checked it"
    /// begins with `by_prefix`.
    pub fn unported_by(family: Family, key: &str, basis: Basis, by_prefix: &str) -> Slot {
        Slot {
            by_prefix: Some(by_prefix.to_string()),
            ..Slot::unported(family, key, basis, Vec::new())
        }
    }

    /// A ported line's slot, as table.py's `lines` takes a family's line:
    /// in the Guidelines part, Not OK is Not followed; the flags that the
    /// heading and the introduction read are set from what its rating rests
    /// on (`heading::marked`), here alone, so that no family sets them; and
    /// a line rated Unlisted (`words::UNLISTED`) is held as one, no row, its
    /// check the words by which a row that table.py lists of it is told.
    pub fn line(mut line: Line) -> Slot {
        let basis = line.basis.as_known().unwrap_or_default();
        if basis == Basis::GUIDELINE && line.rating.as_known() == Some(Rating::NOT_OK) {
            line.rating = Rating::NOT_FOLLOWED.into();
        }
        marked(&mut line);
        Slot {
            family: line.family.as_known().unwrap_or_default(),
            key: line.key.clone(),
            basis,
            checks: vec![line.check.clone()],
            by_prefix: None,
            composed: if line.rating.as_known() == Some(UNLISTED) {
                Composed::Unlisted
            } else {
                Composed::Listed(Box::new(line))
            },
        }
    }

    /// The ported line, where it has a row.
    pub fn listed(&self) -> Option<&Line> {
        match &self.composed {
            Composed::Listed(line) => Some(line.as_ref()),
            _ => None,
        }
    }

    /// Whether its family is ported.
    pub fn ported(&self) -> bool {
        !matches!(self.composed, Composed::Unported)
    }
}

/// The hazards of the catalogue whose lines are a check of the
/// electromigration check's pool's, table.py's `own`, by their families.
const OWN: [(&str, Family); 8] = [
    ("electromigration", Family::ELECTROMIGRATION),
    ("resistor_currents", Family::RESISTOR_CURRENTS),
    ("preferred_resistor_currents", Family::RESISTOR_CURRENTS),
    ("high_voltage_wells", Family::HIGH_VOLTAGE_WELLS),
    ("poly_currents", Family::POLY_CURRENTS),
    ("narrow_poly", Family::POLY_CURRENTS),
    ("hot_carriers", Family::HOT_CARRIERS),
    ("diode_bias", Family::DIODE_BIAS),
];

/// The voltages' rows, in their order (`_VOLTAGE_PARTS`).
const VOLTAGE_PARTS: [&str; 5] = [
    "supply",
    "gate and channel",
    "junctions",
    "passives",
    "transients",
];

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
/// differs an item.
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

/// What a check of the electromigration check's pool composed, table.py's
/// `own[hazard]()`: its line, or nothing yet, of a family not ported.
// A value of one hazard's at a time, which a family gives as its line is.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq)]
pub enum Own {
    Line(Line),
    Unported,
}

/// The line of a check of the electromigration check's pool, `hazard`, as
/// table.py's `own[hazard]()` makes it where `lines` calls it: its report
/// refused where the block lacks it (`need`), then its family's line, or
/// `Own::Unported` until its family's MR replaces its arm's with its line
/// (MR 12: both resistor currents, the high-voltage wells, hot carriers and
/// diode bias; MR 13: electromigration, poly currents and narrow poly).
/// None of a hazard that isn't one of the pool's (`OWN`).
fn own(hazard: &str, block: &Block, inputs: &ProcessInputs) -> Result<Option<Own>, String> {
    let reports = &inputs.reports;
    Ok(Some(match hazard {
        "electromigration" => {
            let report = need(&reports.electromigration, "electromigration")?;
            let answer = &inputs.answers.electromigration;
            Own::Line(electromigration_line(
                report,
                &answer.source,
                answer.guideline,
                &inputs.listed,
                block,
            )?)
        }
        "resistor_currents" => {
            need(&reports.resistor_currents, "resistor_currents")?;
            Own::Unported
        }
        "preferred_resistor_currents" => {
            need(
                &reports.preferred_resistor_currents,
                "preferred_resistor_currents",
            )?;
            Own::Unported
        }
        "high_voltage_wells" => {
            need(&reports.high_voltage_wells, "high_voltage_wells")?;
            Own::Unported
        }
        "poly_currents" => {
            let report = need(&reports.poly_currents, "poly_currents")?;
            Own::Line(poly_currents_line(
                report,
                &inputs.listed,
                block,
                "poly_currents",
            )?)
        }
        "narrow_poly" => {
            let report = need(&reports.narrow_poly, "narrow_poly")?;
            Own::Line(poly_currents_line(
                report,
                &inputs.listed,
                block,
                "narrow_poly",
            )?)
        }
        "hot_carriers" => {
            need(&reports.hot_carriers, "hot_carriers")?;
            Own::Unported
        }
        "diode_bias" => {
            need(&reports.diode_bias, "diode_bias")?;
            Own::Unported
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

/// What a hazard's place holds before `lines` appends it: its family's
/// line, or its family, not ported yet.
// A value of one hazard's at a time, as `Own`.
#[allow(clippy::large_enum_variant)]
enum Made {
    Line(Line),
    Unported(Family),
}

/// Every place of the table's lines on a process, in table.py's order.
pub fn slots(block: &Block, inputs: &ProcessInputs) -> Result<Vec<Slot>, String> {
    let reports = &inputs.reports;
    let mut found: Vec<Slot> = Vec::new();
    let rule = Basis::RULE;
    let guideline = Basis::GUIDELINE;
    let catalogue = read_catalogue(&inputs.answers_bytes)
        .ok_or("the PDK's answers don't decode as its catalogue")?;
    let decked = catalogue::decked(&catalogue);
    let mut verdict = Vec::new();
    if block.layout {
        let drc = need(&reports.drc, "drc")?;
        // DRC's verdict before the lines, as table.py computes it.
        verdict = drc_verdict(drc, &decked, &inputs.listed, &reports.drc_rules)?;
        found.push(Slot::line(drc_line(
            drc,
            &decked,
            &inputs.answers,
            &inputs.listed,
            &verdict,
        )?));
        let lvs = lvs_line(need(&reports.lvs, "lvs")?);
        found.push(Slot::line(lvs));
        let matching = need(&reports.matching, "matching")?;
        for line in matching_lines(matching, &inputs.answers, &inputs.listed, block)? {
            found.push(Slot::line(line));
        }
        let (symmetry, drops) =
            symmetry_lines(need(&reports.symmetry, "symmetry")?, &inputs.listed)?;
        found.push(Slot::line(symmetry));
        found.push(Slot::line(drops));
        if let Some(signoff) = &reports.signoff {
            found.push(Slot::line(gaps_alike_line(signoff)));
        }
    } else {
        found.push(Slot::line(layout_line()));
    }

    for (hazard, answer) in hazards(&catalogue) {
        let how = answer.as_ref().and_then(|a| a.member).map(|m| m.name());
        let is_guideline = answer.as_ref().is_some_and(|a| source_of(a).1);
        let basis = if is_guideline { guideline } else { rule };
        let own_family = OWN
            .iter()
            .find(|(key, _)| *key == hazard)
            .map(|(_, family)| *family);
        if hazard == "voltages" && block.layout && how.is_some() {
            need(&reports.voltages, "voltages")?;
            for part in VOLTAGE_PARTS {
                found.push(Slot::unported(
                    Family::VOLTAGES,
                    &format!("voltages: {part}"),
                    rule,
                    vec![format!("Voltages: {part}")],
                ));
            }
            continue;
        }
        let made = match (how, own_family) {
            (None, _) => Made::Line(unanswered_by_descriptor(hazard)?),
            (Some("unchecked"), _) => {
                // `_unanswered_line(hazard, answer, mine, listed, pdk)`:
                // `mine`, of a block with a layout, the pool's check's line
                // (`own`), whose failure it keeps; where that check's
                // family isn't ported yet (`Own::Unported`), this place
                // stays unported.
                let mine = if block.layout {
                    own(hazard, block, inputs)?
                } else {
                    None
                };
                let reason = answer.as_ref().map(unchecked_reason).unwrap_or_default();
                let unanswered =
                    |mine| unanswered_line(hazard, &reason, mine, &inputs.listed, &inputs.pdk);
                match mine {
                    Some(Own::Unported) => Made::Unported(Family::UNANSWERED),
                    Some(Own::Line(mine)) => Made::Line(unanswered(Some(mine))?),
                    None => Made::Line(unanswered(None)?),
                }
            }
            (Some(_), _) if !block.layout => continue,
            (Some(_), Some(family)) => match own(hazard, block, inputs)? {
                Some(Own::Line(line)) => Made::Line(line),
                _ => Made::Unported(family),
            },
            (Some("deck"), None) => {
                let drc = need(&reports.drc, "drc")?;
                let answer = answer.as_ref().ok_or("a deck's hazard without an answer")?;
                Made::Line(deck_line(
                    hazard,
                    answer,
                    drc,
                    &decked,
                    &inputs.listed,
                    &verdict,
                )?)
            }
            (Some(_), None) => {
                let report = need(&reports.signoff, "signoff")?;
                let (source, guideline) = answer.as_ref().map_or(("", false), source_of);
                // The Matched cuts line gets its intent scope after the
                // hazards, where table.py's `lines` adds it (`scoped`).
                Made::Line(signoff_line(
                    hazard,
                    source,
                    guideline,
                    report,
                    &inputs.listed,
                    block,
                )?)
            }
        };
        found.push(match made {
            Made::Line(mut line) => {
                if is_guideline {
                    line = as_guideline(hazard, &inputs.answers, line)?;
                }
                Slot::line(line)
            }
            Made::Unported(family) => Slot::unported(family, hazard, basis, vec![title(hazard)?]),
        });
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
        let drc = need(&reports.drc, "drc")?;
        let accepted = inputs.declines.clone()?;
        let package = package_of(&inputs.answers);
        let signoff = need(&reports.signoff, "signoff")?;
        if let Some(scope) = intent_scope(drc, signoff, &package.matched)? {
            for slot in &mut found {
                if let Composed::Listed(line) = &mut slot.composed {
                    **line = scoped((**line).clone(), &scope);
                }
            }
        }
        let signoff = need(&reports.signoff, "signoff")?;
        for line in package_guidelines(drc, &accepted, &package, Some(signoff))? {
            found.push(Slot::line(line));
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
        if !inputs.answers.spec_held_guidelines.is_empty() {
            let held = spec_held_lines(
                &inputs.answers.spec_held_guidelines,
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
