// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Fills a PDK's `ledare.HotCarriers` configuration from its PDK package's
//! `ledare.PdkEstimate` read-part files and writes a
//! `ledare.HotCarriersConfig` binary proto (proposals/pdk_packages.md,
//! "Step 2's toolbox split", 2.16).
//!
//! Usage:
//!
//!     fill_hot_carriers --hot-carriers=<path> --out=<path>
//!         [--estimate=<path> ...]
//!
//! Replaces the `hot_carriers` `ANSWERS` set in Rust, following the same
//! filling rules as `ledare/pdk/check_estimates.py`'s `filled`: an estimate
//! fills only what the PDK leaves `unchecked`, the whole answer or a figure
//! of its limits, the PDK's own figure always wins, two estimates may not
//! fill one figure, and each filled figure is recorded in
//! `HotCarriersConfig.fills` with `held = 0` in the order of the estimates.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use buffa::{EnumValue, Inline, Message, MessageField};
use estimate_part_rust_proto::ledare::Basis;
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use estimates_rust_proto::ledare::PdkEstimate;
use estimates_rust_proto::ledare::pdk_estimate::Fills;
use hot_carriers_config_rust_proto::ledare::HotCarriersConfig;
use signoff_command::{Help, Option_, Stored, Style, Table, parse_table};
use signoff_rust_proto::ledare::hot_carrier_figure::Figure;
use signoff_rust_proto::ledare::hot_carriers::Answer;
use signoff_rust_proto::ledare::{HotCarrierFigure, HotCarrierFigures, HotCarriers, Signoff};

const PROGRAM: &str = "fill_hot_carriers";
const HAZARD: &str = "hot_carriers";

const STYLE: Style = Style {
    help: Help::None,
    stored: Stored::Once,
};

fn options(_: &str) -> Vec<Option_> {
    vec![
        Option_::stored("--hot-carriers", true).path(),
        Option_::appended("--estimate").path(),
        Option_::stored("--out", true).path(),
    ]
}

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

/// A fill's record, in the words that a report keeps (`Fill.record` in
/// check_estimates.py), holding nothing yet.
fn record_of(estimate: &PdkEstimate, figure: &str, field: &str) -> Result<EstimatedFigure, String> {
    let firmness = estimates::firmness_words(estimate.firmness)
        .ok_or_else(|| format!("{} states no firmness, which its words name", estimate.name))?;
    let estimated = estimates::estimated_words(estimate.firmness)
        .ok_or_else(|| format!("{} states no firmness, which its words name", estimate.name))?;
    let basis = basis_words(estimate.basis)
        .ok_or_else(|| format!("{} states no basis, which its words name", estimate.name))?;
    Ok(EstimatedFigure {
        hazard: HAZARD.to_string(),
        figure: figure.to_string(),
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

fn where_text(figure: &str, field: &str) -> String {
    let mut parts = vec![HAZARD];
    if !figure.is_empty() {
        parts.push(figure);
    }
    if !field.is_empty() {
        parts.push(field);
    }
    parts.join(": ")
}

fn place_of(figure: &str, field: &str) -> Vec<String> {
    let mut place: Vec<String> = if figure.is_empty() {
        Vec::new()
    } else {
        figure.split(": ").map(str::to_string).collect()
    };
    if !field.is_empty() {
        place.push(field.to_string());
    }
    place
}

/// A fill made, as `check_estimates.Fill` holds it: its figure, its field
/// and its estimate, whose words are read only once every estimate's
/// figures are held.
struct PendingFill<'a> {
    figure: String,
    field: String,
    estimate: &'a PdkEstimate,
}

/// The earlier fill within which `place` lies, the innermost where several
/// do, unless not `covering`, or, where `place` is filled `whole`, one that
/// lies within it (`_earlier`).
fn earlier_fill<'a>(
    fills: &'a [PendingFill<'a>],
    place: &[String],
    whole: bool,
    covering: bool,
) -> Option<&'a PendingFill<'a>> {
    fills
        .iter()
        .filter(|fill| {
            let fill_place = place_of(&fill.figure, &fill.field);
            (covering
                && place.len() >= fill_place.len()
                && place[..fill_place.len()] == fill_place[..])
                || (whole
                    && fill_place.len() >= place.len()
                    && fill_place[..place.len()] == place[..])
        })
        .max_by_key(|fill| place_of(&fill.figure, &fill.field).len())
}

