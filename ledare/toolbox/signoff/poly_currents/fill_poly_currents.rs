// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Fills a PDK's `ledare.PolyCurrents` configuration (for either
//! `poly_currents` or `narrow_poly`) from its PDK package's
//! `ledare.PdkEstimate` read-part files, bundles poly's `ledare.LayerResistance`,
//! and writes a `ledare.PolyCurrentsConfig` binary proto
//! (proposals/pdk_packages.md, "Step 2's toolbox split", 2.15).
//!
//! Usage:
//!
//!     fill_poly_currents --hazard=<poly_currents|narrow_poly>
//!         --poly-currents=<path> --poly-resistance=<path> --out=<path>
//!         [--estimate=<path> ...]
//!
//! Follows the same filling rules as `ledare/pdk/check_estimates.py`'s
//! `filled`: an estimate fills only what the PDK leaves `unchecked` (including
//! a second estimate filling an inner figure left `unchecked` by an earlier
//! whole-hazard fill, as `estimated_narrow_poly_drop` does after
//! `estimated_narrow_poly` on sky130A), the PDK's own figure always wins, two
//! estimates may not fill one figure, and each filled figure is recorded in
//! `PolyCurrentsConfig.fills` with `held = 0` in the order of the estimates.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use buffa::{DecodeOptions, EnumValue, Inline, Message, MessageField};
use estimate_part_rust_proto::ledare::Basis;
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use estimates_rust_proto::ledare::PdkEstimate;
use estimates_rust_proto::ledare::pdk_estimate::Fills;
use pdk_rust_proto::ledare::LayerResistance;
use poly_currents_config_rust_proto::ledare::PolyCurrentsConfig;
use signoff_command::{Help, Option_, Stored, Style, Table, parse_table};
use signoff_rust_proto::ledare::poly_currents::Answer;
use signoff_rust_proto::ledare::poly_figure::Figure;
use signoff_rust_proto::ledare::{PolyCurrents, PolyFigure, PolyFigures, Signoff};

const PROGRAM: &str = "fill_poly_currents";
const POLY_CURRENTS: &str = "poly_currents";
const NARROW_POLY: &str = "narrow_poly";

const STYLE: Style = Style {
    help: Help::None,
    stored: Stored::Once,
};

