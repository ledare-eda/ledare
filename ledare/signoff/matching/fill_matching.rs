// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Fills a PDK's matching configuration: the PDK's own figures of the
//! matching invariant (`ledare.MatchingFigures`), filled from its PDK
//! package's `ledare.PdkEstimate` read parts of `matching`, with poly's
//! resistance per square (`ledare.LayerResistance`) beside them, writing a
//! `ledare.MatchingConfig` binary proto that the matching report and the
//! sign-off table read (`ledare_matching_config` in ledare/pdk_matching.bzl;
//! proposals/pdk_packages.md, "Step 2's toolbox split", "What 2.18 gives a
//! home first"). It takes the place of the `matching` answers set, which
//! answers.py filled from the catalogue.
//!
//! Usage:
//!
//!     fill_matching --figures=<path> [--poly-resistance=<path>]
//!         --out=<path> [--estimate=<path> ...]
//!
//! It follows ledare/pdk/check_estimates.py's `filled` of the hazard
//! `matching`: an estimate fills the non-minimum size where the PDK answers
//! it `unchecked`, its whole answer, and the PDK's own answer always wins;
//! one that names a guideline rule names one that the PDK gives, which it
//! leaves as it is; two estimates fill no one figure; and each fill is
//! recorded, `held` 0, in the estimates' order.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use buffa::{DecodeOptions, EnumValue, Message, MessageField};
use estimate_part_rust_proto::ledare::Basis;
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use estimates_rust_proto::ledare::PdkEstimate;
use estimates_rust_proto::ledare::pdk_estimate::Fills;
use matching_config_rust_proto::ledare::MatchingConfig;
use pdk_rust_proto::ledare::LayerResistance;
use signoff_command::{Help, Option_, Stored, Style, Table, parse_table};
use signoff_rust_proto::ledare::matched_sizes::Answer;
use signoff_rust_proto::ledare::{MatchedSizes, MatchingFigures, MatchingGuidelineRule, Signoff};

const PROGRAM: &str = "fill_matching";

/// The hazard whose figures the configuration holds, as an estimate names
/// it (`Signoff.matching`).
const HAZARD: &str = "matching";

/// The figure of `MatchingFigures` that an estimate fills whole.
const SIZES: &str = "sizes";

const STYLE: Style = Style {
    help: Help::None,
    stored: Stored::Once,
};

fn options(_: &str) -> Vec<Option_> {
    vec![
        Option_::stored("--figures", true).path(),
        Option_::stored("--poly-resistance", false).path(),
        Option_::appended("--estimate").path(),
        Option_::stored("--out", true).path(),
    ]
}

/// An estimate's basis in the words that a record keeps
/// (`estimates.BASIS`).
fn basis_words(basis: EnumValue<Basis>) -> Option<&'static str> {
    match basis.as_known() {
        Some(Basis::SAME_PDK_FIGURE) => Some("the same PDK's figure"),
        Some(Basis::OTHER_PDK_FIGURE) => Some("another PDK's figure"),
        Some(Basis::OTHER_PDK_RULE) => Some("another PDK's rule"),
        Some(Basis::OTHER_PDK_MODEL_RANGE) => Some("another PDK's model range"),
        Some(Basis::OTHER_PDK_FORMULA) => Some("another PDK's formula"),
        Some(Basis::MEASUREMENT) => Some("a published measurement"),
        Some(Basis::RULE_OF_THUMB) => Some("a rule of thumb"),
        _ => None,
    }
}

/// The fill of `field` by `estimate` in the words that a report keeps
/// (`Fill.record`), holding nothing yet.
fn record_of(estimate: &PdkEstimate, field: &str) -> Result<EstimatedFigure, String> {
    let words = || format!("{} states no firmness, which its words name", estimate.name);
    let firmness = estimates::firmness_words(estimate.firmness).ok_or_else(words)?;
    let estimated = estimates::estimated_words(estimate.firmness).ok_or_else(words)?;
    let basis = basis_words(estimate.basis)
        .ok_or_else(|| format!("{} states no basis, which its words name", estimate.name))?;
    Ok(EstimatedFigure {
        hazard: HAZARD.to_string(),
        figure: String::new(),
        field: field.to_string(),
        estimate: estimate.name.clone(),
        phrase: estimate.phrase.clone(),
        firmness: firmness.to_string(),
        estimated: estimated.to_string(),
        basis: basis.to_string(),
        source: estimate.source.clone(),
        missing: estimate.missing.clone(),
        held: 0,
        ..Default::default()
    })
}

/// Which member of the non-minimum size's answer is set.
fn kind(sizes: &MatchedSizes) -> Option<&'static str> {
    match &sizes.answer {
        Some(Answer::LeastMultiple(_)) => Some("least_multiple"),
        Some(Answer::Unchecked(_)) => Some("unchecked"),
        None => None,
    }
}