/// Refuses a figure that an earlier estimate filled (`_refuse_earlier`).
fn refuse_earlier(
    fills: &[PendingFill<'_>],
    figure: &str,
    field: &str,
    estimate: &PdkEstimate,
    whole: bool,
    covering: bool,
) -> Result<(), String> {
    if let Some(earlier) = earlier_fill(fills, &place_of(figure, field), whole, covering) {
        return Err(format!(
            "{} gives {}, which {} fills already: two estimates fill one figure",
            estimate.name,
            where_text(figure, field),
            earlier.estimate.name,
        ));
    }
    Ok(())
}

fn answer_kind(answer: &HotCarriers) -> Option<&'static str> {
    match &answer.answer {
        Some(Answer::Limits(_)) => Some("limits"),
        Some(Answer::Deck(_)) => Some("deck"),
        Some(Answer::Unchecked(_)) => Some("unchecked"),
        None => None,
    }
}

fn figure_kind(figure: &HotCarrierFigure) -> Option<&'static str> {
    match &figure.figure {
        Some(Figure::Fraction(_)) => Some("fraction"),
        Some(Figure::PerSquare(_)) => Some("per_square"),
        Some(Figure::Unchecked(_)) => Some("unchecked"),
        None => None,
    }
}

/// Fills `mine`, one of the limits' figures, `field` ("drain" or
/// "current"), from `given`, an estimate's (`_fill` of a figure's oneof).
fn fill_figure<'a>(
    field: &str,
    mine: &mut MessageField<HotCarrierFigure, Inline<HotCarrierFigure>>,
    given: &HotCarrierFigure,
    estimate: &'a PdkEstimate,
    fills: &mut Vec<PendingFill<'a>>,
) -> Result<(), String> {
    let which = mine.as_option().and_then(figure_kind);
    if !matches!(which, Some("unchecked")) {
        refuse_earlier(fills, "", field, estimate, false, true)?;
    }
    let Some(which) = which else {
        return Err(format!(
            "{} gives {}, which the PDK doesn't answer: an estimate fills an answer that the \
             PDK leaves unchecked, with why",
            estimate.name,
            where_text("", field),
        ));
    };
    let given_which = figure_kind(given);
    if matches!(given_which, None | Some("unchecked")) {
        return Err(format!(
            "{} gives {} as {}: an estimate gives a figure or a rule",
            estimate.name,
            where_text("", field),
            given_which.unwrap_or("nothing"),
        ));
    }
    if which == "unchecked" {
        refuse_earlier(fills, "", field, estimate, true, false)?;
        *mine = MessageField::some(given.clone());
        fills.push(PendingFill {
            figure: String::new(),
            field: field.to_string(),
            estimate,
        });
        return Ok(());
    }
    Err(format!(
        "{} gives {}, which the PDK answers by {which}: an estimate fills only what it leaves \
         out, and the PDK's own figure always wins",
        estimate.name,
        where_text("", field),
    ))
}

/// Fills `mine`, the PDK's limits, from `given`, an estimate's, field by
/// field in their numbers' order (`_merge`).
fn fill_limits<'a>(
    mine: &mut HotCarrierFigures,
    given: &HotCarrierFigures,
    estimate: &'a PdkEstimate,
    fills: &mut Vec<PendingFill<'a>>,
) -> Result<(), String> {
    if let Some(drain) = given.drain.as_option() {
        fill_figure("drain", &mut mine.drain, drain, estimate, fills)?;
    }
    if let Some(current) = given.current.as_option() {
        fill_figure("current", &mut mine.current, current, estimate, fills)?;
    }
    Ok(())
}