fn options(_: &str) -> Vec<Option_> {
    vec![
        Option_::stored("--hazard", true).nonempty(),
        Option_::stored("--poly-currents", true).path(),
        Option_::stored("--poly-resistance", true).path(),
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

fn record_of(
    hazard: &str,
    estimate: &PdkEstimate,
    figure: &str,
    field: &str,
) -> Result<EstimatedFigure, String> {
    let firmness = estimates::firmness_words(estimate.firmness)
        .ok_or_else(|| format!("{} states no firmness, which its words name", estimate.name))?;
    let estimated = estimates::estimated_words(estimate.firmness)
        .ok_or_else(|| format!("{} states no firmness, which its words name", estimate.name))?;
    let basis = basis_words(estimate.basis)
        .ok_or_else(|| format!("{} states no basis, which its words name", estimate.name))?;
    Ok(EstimatedFigure {
        hazard: hazard.to_string(),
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

fn where_text(hazard: &str, figure: &str, field: &str) -> String {
    let mut parts = vec![hazard];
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

struct PendingFill<'a> {
    figure: String,
    field: String,
    estimate: &'a PdkEstimate,
}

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

fn refuse_earlier(
    fills: &[PendingFill<'_>],
    hazard: &str,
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
            where_text(hazard, figure, field),
            earlier.estimate.name,
        ));
    }
    Ok(())
}

fn answer_kind(answer: &PolyCurrents) -> Option<&'static str> {
    match &answer.answer {
        Some(Answer::Limits(_)) => Some("limits"),
        Some(Answer::Deck(_)) => Some("deck"),
        Some(Answer::Unchecked(_)) => Some("unchecked"),
        None => None,
    }
}

fn figure_kind(figure: &PolyFigure) -> Option<&'static str> {
    match &figure.figure {
        Some(Figure::AtMost(_)) => Some("at_most"),
        Some(Figure::LeastWidthMultiple(_)) => Some("least_width_multiple"),
        Some(Figure::Unchecked(_)) => Some("unchecked"),
        Some(Figure::Drop(_)) => Some("drop"),
        None => None,
    }
}

fn fill_poly_figure<'a>(
    hazard: &str,
    mine_slot: &mut MessageField<PolyFigure, Inline<PolyFigure>>,
    given_slot: &MessageField<PolyFigure, Inline<PolyFigure>>,
    field: &str,
    estimate: &'a PdkEstimate,
    fills: &mut Vec<PendingFill<'a>>,
) -> Result<(), String> {
    let Some(given) = given_slot.as_option() else {
        return Ok(());
    };
    let mine_which = mine_slot.as_option().and_then(figure_kind);
    if mine_which != Some("unchecked") {
        refuse_earlier(fills, hazard, "", field, estimate, false, true)?;
    }
    let Some(which) = mine_which else {
        return Err(format!(
            "{} gives {}, which the PDK doesn't answer: an estimate fills an answer that the PDK \
             leaves unchecked, with why",
            estimate.name,
            where_text(hazard, "", field),
        ));
    };
    let given_which = figure_kind(given);
    if matches!(given_which, None | Some("unchecked")) {
        return Err(format!(
            "{} gives {} as {}: an estimate gives a figure or a rule",
            estimate.name,
            where_text(hazard, "", field),
            given_which.unwrap_or("nothing"),
        ));
    }
    if which == "unchecked" {
        refuse_earlier(fills, hazard, "", field, estimate, true, false)?;
        *mine_slot = MessageField::some(given.clone());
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
        where_text(hazard, "", field),
    ))
}

fn fill_limits<'a>(
    hazard: &str,
    mine: &mut PolyFigures,
    given: &PolyFigures,
    estimate: &'a PdkEstimate,
    fills: &mut Vec<PendingFill<'a>>,
) -> Result<(), String> {
    let PolyFigures {
        figure: given_figure,
        drop: given_drop,
        __buffa_unknown_fields: _,
    } = given;
    fill_poly_figure(
        hazard,
        &mut mine.figure,
        given_figure,
        "figure",
        estimate,
        fills,
    )?;
    fill_poly_figure(hazard, &mut mine.drop, given_drop, "drop", estimate, fills)?;
    Ok(())
}