/// The non-minimum size of `mine` filled from `given`, an estimate's, as
/// `_fill` fills a field whose message has an `answer`; `filled` is the
/// estimate that filled it already, if one did.
fn fill_sizes<'a>(
    mine: &mut MatchingFigures,
    given: &MatchedSizes,
    estimate: &'a PdkEstimate,
    filled: &mut Option<&'a PdkEstimate>,
) -> Result<(), String> {
    let place = format!("{HAZARD}: {SIZES}");
    let which = mine.sizes.as_option().and_then(kind);
    if which != Some("unchecked")
        && let Some(earlier) = filled
    {
        return Err(format!(
            "{} gives {place}, which {} fills already: two estimates fill one figure",
            estimate.name, earlier.name
        ));
    }
    let Some(which) = which else {
        return Err(format!(
            "{} gives {place}, which the PDK doesn't answer: an estimate fills an answer that \
             the PDK leaves unchecked, with why",
            estimate.name
        ));
    };
    match kind(given) {
        None | Some("unchecked") => Err(format!(
            "{} gives {place} as {}: an estimate gives a figure or a rule",
            estimate.name,
            kind(given).unwrap_or("nothing"),
        )),
        _ if which == "unchecked" => {
            mine.sizes = MessageField::some(given.clone());
            *filled = Some(estimate);
            Ok(())
        }
        _ => Err(format!(
            "{} gives {place}, which the PDK answers by {which}: an estimate fills only what it \
             leaves out, and the PDK's own figure always wins",
            estimate.name
        )),
    }
}

/// A guideline rule's key, its string fields joined, as `_key` makes it.
fn rule_key(rule: &MatchingGuidelineRule) -> String {
    [rule.name.as_str(), rule.source.as_str()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(": ")
}

/// The figures of `own` filled from `estimated`, the estimates of
/// `matching`, as `check_estimates.filled` fills a message of the field
/// `matching`, and each fill's record.
pub fn filled(
    own: &MatchingFigures,
    estimated: &[PdkEstimate],
) -> Result<(MatchingFigures, Vec<EstimatedFigure>), String> {
    // A guideline rule is named by its intent's word, as the report names
    // the rule: a stale name would match none, and quietly leave the
    // guideline among the rules.
    for rule in &own.guideline_rules {
        if let Some(problem) = match_properties::matching_rule_problem(&rule.name) {
            return Err(format!("the PDK's guideline_rules {problem}"));
        }
    }
    let mut found = own.clone();
    let mut fills: Vec<(&PdkEstimate, &str)> = Vec::new();
    let mut sizes_by: Option<&PdkEstimate> = None;
    for estimate in estimated {
        let Some(Fills::Signoff(signoff)) = &estimate.fills else {
            return Err(format!(
                "{} is no estimate of a check's figures",
                estimate.name
            ));
        };
        let given = given_matching(estimate, signoff)?;
        if let Some(sizes) = given.sizes.as_option() {
            fill_sizes(&mut found, sizes, estimate, &mut sizes_by)?;
            if sizes_by.is_some_and(|by| std::ptr::eq(by, estimate)) {
                fills.push((estimate, SIZES));
            }
        }
        for rule in &given.guideline_rules {
            let key = rule_key(rule);
            if !found
                .guideline_rules
                .iter()
                .any(|mine| rule_key(mine) == key)
            {
                return Err(format!(
                    "{} gives {HAZARD}: guideline_rules {key}, which the PDK doesn't",
                    estimate.name
                ));
            }
        }
    }
    let records = fills
        .into_iter()
        .map(|(estimate, field)| record_of(estimate, field))
        .collect::<Result<Vec<_>, _>>()?;
    Ok((found, records))
}

/// The matching figures that `signoff`, `estimate`'s figures, gives: an
/// estimate of `matching` gives that hazard alone, and none by whose figures
/// drawing reads (`DRAWN`).
fn given_matching<'a>(
    estimate: &PdkEstimate,
    signoff: &'a Signoff,
) -> Result<&'a MatchingFigures, String> {
    // Every field that the estimate sets, in the order of their numbers,
    // as Python's `ListFields` lists them.
    let mut set: Vec<(u32, &str)> = Vec::new();
    let mut note = |number: u32, name: &'static str, is_set: bool| {
        if is_set {
            set.push((number, name));
        }
    };
    note(1, "antenna", signoff.antenna.is_set());
    note(2, "tap_distance", signoff.tap_distance.is_set());
    note(3, "well_bias", signoff.well_bias.is_set());
    note(4, "voltages", signoff.voltages.is_set());
    note(5, "resistor_currents", signoff.resistor_currents.is_set());
    note(6, "high_voltage_wells", signoff.high_voltage_wells.is_set());
    note(7, "electromigration", signoff.electromigration.is_set());
    note(8, "tap_contacts", signoff.tap_contacts.is_set());
    note(9, "contact_coverage", signoff.contact_coverage.is_set());
    note(10, "redundant_cuts", signoff.redundant_cuts.is_set());
    note(11, "aging", signoff.aging.is_set());
    note(12, "stress_migration", signoff.stress_migration.is_set());
    note(13, "density_gradients", signoff.density_gradients.is_set());
    note(14, "self_heating", signoff.self_heating.is_set());
    note(
        15,
        "substrate_injection",
        signoff.substrate_injection.is_set(),
    );
    note(16, "left_out", signoff.left_out.is_set());
    note(17, HAZARD, signoff.matching.is_set());
    note(
        18,
        "preferred_resistor_currents",
        signoff.preferred_resistor_currents.is_set(),
    );
    note(19, "matched_cuts", signoff.matched_cuts.is_set());
    note(20, "device_sizes", signoff.device_sizes.is_set());
    note(
        21,
        "package_guidelines",
        signoff.package_guidelines.is_set(),
    );
    note(22, "poly_currents", signoff.poly_currents.is_set());
    note(23, "narrow_poly", signoff.narrow_poly.is_set());
    note(24, "poly_resistance", signoff.poly_resistance.is_set());
    note(
        25,
        "mos_capacitor_area",
        signoff.mos_capacitor_area.is_set(),
    );
    note(26, "hot_carriers", signoff.hot_carriers.is_set());
    note(
        27,
        "speed_critical_fanout",
        signoff.speed_critical_fanout.is_set(),
    );
    note(
        28,
        "spec_held_guidelines",
        !signoff.spec_held_guidelines.is_empty(),
    );
    note(29, "butted_taps", signoff.butted_taps.is_set());
    note(30, "diode_bias", signoff.diode_bias.is_set());
    note(31, "guard_rings", signoff.guard_rings.is_set());
    note(
        32,
        "routing_over_resistors",
        signoff.routing_over_resistors.is_set(),
    );
    note(
        33,
        "u_shaped_diffusion",
        signoff.u_shaped_diffusion.is_set(),
    );
    note(
        34,
        "source_tap_distance",
        signoff.source_tap_distance.is_set(),
    );
    if set.is_empty() {
        return Err(format!(
            "{} fills nothing: it gives no hazard's answer",
            estimate.name
        ));
    }
    for (_, name) in &set {
        if matches!(*name, "tap_distance" | "matched_cuts") {
            return Err(format!(
                "{} gives {name}, by whose figures the rows draw: no estimate fills a figure \
                 that drawing reads, so that no layout depends on one",
                estimate.name
            ));
        }
        if *name != HAZARD {
            return Err(format!(
                "{} gives {name}, which these answers lack",
                estimate.name
            ));
        }
    }
    Ok(signoff.matching.as_option().expect("matching is set"))
}

