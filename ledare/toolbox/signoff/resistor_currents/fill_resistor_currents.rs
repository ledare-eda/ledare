// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Fills a PDK's `ledare.ResistorCurrents` configuration (for either
//! `resistor_currents` or `preferred_resistor_currents`) from its PDK
//! package's `ledare.PdkEstimate` read-part files and writes the filled
//! `ledare.ResistorCurrents` binary proto (proposals/pdk_packages.md,
//! "Step 2's toolbox split", 2.15a).
//!
//! Usage:
//!
//!     fill_resistor_currents --hazard=<resistor_currents|preferred_resistor_currents>
//!         --resistor-currents=<path> --out=<path> [--estimate=<path> ...]
//!
//! Follows the same filling rules as `ledare/pdk/check_estimates.py`'s
//! `filled`: an estimate fills only what the PDK leaves `unchecked`, the PDK's
//! own figure always wins, two estimates may not fill one figure, and no
//! estimate fills a hazard read by layout drawing or another hazard.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use buffa::{DecodeOptions, EnumValue, Message};
use estimate_part_rust_proto::ledare::Basis;
use estimates_rust_proto::ledare::PdkEstimate;
use estimates_rust_proto::ledare::pdk_estimate::Fills;
use signoff_command::{Help, Option_, Stored, Style, Table, parse_table};
use signoff_rust_proto::ledare::resistor_current_figure::Figure;
use signoff_rust_proto::ledare::resistor_currents::Answer;
use signoff_rust_proto::ledare::{ResistorCurrentFigures, ResistorCurrents, Signoff};

const PROGRAM: &str = "fill_resistor_currents";
const RESISTOR_CURRENTS: &str = "resistor_currents";
const PREFERRED_RESISTOR_CURRENTS: &str = "preferred_resistor_currents";

const STYLE: Style = Style {
    help: Help::None,
    stored: Stored::Once,
};