fn fill_hazard<'a>(
    hazard: &str,
    answers: &mut PolyCurrents,
    given: &PolyCurrents,
    estimate: &'a PdkEstimate,
    fills: &mut Vec<PendingFill<'a>>,
) -> Result<(), String> {
    let mine_which = answer_kind(answers);
    if !matches!(mine_which, Some("unchecked" | "limits")) {
        refuse_earlier(fills, hazard, "", "", estimate, false, true)?;
    }
    let Some(which) = mine_which else {
        return Err(format!(
            "{} gives {hazard}, which the PDK doesn't answer: an estimate fills an answer that \
             the PDK leaves unchecked, with why",
            estimate.name
        ));
    };
    let given_which = answer_kind(given);
    if matches!(given_which, None | Some("unchecked")) {
        return Err(format!(
            "{} gives {hazard} as {}: an estimate gives a figure or a rule",
            estimate.name,
            given_which.unwrap_or("nothing"),
        ));
    }
    match which {
        "unchecked" => {
            refuse_earlier(fills, hazard, "", "", estimate, true, false)?;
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
                refuse_earlier(fills, hazard, "", "", estimate, false, true)?;
                return Err(format!(
                    "{} gives {hazard}'s {}, which the PDK answers by its figures: an estimate \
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
            fill_limits(hazard, mine_limits, given_limits, estimate, fills)
        }
        other => Err(format!(
            "{} gives {hazard}, which the PDK answers by {other}: an estimate fills only what it \
             leaves out, and the PDK's own figure always wins",
            estimate.name
        )),
    }
}

/// Fills `own` for `hazard` (`poly_currents` or `narrow_poly`) from
/// `estimated` (`PdkEstimate` read parts), bundling `poly_resistance` into a
/// compiled `ledare.PolyCurrentsConfig`.
pub fn fill_poly_currents(
    hazard: &str,
    own: &PolyCurrents,
    poly_resistance: &LayerResistance,
    estimated: &[PdkEstimate],
) -> Result<PolyCurrentsConfig, String> {
    if hazard != POLY_CURRENTS && hazard != NARROW_POLY {
        return Err(format!(
            "unsupported hazard {hazard:?}: expected {POLY_CURRENTS:?} or {NARROW_POLY:?}"
        ));
    }
    let mut answers = own.clone();
    let mut pending_fills: Vec<PendingFill<'_>> = Vec::new();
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
            poly_resistance: signoff_poly_resistance,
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

        // Checked in ascending proto field-number order to match Python `ListFields()`.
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
            ("poly_resistance", signoff_poly_resistance.is_set()),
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
            if field_name == hazard {
                let given = if hazard == POLY_CURRENTS {
                    poly_currents.as_option().expect("poly_currents is set")
                } else {
                    narrow_poly.as_option().expect("narrow_poly is set")
                };
                fill_hazard(hazard, &mut answers, given, estimate, &mut pending_fills)?;
            } else {
                return Err(format!(
                    "{} gives {field_name}, which the PDK doesn't answer: \
                     poly_currents_config fills {hazard} alone",
                    estimate.name
                ));
            }
        }
    }
    let fills = pending_fills
        .into_iter()
        .map(|pending| record_of(hazard, pending.estimate, &pending.figure, &pending.field))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(PolyCurrentsConfig {
        own: MessageField::some(own.clone()),
        answers: MessageField::some(answers),
        poly_resistance: MessageField::some(poly_resistance.clone()),
        fills,
        ..Default::default()
    })
}

fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn parse_estimate(path: &Path) -> Result<PdkEstimate, String> {
    let bytes = read_bytes(path)?;
    let found = PdkEstimate::decode_from_slice(&bytes).map_err(|e| {
        format!(
            "{}: failed to decode ledare.PdkEstimate: {e}",
            path.display()
        )
    })?;
    DecodeOptions::new()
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
    let hazard = parsed.one("--hazard");
    let poly_path = PathBuf::from(
        parsed
            .path("--poly-currents")
            .expect("required --poly-currents"),
    );
    let resistance_path = PathBuf::from(
        parsed
            .path("--poly-resistance")
            .expect("required --poly-resistance"),
    );
    let out_path = PathBuf::from(parsed.path("--out").expect("required --out"));
    let estimate_paths: Vec<PathBuf> = parsed
        .paths("--estimate")
        .into_iter()
        .map(PathBuf::from)
        .collect();

    let own_bytes = read_bytes(&poly_path)?;
    let own = PolyCurrents::decode_from_slice(&own_bytes).map_err(|e| {
        format!(
            "{}: failed to decode ledare.PolyCurrents: {e}",
            poly_path.display()
        )
    })?;
    let resistance_bytes = read_bytes(&resistance_path)?;
    let poly_resistance = LayerResistance::decode_from_slice(&resistance_bytes).map_err(|e| {
        format!(
            "{}: failed to decode ledare.LayerResistance: {e}",
            resistance_path.display()
        )
    })?;
    let mut parts: Vec<PdkEstimate> = Vec::with_capacity(estimate_paths.len());
    for path in &estimate_paths {
        parts.push(parse_estimate(path)?);
    }
    let config = fill_poly_currents(hazard, &own, &poly_resistance, &parts)?;
    std::fs::write(&out_path, config.encode_to_vec())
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

    fn quantity(value: f64, unit: &str) -> Quantity {
        Quantity {
            value: Some(value),
            unit: Some(unit.to_string()),
            ..Default::default()
        }
    }

    fn sample_resistance() -> LayerResistance {
        LayerResistance {
            layer: "poly".to_string(),
            typical: MessageField::some(quantity(7.3, "ohm")),
            high: MessageField::some(quantity(15.0, "ohm")),
            low: MessageField::some(quantity(1.0, "ohm")),
            ..Default::default()
        }
    }

    fn unchecked_figure(reason: &str) -> MessageField<PolyFigure, Inline<PolyFigure>> {
        MessageField::some(PolyFigure {
            figure: Some(Figure::Unchecked(Box::new(Unchecked {
                reason: reason.to_string(),
                ..Default::default()
            }))),
            ..Default::default()
        })
    }

    fn unchecked_own(reason: &str) -> PolyCurrents {
        PolyCurrents {
            answer: Some(Answer::Unchecked(Box::new(Unchecked {
                reason: reason.to_string(),
                ..Default::default()
            }))),
            ..Default::default()
        }
    }

    fn make_estimate(name: &str, signoff: Signoff) -> PdkEstimate {
        PdkEstimate {
            name: name.to_string(),
            phrase: "narrow poly".to_string(),
            missing: "missing from manual".to_string(),
            basis: EnumValue::from(Basis::OTHER_PDK_RULE),
            firmness: EnumValue::from(Firmness::ROUGH),
            source: "other PDK".to_string(),
            fills: Some(Fills::Signoff(Box::new(signoff))),
            ..Default::default()
        }
    }

    #[test]
    fn fills_two_stage_narrow_poly_and_refuses_duplicate_inner_fills() {
        let own = unchecked_own("no narrow poly guideline");
        let res = sample_resistance();
        let whole = make_estimate(
            "estimated_narrow_poly",
            Signoff {
                narrow_poly: MessageField::some(PolyCurrents {
                    source: "GF180MCU design manual, 5.3 item 4".to_string(),
                    guideline: true,
                    answer: Some(Answer::Limits(Box::new(PolyFigures {
                        figure: MessageField::some(PolyFigure {
                            figure: Some(Figure::LeastWidthMultiple(2.0)),
                            ..Default::default()
                        }),
                        drop: unchecked_figure("no drop"),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        let drop_est = make_estimate(
            "estimated_narrow_poly_drop",
            Signoff {
                narrow_poly: MessageField::some(PolyCurrents {
                    answer: Some(Answer::Limits(Box::new(PolyFigures {
                        drop: MessageField::some(PolyFigure {
                            figure: Some(Figure::Drop(Box::new(quantity(1.0, "mV")))),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );

        let config =
            fill_poly_currents(NARROW_POLY, &own, &res, &[whole.clone(), drop_est.clone()])
                .expect("two-stage narrow_poly fill succeeds");
        assert_eq!(config.own.as_option(), Some(&own));
        assert_eq!(config.poly_resistance.as_option(), Some(&res));
        assert_eq!(
            config
                .fills
                .iter()
                .map(|f| (
                    f.hazard.as_str(),
                    f.figure.as_str(),
                    f.field.as_str(),
                    f.estimate.as_str(),
                    f.held,
                ))
                .collect::<Vec<_>>(),
            vec![
                ("narrow_poly", "", "", "estimated_narrow_poly", 0),
                ("narrow_poly", "", "drop", "estimated_narrow_poly_drop", 0),
            ]
        );
        let Some(Answer::Limits(limits)) = &config.answers.answer else {
            panic!("expected limits");
        };
        assert_eq!(limits.figure.figure, Some(Figure::LeastWidthMultiple(2.0)));
        assert_eq!(
            limits.drop.figure,
            Some(Figure::Drop(Box::new(quantity(1.0, "mV"))))
        );

        // A third estimate trying to fill `drop` cites `estimated_narrow_poly_drop`.
        let dup_drop = make_estimate(
            "estimated_c",
            Signoff {
                narrow_poly: MessageField::some(PolyCurrents {
                    answer: Some(Answer::Limits(Box::new(PolyFigures {
                        drop: MessageField::some(PolyFigure {
                            figure: Some(Figure::Drop(Box::new(quantity(2.0, "mV")))),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        let err = fill_poly_currents(
            NARROW_POLY,
            &own,
            &res,
            &[whole.clone(), drop_est.clone(), dup_drop],
        )
        .unwrap_err();
        assert!(
            err.contains(
                "estimated_c gives narrow_poly: drop, which estimated_narrow_poly_drop fills already"
            ),
            "{err}"
        );

        // A third estimate trying to fill `figure` cites `estimated_narrow_poly`.
        let dup_figure = make_estimate(
            "estimated_d",
            Signoff {
                narrow_poly: MessageField::some(PolyCurrents {
                    answer: Some(Answer::Limits(Box::new(PolyFigures {
                        figure: MessageField::some(PolyFigure {
                            figure: Some(Figure::LeastWidthMultiple(3.0)),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        let err = fill_poly_currents(NARROW_POLY, &own, &res, &[whole, drop_est, dup_figure])
            .unwrap_err();
        assert!(
            err.contains(
                "estimated_d gives narrow_poly: figure, which estimated_narrow_poly fills already"
            ),
            "{err}"
        );
    }

    #[test]
    fn fills_gf180_style_limits_with_two_unchecked_figures() {
        let own = PolyCurrents {
            source: "GF180MCU design manual, 5.3 item 4".to_string(),
            guideline: true,
            answer: Some(Answer::Limits(Box::new(PolyFigures {
                figure: unchecked_figure("no width"),
                drop: unchecked_figure("no drop"),
                ..Default::default()
            }))),
            ..Default::default()
        };
        let res = sample_resistance();
        let width = make_estimate(
            "estimated_narrow_poly",
            Signoff {
                narrow_poly: MessageField::some(PolyCurrents {
                    answer: Some(Answer::Limits(Box::new(PolyFigures {
                        figure: MessageField::some(PolyFigure {
                            figure: Some(Figure::LeastWidthMultiple(2.0)),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        let drop = make_estimate(
            "estimated_narrow_poly_drop",
            Signoff {
                narrow_poly: MessageField::some(PolyCurrents {
                    answer: Some(Answer::Limits(Box::new(PolyFigures {
                        drop: MessageField::some(PolyFigure {
                            figure: Some(Figure::Drop(Box::new(quantity(1.0, "mV")))),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        let config = fill_poly_currents(NARROW_POLY, &own, &res, &[width, drop])
            .expect("fills both unchecked fields");
        assert_eq!(
            config
                .fills
                .iter()
                .map(|f| (f.field.as_str(), f.estimate.as_str()))
                .collect::<Vec<_>>(),
            vec![
                ("figure", "estimated_narrow_poly"),
                ("drop", "estimated_narrow_poly_drop"),
            ]
        );
    }

    #[test]
    fn refuses_overwriting_pdk_figure_and_wrong_hazard() {
        let own = PolyCurrents {
            source: "PL.10".to_string(),
            answer: Some(Answer::Limits(Box::new(PolyFigures {
                figure: MessageField::some(PolyFigure {
                    figure: Some(Figure::AtMost(Box::new(quantity(1.0, "mA/um")))),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            ..Default::default()
        };
        let res = sample_resistance();
        let overwrite = make_estimate(
            "estimated_overwrite",
            Signoff {
                poly_currents: MessageField::some(PolyCurrents {
                    answer: Some(Answer::Limits(Box::new(PolyFigures {
                        figure: MessageField::some(PolyFigure {
                            figure: Some(Figure::AtMost(Box::new(quantity(0.5, "mA/um")))),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        let err = fill_poly_currents(POLY_CURRENTS, &own, &res, std::slice::from_ref(&overwrite))
            .unwrap_err();
        assert!(err.contains("answers by at_most"), "{err}");

        let err = fill_poly_currents(NARROW_POLY, &unchecked_own("none"), &res, &[overwrite])
            .unwrap_err();
        assert!(err.contains("gives poly_currents"), "{err}");
    }
}