/// The PDK's matching configuration of `own`, its figures, filled from
/// `estimated`, with `poly_resistance` beside them.
pub fn config(
    own: &MatchingFigures,
    poly_resistance: Option<&LayerResistance>,
    estimated: &[PdkEstimate],
) -> Result<MatchingConfig, String> {
    let (matching, fills) = filled(own, estimated)?;
    Ok(MatchingConfig {
        matching: MessageField::some(matching),
        poly_resistance: poly_resistance
            .cloned()
            .map_or_else(MessageField::none, MessageField::some),
        fills,
        ..Default::default()
    })
}

fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The message of the file at `path`, a `ledare.<name>`, refused where it
/// carries a field that the message doesn't.
fn decoded<M: Message + Default>(path: &Path, name: &str) -> Result<M, String> {
    let bytes = read_bytes(path)?;
    DecodeOptions::new()
        .with_unknown_field_limit(0)
        .decode_from_slice::<M>(&bytes)
        .map_err(|e| format!("{}: failed to decode ledare.{name}: {e}", path.display()))
}

fn run(argv: &[OsString]) -> Result<(), String> {
    let table = Table {
        commands: &[],
        options: &options,
    };
    let parsed = match parse_table(PROGRAM, table, STYLE, argv) {
        Ok(parsed) => parsed,
        Err(refused) => {
            eprint!("{}", refused.printed());
            std::process::exit(2);
        }
    };
    let path = |name: &str| parsed.path(name).map(PathBuf::from);
    let own: MatchingFigures = decoded(&path("--figures").expect("required"), "MatchingFigures")?;
    let resistance: Option<LayerResistance> = match path("--poly-resistance") {
        Some(found) => Some(decoded(&found, "LayerResistance")?),
        None => None,
    };
    let estimated = parsed
        .paths("--estimate")
        .into_iter()
        .map(|found| decoded::<PdkEstimate>(Path::new(found), "PdkEstimate"))
        .collect::<Result<Vec<_>, _>>()?;
    let made = config(&own, resistance.as_ref(), &estimated)?;
    let out = path("--out").expect("required");
    std::fs::write(&out, made.encode_to_vec()).map_err(|e| format!("{}: {e}", out.display()))
}