fn options(_: &str) -> Vec<Option_> {
    vec![
        Option_::stored("--hazard", true).nonempty(),
        Option_::stored("--resistor-currents", true).path(),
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

fn validate_words(estimate: &PdkEstimate) -> Result<(), String> {
    if estimates::firmness_words(estimate.firmness).is_none()
        || estimates::estimated_words(estimate.firmness).is_none()
    {
        return Err(format!(
            "{} states no firmness, which its words name",
            estimate.name
        ));
    }
    if basis_words(estimate.basis).is_none() {
        return Err(format!(
            "{} states no basis, which its words name",
            estimate.name
        ));
    }
    Ok(())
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

fn answer_kind(answer: &ResistorCurrents) -> Option<&'static str> {
    match &answer.answer {
        Some(Answer::Limits(_)) => Some("limits"),
        Some(Answer::Deck(_)) => Some("deck"),
        Some(Answer::Unchecked(_)) => Some("unchecked"),
        None => None,
    }
}

fn fill_limits<'a>(
    hazard: &str,
    mine: &ResistorCurrentFigures,
    given: &ResistorCurrentFigures,
    estimate: &'a PdkEstimate,
    fills: &mut Vec<PendingFill<'a>>,
) -> Result<(), String> {
    if given.kind != ResistorCurrentFigures::default().kind {
        refuse_earlier(fills, hazard, "", "kind", estimate, false, true)?;
        return Err(format!(
            "{} gives {hazard}: kind {}, which the PDK answers: its own figure always wins",
            estimate.name,
            given.kind.to_i32(),
        ));
    }
    if !given.resistors.is_empty() {
        // Repeated fields hold no oneof, so Python `_fill` checks `_refuse_earlier`
        // before descending into elements (refusing inner fills after a whole-hazard fill).
        refuse_earlier(fills, hazard, "", "resistors", estimate, false, true)?;
    }
    for given_res in &given.resistors {
        let Some(mine_res) = mine
            .resistors
            .iter()
            .find(|entry| entry.device_class == given_res.device_class)
        else {
            return Err(format!(
                "{} gives {hazard}: resistors {}, which the PDK doesn't",
                estimate.name, given_res.device_class
            ));
        };
        match &given_res.figure {
            None => {}
            Some(Figure::AtMost(given_qty)) => {
                let mine_qty = match &mine_res.figure {
                    Some(Figure::AtMost(q)) => Some(&**q),
                    _ => None,
                };
                if given_qty.value.is_some() {
                    let figure = format!("{}: at_most", given_res.device_class);
                    refuse_earlier(fills, hazard, &figure, "value", estimate, false, true)?;
                    return Err(format!(
                        "{} gives {}, which the PDK answers: its own figure always wins",
                        estimate.name,
                        where_text(hazard, &figure, "value"),
                    ));
                }
                if let Some(unit) = &given_qty.unit {
                    let same =
                        mine_qty.and_then(|q| q.unit.as_deref()).unwrap_or("") == unit.as_str();
                    if !same {
                        let figure = format!("{}: at_most", given_res.device_class);
                        refuse_earlier(fills, hazard, &figure, "unit", estimate, false, true)?;
                        return Err(format!(
                            "{} gives {}, which the PDK answers: its own figure always wins",
                            estimate.name,
                            where_text(hazard, &figure, "unit"),
                        ));
                    }
                }
            }
            Some(Figure::Unchecked(given_un)) if !given_un.reason.is_empty() => {
                let same = match &mine_res.figure {
                    Some(Figure::Unchecked(u)) => u.reason == given_un.reason,
                    _ => false,
                };
                if !same {
                    let figure = format!("{}: unchecked", given_res.device_class);
                    refuse_earlier(fills, hazard, &figure, "reason", estimate, false, true)?;
                    return Err(format!(
                        "{} gives {}, which the PDK answers: its own figure always wins",
                        estimate.name,
                        where_text(hazard, &figure, "reason"),
                    ));
                }
            }
            Some(Figure::Unchecked(_)) => {}
        }
    }
    Ok(())
}

fn fill_hazard<'a>(
    hazard: &str,
    answers: &mut ResistorCurrents,
    given: &ResistorCurrents,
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
            let Some(Answer::Limits(mine_limits)) = &answers.answer else {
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

/// Fills `own` for `hazard` (`resistor_currents` or
/// `preferred_resistor_currents`) from `estimated` (`PdkEstimate` read parts),
/// returning the filled `ledare.ResistorCurrents`.
pub fn fill_resistor_currents(
    hazard: &str,
    own: &ResistorCurrents,
    estimated: &[PdkEstimate],
) -> Result<ResistorCurrents, String> {
    if hazard != RESISTOR_CURRENTS && hazard != PREFERRED_RESISTOR_CURRENTS {
        return Err(format!(
            "unsupported hazard {hazard:?}: expected {RESISTOR_CURRENTS:?} or \
             {PREFERRED_RESISTOR_CURRENTS:?}"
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
            if field_name == hazard {
                let given = if hazard == RESISTOR_CURRENTS {
                    resistor_currents
                        .as_option()
                        .expect("resistor_currents is set")
                } else {
                    preferred_resistor_currents
                        .as_option()
                        .expect("preferred_resistor_currents is set")
                };
                fill_hazard(hazard, &mut answers, given, estimate, &mut pending_fills)?;
            } else {
                return Err(format!(
                    "{} gives {field_name}, which the PDK doesn't answer: \
                     resistor_currents_config fills {hazard} alone",
                    estimate.name
                ));
            }
        }
    }
    for pending in &pending_fills {
        validate_words(pending.estimate)?;
    }
    Ok(answers)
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
    let config_path = PathBuf::from(
        parsed
            .path("--resistor-currents")
            .expect("required --resistor-currents"),
    );
    let out_path = PathBuf::from(parsed.path("--out").expect("required --out"));
    let estimate_paths: Vec<PathBuf> = parsed
        .paths("--estimate")
        .into_iter()
        .map(PathBuf::from)
        .collect();

    let own_bytes = read_bytes(&config_path)?;
    let own = ResistorCurrents::decode_from_slice(&own_bytes).map_err(|e| {
        format!(
            "{}: failed to decode ledare.ResistorCurrents: {e}",
            config_path.display()
        )
    })?;
    let mut parts: Vec<PdkEstimate> = Vec::with_capacity(estimate_paths.len());
    for path in &estimate_paths {
        parts.push(parse_estimate(path)?);
    }
    let filled = fill_resistor_currents(hazard, &own, &parts)?;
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

    use buffa::MessageField;
    use estimate_part_rust_proto::ledare::Firmness;
    use pdk_rust_proto::ledare::Unchecked;
    use pdk_rust_proto::ledare::voltage_figures::Kind;
    use quantity_rust_proto::ledare::Quantity;
    use signoff_rust_proto::ledare::ResistorCurrentFigure;

    fn sample_limits(guideline: bool, ma_per_um: f64) -> ResistorCurrents {
        ResistorCurrents {
            source: "estimated source".to_string(),
            guideline,
            answer: Some(Answer::Limits(Box::new(ResistorCurrentFigures {
                kind: EnumValue::from(if guideline {
                    Kind::PREFERRED_USE
                } else {
                    Kind::RELIABILITY
                }),
                resistors: vec![ResistorCurrentFigure {
                    device_class: "poly_high".to_string(),
                    figure: Some(Figure::AtMost(Box::new(Quantity {
                        value: Some(ma_per_um),
                        unit: Some("mA/um".to_string()),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }
    }

    fn unchecked_own() -> ResistorCurrents {
        ResistorCurrents {
            answer: Some(Answer::Unchecked(Box::new(Unchecked {
                reason: "not published".to_string(),
                ..Default::default()
            }))),
            ..Default::default()
        }
    }

    fn make_estimate(name: &str, signoff: Signoff) -> PdkEstimate {
        PdkEstimate {
            name: name.to_string(),
            phrase: "resistor current".to_string(),
            missing: "missing from manual".to_string(),
            basis: EnumValue::from(Basis::OTHER_PDK_FIGURE),
            firmness: EnumValue::from(Firmness::ROUGH),
            source: "other PDK".to_string(),
            fills: Some(Fills::Signoff(Box::new(signoff))),
            ..Default::default()
        }
    }

    #[test]
    fn fills_unchecked_resistor_currents_and_preferred() {
        let own = unchecked_own();
        let rc = sample_limits(false, 0.5);
        let est_rc = make_estimate(
            "estimated_resistor_currents",
            Signoff {
                resistor_currents: MessageField::some(rc.clone()),
                ..Default::default()
            },
        );
        let filled_rc = fill_resistor_currents(RESISTOR_CURRENTS, &own, &[est_rc])
            .expect("fills resistor_currents");
        assert_eq!(filled_rc, rc);

        let prc = sample_limits(true, 0.5);
        let est_prc = make_estimate(
            "estimated_preferred_resistor_currents",
            Signoff {
                preferred_resistor_currents: MessageField::some(prc.clone()),
                ..Default::default()
            },
        );
        let filled_prc = fill_resistor_currents(PREFERRED_RESISTOR_CURRENTS, &own, &[est_prc])
            .expect("fills preferred_resistor_currents");
        assert_eq!(filled_prc, prc);
    }

    #[test]
    fn unestimated_config_is_unchanged() {
        let own = sample_limits(false, 1.0);
        let filled = fill_resistor_currents(RESISTOR_CURRENTS, &own, &[]).expect("empty fills");
        assert_eq!(filled, own);
    }

    #[test]
    fn refuses_overwriting_pdk_figure_and_duplicate_fills() {
        let own = sample_limits(false, 1.0);
        let est = make_estimate(
            "estimated_overwrite",
            Signoff {
                resistor_currents: MessageField::some(sample_limits(false, 0.5)),
                ..Default::default()
            },
        );
        let err = fill_resistor_currents(RESISTOR_CURRENTS, &own, &[est]).unwrap_err();
        assert!(err.contains("resistor_currents's source"), "{err}");

        let unchecked = unchecked_own();
        let first = make_estimate(
            "estimated_first",
            Signoff {
                resistor_currents: MessageField::some(sample_limits(false, 0.5)),
                ..Default::default()
            },
        );
        let second = make_estimate(
            "estimated_second",
            Signoff {
                resistor_currents: MessageField::some(ResistorCurrents {
                    answer: Some(Answer::Limits(Box::new(ResistorCurrentFigures {
                        resistors: vec![ResistorCurrentFigure {
                            device_class: "poly_high".to_string(),
                            figure: Some(Figure::AtMost(Box::new(Quantity {
                                value: Some(0.25),
                                unit: Some("mA/um".to_string()),
                                ..Default::default()
                            }))),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }))),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        let err =
            fill_resistor_currents(RESISTOR_CURRENTS, &unchecked, &[first, second]).unwrap_err();
        assert!(
            err.contains("which estimated_first fills already: two estimates fill one figure"),
            "{err}"
        );
    }

    #[test]
    fn refuses_deck_answered_and_wrong_hazard() {
        let deck_own = ResistorCurrents {
            answer: Some(Answer::Deck(Box::default())),
            ..Default::default()
        };
        let est = make_estimate(
            "estimated_rc",
            Signoff {
                resistor_currents: MessageField::some(sample_limits(false, 0.5)),
                ..Default::default()
            },
        );
        let err = fill_resistor_currents(RESISTOR_CURRENTS, &deck_own, std::slice::from_ref(&est))
            .unwrap_err();
        assert!(err.contains("answers by deck"), "{err}");

        let err = fill_resistor_currents(PREFERRED_RESISTOR_CURRENTS, &unchecked_own(), &[est])
            .unwrap_err();
        assert!(err.contains("gives resistor_currents"), "{err}");
    }
}