/// Fills `answers`, the PDK's answer, from `given`, an estimate's (`_fill`
/// of the hazard's answer).
fn fill_hazard<'a>(
    answers: &mut HotCarriers,
    given: &HotCarriers,
    estimate: &'a PdkEstimate,
    fills: &mut Vec<PendingFill<'a>>,
) -> Result<(), String> {
    let mine_which = answer_kind(answers);
    if !matches!(mine_which, Some("unchecked" | "limits")) {
        refuse_earlier(fills, "", "", estimate, false, true)?;
    }
    let Some(which) = mine_which else {
        return Err(format!(
            "{} gives {HAZARD}, which the PDK doesn't answer: an estimate fills an answer that \
             the PDK leaves unchecked, with why",
            estimate.name
        ));
    };
    let given_which = answer_kind(given);
    if matches!(given_which, None | Some("unchecked")) {
        return Err(format!(
            "{} gives {HAZARD} as {}: an estimate gives a figure or a rule",
            estimate.name,
            given_which.unwrap_or("nothing"),
        ));
    }
    match which {
        "unchecked" => {
            refuse_earlier(fills, "", "", estimate, true, false)?;
            *answers = given.clone();
            fills.push(PendingFill {
                figure: String::new(),
                field: String::new(),
                estimate,
            });
            Ok(())
        }
        "limits" => {
            let mut stray: Vec<&str> = Vec::new();
            if let Some(other) = given_which
                && other != "limits"
            {
                stray.push(other);
            }
            if given.guideline {
                stray.push("guideline");
            }
            if !given.source.is_empty() {
                stray.push("source");
            }
            if !stray.is_empty() {
                refuse_earlier(fills, "", "", estimate, false, true)?;
                return Err(format!(
                    "{} gives {HAZARD}'s {}, which the PDK answers by its figures: an estimate \
                     fills only figures that it leaves out",
                    estimate.name,
                    stray.join(", "),
                ));
            }
            let Some(Answer::Limits(mine_limits)) = &mut answers.answer else {
                unreachable!("matched limits")
            };
            let Some(Answer::Limits(given_limits)) = &given.answer else {
                unreachable!("checked non-limits above")
            };
            fill_limits(mine_limits, given_limits, estimate, fills)
        }
        other => Err(format!(
            "{} gives {HAZARD}, which the PDK answers by {other}: an estimate fills only what it \
             leaves out, and the PDK's own figure always wins",
            estimate.name
        )),
    }
}