fn main() {
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    if let Err(words) = run(&argv) {
        eprintln!("{PROGRAM}: {words}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use estimate_part_rust_proto::ledare::Firmness;
    use pdk_rust_proto::ledare::Unchecked;

    fn unchecked(reason: &str) -> MatchedSizes {
        MatchedSizes {
            answer: Some(Answer::Unchecked(Box::new(Unchecked {
                reason: reason.to_string(),
                ..Default::default()
            }))),
            ..Default::default()
        }
    }

    fn multiple(by: f64) -> MatchedSizes {
        MatchedSizes {
            answer: Some(Answer::LeastMultiple(by)),
            source: "GF180MCU design manual, 10.6.2 (MP.9)".to_string(),
            guideline: true,
            ..Default::default()
        }
    }

    fn estimate(name: &str, matching: MatchingFigures) -> PdkEstimate {
        PdkEstimate {
            name: name.to_string(),
            phrase: "matched-pair size".to_string(),
            missing: "SkyWater publishes none".to_string(),
            basis: EnumValue::from(Basis::OTHER_PDK_RULE),
            firmness: EnumValue::from(Firmness::ROUGH),
            source: "GF180MCU's MP.9".to_string(),
            fills: Some(Fills::Signoff(Box::new(Signoff {
                matching: MessageField::some(matching),
                ..Default::default()
            }))),
            ..Default::default()
        }
    }

    fn sizes_of(sizes: MatchedSizes) -> MatchingFigures {
        MatchingFigures {
            sizes: MessageField::some(sizes),
            ..Default::default()
        }
    }

    #[test]
    fn the_pdks_guideline_rules_are_named_by_their_words() {
        let own = |name: &str| MatchingFigures {
            guideline_rules: vec![MatchingGuidelineRule {
                name: name.to_string(),
                source: "GF180MCU design manual, 10.6.2 (MP.13)".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert!(config(&own("same_well"), None, &[]).is_ok());
        assert_eq!(
            config(&own("same well"), None, &[]).err().as_deref(),
            Some(
                "the PDK's guideline_rules names `same well`, which is no matching rule's name: \
                 a rule is named by its intent's word, `same_well`"
            )
        );
    }

    #[test]
    fn an_estimate_fills_an_unchecked_size_whole_and_records_it() {
        let own = sizes_of(unchecked("none published"));
        let given = estimate("estimated_matched_sizes", sizes_of(multiple(2.0)));
        let made = config(&own, None, &[given]).expect("filled");
        assert_eq!(made.matching.sizes.as_option(), Some(&multiple(2.0)));
        let records: Vec<_> = made
            .fills
            .iter()
            .map(|f| {
                (
                    f.hazard.as_str(),
                    f.figure.as_str(),
                    f.field.as_str(),
                    f.held,
                )
            })
            .collect();
        assert_eq!(records, vec![("matching", "", "sizes", 0)]);
        assert!(!made.poly_resistance.is_set());
    }

    #[test]
    fn the_pdks_own_size_wins_and_two_estimates_fill_no_one_figure() {
        let own = sizes_of(multiple(3.0));
        let given = estimate("estimated_matched_sizes", sizes_of(multiple(2.0)));
        let refused = config(&own, None, &[given]).unwrap_err();
        assert!(refused.contains("answers by least_multiple"), "{refused}");

        let own = sizes_of(unchecked("none published"));
        let first = estimate("estimated_a", sizes_of(multiple(2.0)));
        let second = estimate("estimated_b", sizes_of(multiple(4.0)));
        let refused = config(&own, None, &[first, second]).unwrap_err();
        assert!(
            refused.contains("estimated_b gives matching: sizes, which estimated_a fills already"),
            "{refused}"
        );
    }

    #[test]
    fn an_estimate_of_another_hazard_or_of_nothing_is_refused() {
        let own = sizes_of(unchecked("none published"));
        let mut other = estimate("estimated_well_bias", MatchingFigures::default());
        other.fills = Some(Fills::Signoff(Box::default()));
        assert!(
            config(&own, None, std::slice::from_ref(&other))
                .unwrap_err()
                .contains("fills nothing")
        );
        let unanswered = estimate("estimated_matched_sizes", sizes_of(unchecked("still none")));
        assert!(
            config(&own, None, &[unanswered])
                .unwrap_err()
                .contains("as unchecked: an estimate gives a figure or a rule")
        );
    }
}
