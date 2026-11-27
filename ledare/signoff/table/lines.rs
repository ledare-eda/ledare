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

use buffa::Enumeration;
use catalogue::{hazards, read as read_catalogue, source_of};
use signoff_rust_proto::ledare::Signoff;
use signoff_table_rust_proto::ledare::signoff::table::{
    Basis, Family, Item, Line, Purpose, Rating,
};

use crate::arguments::Block;
use crate::heading::marked;
use crate::inputs::ProcessInputs;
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

/// The guideline deck's outputs' "What checked it" (`_package_guidelines`).
const PACKAGE_DECK: &str = "The DRC package's guideline deck (";

/// G13's lines by kind, in their order: the key, the title, and whether
/// the descriptor's layout rules state its figure (`_G13`).
const G13: [(&str, &str); 4] = [
    ("g13", "Relaxed metal line width"),
    ("g13_end_cap", "Relaxed gate end cap"),
    ("g13_enclosure", "Relaxed cut enclosure"),
    ("g13_space", "Relaxed metal space"),
];

/// The rows' lines by layer, in their order (`_ROWS`).
const ROWS: [(&str, &str); 2] = [
    ("rows_poly", "Relaxed poly-to-diffusion space"),
    ("rows_diff", "Relaxed step gate end"),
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
fn own(hazard: &str, _block: &Block, inputs: &ProcessInputs) -> Result<Option<Own>, String> {
    let reports = &inputs.reports;
    Ok(Some(match hazard {
        "electromigration" => {
            need(&reports.electromigration, "electromigration")?;
            Own::Unported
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
            need(&reports.poly_currents, "poly_currents")?;
            Own::Unported
        }
        "narrow_poly" => {
            need(&reports.narrow_poly, "narrow_poly")?;
            Own::Unported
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
    let checks = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    if block.layout {
        need(&reports.drc, "drc")?;
        // MR 4's DRC's verdict comes here, before the lines, as in table.py.
        found.push(Slot::unported(Family::DRC, "drc", rule, checks(&["DRC"])));
        let lvs = lvs_line(need(&reports.lvs, "lvs")?);
        found.push(Slot::line(lvs));
        need(&reports.matching, "matching")?;
        found.push(Slot::unported(
            Family::MATCHING,
            "matching",
            rule,
            checks(&["Matching"]),
        ));
        found.push(Slot::unported(
            Family::MATCHING,
            "matching_guidance",
            guideline,
            checks(&["Matching guidance", "Matched pair size"]),
        ));
        need(&reports.symmetry, "symmetry")?;
        found.push(Slot::unported(
            Family::SYMMETRY,
            "symmetry",
            rule,
            checks(&["Symmetry"]),
        ));
        found.push(Slot::unported(
            Family::DROPS,
            "drops",
            rule,
            checks(&["Drops"]),
        ));
        if reports.signoff.is_some() {
            found.push(Slot::unported(
                Family::GAPS_ALIKE,
                "gaps_alike",
                rule,
                checks(&["Gaps held equal"]),
            ));
        }
    } else {
        found.push(Slot::line(layout_line()));
    }

    let catalogue = read_catalogue(&inputs.answers_bytes)
        .ok_or("the PDK's answers don't decode as its catalogue")?;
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
                // MR 5's `_unanswered_line(hazard, answer, mine, listed,
                // pdk)`: `mine`, of a block with a layout, the pool's
                // check's line (`own`), whose failure it keeps; where that
                // check's family isn't ported yet (`Own::Unported`), this
                // place stays unported.
                let _mine = if block.layout {
                    own(hazard, block, inputs)?
                } else {
                    None
                };
                Made::Unported(Family::UNANSWERED)
            }
            (Some(_), _) if !block.layout => continue,
            (Some(_), Some(family)) => match own(hazard, block, inputs)? {
                Some(Own::Line(line)) => Made::Line(line),
                _ => Made::Unported(family),
            },
            (Some("deck"), None) => {
                need(&reports.drc, "drc")?;
                Made::Unported(Family::DECK)
            }
            (Some(_), None) => {
                need(&reports.signoff, "signoff")?;
                Made::Unported(Family::SIGNOFF)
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
        found.push(Slot::unported(
            Family::SPEC,
            "spec",
            rule,
            checks(&["Spec"]),
        ));
    } else {
        found.push(Slot::line(no_spec_line()));
    }

    if block.layout {
        need(&reports.drc, "drc")?;
        // MR 4's guideline declines and matched cuts' scope come here.
        need(&reports.signoff, "signoff")?;
        found.push(Slot::unported_by(
            Family::PACKAGE_GUIDELINE,
            "package_guidelines",
            guideline,
            PACKAGE_DECK,
        ));
        let rules = inputs.descriptor.layout.as_option();
        let stated = |percent: fn(&pdk_rust_proto::ledare::LayoutRules) -> Option<i32>| {
            rules.is_some_and(|rules| percent(rules).is_some())
        };
        let g13 = [
            stated(|r| r.relaxed_line_width_percent),
            stated(|r| r.relaxed_end_cap_percent),
            stated(|r| r.relaxed_enclosure_percent),
            stated(|r| r.relaxed_space_percent),
        ];
        for ((key, words), set) in G13.iter().zip(g13) {
            if set {
                need(&reports.signoff, "signoff")?;
                found.push(Slot::unported(
                    Family::G13,
                    key,
                    guideline,
                    checks(&[words]),
                ));
            }
        }
        let rows = [
            stated(|r| r.relaxed_poly_to_diffusion_percent),
            stated(|r| r.relaxed_step_percent),
        ];
        for ((key, words), set) in ROWS.iter().zip(rows) {
            if set {
                need(&reports.signoff, "signoff")?;
                found.push(Slot::unported(
                    Family::ROWS,
                    key,
                    guideline,
                    checks(&[words]),
                ));
            }
        }
        if !inputs.answers.spec_held_guidelines.is_empty() {
            need(&reports.circuit, "circuit")?;
            for held in &inputs.answers.spec_held_guidelines {
                let key = held.holds.as_known().map_or_else(
                    || held.title.clone(),
                    |holds| holds.proto_name().to_string(),
                );
                found.push(Slot::unported(
                    Family::SPEC_HELD,
                    &key,
                    guideline,
                    vec![held.title.clone()],
                ));
            }
        }
    }
    Ok(found)
}