/// `own`, the PDK's answer, filled from `estimated`, the PDK package's
/// estimates' read parts in their names' order, with each fill's record.
pub fn fill_hot_carriers(
    own: &HotCarriers,
    estimated: &[PdkEstimate],
) -> Result<HotCarriersConfig, String> {
    let mut answers = own.clone();
    let mut pending: Vec<PendingFill<'_>> = Vec::new();
    for estimate in estimated {
        let Some(Fills::Signoff(signoff)) = &estimate.fills else {
            return Err(format!(
                "{} is no estimate of a check's figures",
                estimate.name
            ));
        };
        let Signoff {
            antenna,
            tap_distance,
            well_bias,
            voltages,
            resistor_currents,
            high_voltage_wells,
            electromigration,
            tap_contacts,
            contact_coverage,
            redundant_cuts,
            aging,
            stress_migration,
            density_gradients,
            self_heating,
            substrate_injection,
            left_out,
            matching,
            preferred_resistor_currents,
            matched_cuts,
            device_sizes,
            package_guidelines,
            poly_currents,
            narrow_poly,
            poly_resistance,
            mos_capacitor_area,
            hot_carriers,
            speed_critical_fanout,
            spec_held_guidelines,
            butted_taps,
            diode_bias,
            guard_rings,
            routing_over_resistors,
            u_shaped_diffusion,
            source_tap_distance,
            __buffa_unknown_fields: _,
        } = &**signoff;
        // In ascending field-number order, as Python's `ListFields()`.
        let fields: [(&str, bool); 34] = [
            ("antenna", antenna.is_set()),
            ("tap_distance", tap_distance.is_set()),
            ("well_bias", well_bias.is_set()),
            ("voltages", voltages.is_set()),
            ("resistor_currents", resistor_currents.is_set()),
            ("high_voltage_wells", high_voltage_wells.is_set()),
            ("electromigration", electromigration.is_set()),
            ("tap_contacts", tap_contacts.is_set()),
            ("contact_coverage", contact_coverage.is_set()),
            ("redundant_cuts", redundant_cuts.is_set()),
            ("aging", aging.is_set()),
            ("stress_migration", stress_migration.is_set()),
            ("density_gradients", density_gradients.is_set()),
            ("self_heating", self_heating.is_set()),
            ("substrate_injection", substrate_injection.is_set()),
            ("left_out", left_out.is_set()),
            ("matching", matching.is_set()),
            (
                "preferred_resistor_currents",
                preferred_resistor_currents.is_set(),
            ),
            ("matched_cuts", matched_cuts.is_set()),
            ("device_sizes", device_sizes.is_set()),
            ("package_guidelines", package_guidelines.is_set()),
            ("poly_currents", poly_currents.is_set()),
            ("narrow_poly", narrow_poly.is_set()),
            ("poly_resistance", poly_resistance.is_set()),
            ("mos_capacitor_area", mos_capacitor_area.is_set()),
            ("hot_carriers", hot_carriers.is_set()),
            ("speed_critical_fanout", speed_critical_fanout.is_set()),
            ("spec_held_guidelines", !spec_held_guidelines.is_empty()),
            ("butted_taps", butted_taps.is_set()),
            ("diode_bias", diode_bias.is_set()),
            ("guard_rings", guard_rings.is_set()),
            ("routing_over_resistors", routing_over_resistors.is_set()),
            ("u_shaped_diffusion", u_shaped_diffusion.is_set()),
            ("source_tap_distance", source_tap_distance.is_set()),
        ];
        if !fields.iter().any(|(_, set)| *set) {
            return Err(format!(
                "{} fills nothing: it gives no hazard's answer",
                estimate.name
            ));
        }
        for (field_name, set) in fields {
            if !set {
                continue;
            }
            if field_name == "tap_distance" || field_name == "matched_cuts" {
                return Err(format!(
                    "{} gives {field_name}, by whose figures the rows draw: no estimate fills a \
                     figure that drawing reads, so that no layout depends on one",
                    estimate.name
                ));
            }
            if field_name != HAZARD {
                return Err(format!(
                    "{} gives {field_name}, which the PDK doesn't answer: hot_carriers_config \
                     fills {HAZARD} alone",
                    estimate.name
                ));
            }
            let given = hot_carriers.as_option().expect("hot_carriers is set");
            fill_hazard(&mut answers, given, estimate, &mut pending)?;
        }
    }
    // The records, once every estimate's figures are held, as the fill's
    // words are read only then.
    let mut fills = Vec::with_capacity(pending.len());
    for fill in &pending {
        fills.push(record_of(fill.estimate, &fill.figure, &fill.field)?);
    }
    Ok(HotCarriersConfig {
        own: MessageField::some(own.clone()),
        answers: MessageField::some(answers),
        fills,
        ..Default::default()
    })
}

fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn parse_estimate(path: &Path) -> Result<PdkEstimate, String> {
    let bytes = read_bytes(path)?;
    let found = build_decode::decode::<PdkEstimate>(&bytes).map_err(|e| {
        format!(
            "{}: failed to decode ledare.PdkEstimate: {e}",
            path.display()
        )
    })?;
    build_decode::options()
        .with_unknown_field_limit(0)
        .decode_from_slice::<PdkEstimate>(&bytes)
        .map_err(|_| {
            format!(
                "{}: estimate {} has fields that a PdkEstimate doesn't carry",
                path.display(),
                found.name
            )
        })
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
    let own_path = PathBuf::from(
        parsed
            .path("--hot-carriers")
            .expect("required --hot-carriers"),
    );
    let out_path = PathBuf::from(parsed.path("--out").expect("required --out"));
    let estimate_paths: Vec<PathBuf> = parsed
        .paths("--estimate")
        .into_iter()
        .map(PathBuf::from)
        .collect();
    let own_bytes = read_bytes(&own_path)?;
    let own = build_decode::decode::<HotCarriers>(&own_bytes).map_err(|e| {
        format!(
            "{}: failed to decode ledare.HotCarriers: {e}",
            own_path.display()
        )
    })?;
    let mut parts: Vec<PdkEstimate> = Vec::with_capacity(estimate_paths.len());
    for path in &estimate_paths {
        parts.push(parse_estimate(path)?);
    }
    let filled = fill_hot_carriers(&own, &parts)?;
    std::fs::write(&out_path, filled.encode_to_vec())
        .map_err(|e| format!("{}: {e}", out_path.display()))
}

fn main() {
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    if let Err(err) = run(&argv) {
        eprintln!("{PROGRAM}: {err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use estimate_part_rust_proto::ledare::Firmness;
    use pdk_rust_proto::ledare::Unchecked;
    use quantity_rust_proto::ledare::Quantity;

    fn unchecked(reason: &str) -> MessageField<HotCarrierFigure, Inline<HotCarrierFigure>> {
        MessageField::some(HotCarrierFigure {
            figure: Some(Figure::Unchecked(Box::new(Unchecked {
                reason: reason.to_string(),
                ..Default::default()
            }))),
            ..Default::default()
        })
    }

    /// gf180mcuD's answer: limits whose figures are both unchecked.
    fn limits_own() -> HotCarriers {
        HotCarriers {
            source: "a manual".to_string(),
            guideline: true,
            answer: Some(Answer::Limits(Box::new(HotCarrierFigures {
                drain: unchecked("no V_DS"),
                current: unchecked("no current"),
                ..Default::default()
            }))),
            ..Default::default()
        }
    }

    fn drain(fraction: f64) -> HotCarriers {
        HotCarriers {
            answer: Some(Answer::Limits(Box::new(HotCarrierFigures {
                drain: MessageField::some(HotCarrierFigure {
                    figure: Some(Figure::Fraction(fraction)),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            ..Default::default()
        }
    }

    fn current(na: f64) -> HotCarriers {
        HotCarriers {
            answer: Some(Answer::Limits(Box::new(HotCarrierFigures {
                current: MessageField::some(HotCarrierFigure {
                    figure: Some(Figure::PerSquare(Box::new(Quantity {
                        value: Some(na),
                        unit: Some("nA".to_string()),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            ..Default::default()
        }
    }

    fn estimate(name: &str, hot_carriers: HotCarriers) -> PdkEstimate {
        PdkEstimate {
            name: name.to_string(),
            phrase: "a phrase".to_string(),
            missing: "what is missing".to_string(),
            basis: EnumValue::from(Basis::RULE_OF_THUMB),
            firmness: EnumValue::from(Firmness::ROUGH),
            source: "a source".to_string(),
            fills: Some(Fills::Signoff(Box::new(Signoff {
                hot_carriers: MessageField::some(hot_carriers),
                ..Default::default()
            }))),
            ..Default::default()
        }
    }

    #[test]
    fn fills_each_unchecked_figure_in_order() {
        let own = limits_own();
        let found = fill_hot_carriers(
            &own,
            &[
                estimate("estimated_hot_carriers", drain(0.5)),
                estimate("estimated_hot_carriers_current", current(100.0)),
            ],
        )
        .expect("fills");
        assert_eq!(found.own.as_option(), Some(&own));
        let Some(Answer::Limits(limits)) = &found.answers.answer else {
            panic!("limits");
        };
        assert_eq!(
            limits.drain.as_option().and_then(|f| f.figure.clone()),
            Some(Figure::Fraction(0.5))
        );
        assert_eq!(
            limits.current.as_option().and_then(figure_kind),
            Some("per_square")
        );
        assert_eq!(
            found
                .fills
                .iter()
                .map(|f| (f.estimate.as_str(), f.field.as_str(), f.basis.as_str()))
                .collect::<Vec<_>>(),
            vec![
                ("estimated_hot_carriers", "drain", "a rule of thumb"),
                (
                    "estimated_hot_carriers_current",
                    "current",
                    "a rule of thumb"
                ),
            ]
        );
    }

    #[test]
    fn fills_an_unchecked_answer_whole_then_a_figure_within() {
        let own = HotCarriers {
            answer: Some(Answer::Unchecked(Box::new(Unchecked {
                reason: "none".to_string(),
                ..Default::default()
            }))),
            ..Default::default()
        };
        let mut whole = drain(0.5);
        whole.guideline = true;
        whole.source = "estimated".to_string();
        if let Some(Answer::Limits(limits)) = &mut whole.answer {
            limits.current = unchecked("left");
        }
        let found = fill_hot_carriers(
            &own,
            &[
                estimate("estimated_hot_carriers", whole),
                estimate("estimated_hot_carriers_current", current(100.0)),
            ],
        )
        .expect("fills");
        assert_eq!(
            found
                .fills
                .iter()
                .map(|f| (f.figure.as_str(), f.field.as_str()))
                .collect::<Vec<_>>(),
            vec![("", ""), ("", "current")]
        );
        assert!(found.answers.guideline);
    }

    #[test]
    fn unestimated_config_is_unchanged() {
        let own = limits_own();
        let found = fill_hot_carriers(&own, &[]).expect("fills");
        assert_eq!(found.answers.as_option(), Some(&own));
        assert!(found.fills.is_empty());
    }

    #[test]
    fn refuses_what_the_pdk_gives_and_a_second_fill() {
        let mut own = limits_own();
        if let Some(Answer::Limits(limits)) = &mut own.answer {
            limits.drain = MessageField::some(HotCarrierFigure {
                figure: Some(Figure::Fraction(0.4)),
                ..Default::default()
            });
        }
        let err =
            fill_hot_carriers(&own, &[estimate("estimated_hot_carriers", drain(0.5))]).unwrap_err();
        assert_eq!(
            err,
            "estimated_hot_carriers gives hot_carriers: drain, which the PDK answers by \
             fraction: an estimate fills only what it leaves out, and the PDK's own figure \
             always wins"
        );
        let err = fill_hot_carriers(
            &limits_own(),
            &[
                estimate("estimated_a", drain(0.5)),
                estimate("estimated_b", drain(0.6)),
            ],
        )
        .unwrap_err();
        assert_eq!(
            err,
            "estimated_b gives hot_carriers: drain, which estimated_a fills already: two \
             estimates fill one figure"
        );
        let mut sourced = drain(0.5);
        sourced.source = "mine".to_string();
        let err =
            fill_hot_carriers(&limits_own(), &[estimate("estimated_a", sourced)]).unwrap_err();
        assert!(err.contains("hot_carriers's source, which the PDK answers by its figures"));
    }

    #[test]
    fn refuses_another_hazard() {
        let other = PdkEstimate {
            name: "estimated_well_bias".to_string(),
            fills: Some(Fills::Signoff(Box::new(Signoff {
                well_bias: MessageField::some(Default::default()),
                ..Default::default()
            }))),
            ..Default::default()
        };
        let err = fill_hot_carriers(&limits_own(), &[other]).unwrap_err();
        assert!(
            err.contains("hot_carriers_config fills hot_carriers alone"),
            "{err}"
        );
    }
}
