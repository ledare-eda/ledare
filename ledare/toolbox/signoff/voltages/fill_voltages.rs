// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Fills a PDK's `ledare.Voltages` configuration from its PDK package's
//! `ledare.EstimatePart` read-part files and writes a `ledare.VoltagesConfig`
//! binary proto (proposals/done/pdk_packages.md, "Step 2's toolbox split",
//! 2.14).
//!
//! Usage:
//!
//!     fill_voltages --pdk=<name> --voltages=<path> --out=<path>
//!         [--estimate=<path> ...]
//!
//! Replaces the `voltages` `ANSWERS` set in Rust, following the same filling
//! rules as `ledare/pdk/check_estimates.py`'s `filled`: an estimate fills only
//! what the PDK leaves `unchecked`, the PDK's own figure always wins, two
//! estimates may not fill one figure, and each filled figure is recorded in
//! `VoltagesConfig.fills` with `held = 0` in the order of the estimates.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use buffa::{EnumValue, Inline, Message, MessageField};
use estimate_part_rust_proto::ledare::estimate_part::Fills;
use estimate_part_rust_proto::ledare::{Basis, EstimatePart};
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use pdk_rust_proto::ledare::electromigration::Answer as EmAnswer;
use pdk_rust_proto::ledare::voltage_figure::Figure;
use pdk_rust_proto::ledare::voltages::Answer;
use pdk_rust_proto::ledare::{
    Electromigration, PassiveVoltages, VoltageFigure, VoltageFigures, Voltages,
};
use signoff_command::{Help, Option_, Stored, Style, Table, parse_table};
use voltages_config_rust_proto::ledare::VoltagesConfig;

const PROGRAM: &str = "fill_voltages";
const HAZARD: &str = "voltages";

const STYLE: Style = Style {
    help: Help::None,
    stored: Stored::Once,
};

fn options(_: &str) -> Vec<Option_> {
    vec![
        Option_::stored("--pdk", true).nonempty(),
        Option_::stored("--voltages", true).path(),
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
    estimate: &EstimatePart,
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

struct PendingFill<'a> {
    figure: String,
    field: String,
    estimate: &'a EstimatePart,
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
    figure: &str,
    field: &str,
    estimate: &EstimatePart,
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

fn fill_figure<'a>(
    mine_slot: Option<&mut MessageField<VoltageFigure, Inline<VoltageFigure>>>,
    given_slot: &MessageField<VoltageFigure, Inline<VoltageFigure>>,
    figure: &str,
    field: &str,
    estimate: &'a EstimatePart,
    fills: &mut Vec<PendingFill<'a>>,
) -> Result<(), String> {
    let Some(given) = given_slot.as_option() else {
        return Ok(());
    };
    let mine_which = mine_slot
        .as_deref()
        .and_then(|slot| slot.as_option())
        .and_then(|mine| match &mine.figure {
            Some(Figure::AtMost(_)) => Some("at_most"),
            Some(Figure::Unchecked(_)) => Some("unchecked"),
            None => None,
        });
    if mine_which != Some("unchecked") {
        refuse_earlier(fills, figure, field, estimate, false, true)?;
    }
    let Some(which) = mine_which else {
        return Err(format!(
            "{} gives {}, which the PDK doesn't answer: an estimate fills an answer that the PDK \
             leaves unchecked, with why",
            estimate.name,
            where_text(figure, field),
        ));
    };
    let given_which = match &given.figure {
        Some(Figure::AtMost(_)) => Some("at_most"),
        Some(Figure::Unchecked(_)) => Some("unchecked"),
        None => None,
    };
    if matches!(given_which, None | Some("unchecked")) {
        return Err(format!(
            "{} gives {} as {}: an estimate gives a figure or a rule",
            estimate.name,
            where_text(figure, field),
            given_which.unwrap_or("nothing"),
        ));
    }
    if which == "unchecked" {
        refuse_earlier(fills, figure, field, estimate, true, false)?;
        let slot = mine_slot.expect("unchecked mine_which implies mine_slot is Some");
        *slot = MessageField::some(given.clone());
        fills.push(PendingFill {
            figure: figure.to_string(),
            field: field.to_string(),
            estimate,
        });
        return Ok(());
    }
    Err(format!(
        "{} gives {}, which the PDK answers by {which}: an estimate fills only what it leaves out, \
         and the PDK's own figure always wins",
        estimate.name,
        where_text(figure, field),
    ))
}

fn fill_passives<'a>(
    kind: &str,
    mine_list: &mut [PassiveVoltages],
    given_list: &[PassiveVoltages],
    estimate: &'a EstimatePart,
    fills: &mut Vec<PendingFill<'a>>,
) -> Result<(), String> {
    if given_list.is_empty() {
        return Ok(());
    }
    // Repeated fields hold no oneof, so Python `_fill` checks `_refuse_earlier`
    // before descending into elements (refusing inner fills after a whole-hazard fill).
    refuse_earlier(fills, "", kind, estimate, false, true)?;
    for given in given_list {
        let Some(mine) = mine_list
            .iter_mut()
            .find(|entry| entry.device_class == given.device_class)
        else {
            return Err(format!(
                "{} gives {}: {} {}, which the PDK doesn't",
                estimate.name, HAZARD, kind, given.device_class
            ));
        };
        fill_figure(
            Some(&mut mine.across),
            &given.across,
            &given.device_class,
            "across",
            estimate,
            fills,
        )?;
    }
    Ok(())
}

fn fill_limits<'a>(
    mine: &mut VoltageFigures,
    given: &VoltageFigures,
    estimate: &'a EstimatePart,
    fills: &mut Vec<PendingFill<'a>>,
) -> Result<(), String> {
    if given.kind != VoltageFigures::default().kind {
        refuse_earlier(fills, "", "kind", estimate, false, true)?;
        return Err(format!(
            "{} gives {HAZARD}: kind {}, which the PDK answers: its own figure always wins",
            estimate.name,
            given.kind.to_i32(),
        ));
    }
    if !given.mosfets.is_empty() {
        refuse_earlier(fills, "", "mosfets", estimate, false, true)?;
    }
    for given_mos in &given.mosfets {
        let Some(mine_mos) = mine
            .mosfets
            .iter_mut()
            .find(|entry| entry.device_class == given_mos.device_class)
        else {
            return Err(format!(
                "{} gives {HAZARD}: mosfets {}, which the PDK doesn't",
                estimate.name, given_mos.device_class
            ));
        };
        for (polarity, mine_term_slot, given_term_slot) in [
            ("nmos", &mut mine_mos.nmos, &given_mos.nmos),
            ("pmos", &mut mine_mos.pmos, &given_mos.pmos),
        ] {
            let Some(given_term) = given_term_slot.as_option() else {
                continue;
            };
            refuse_earlier(
                fills,
                &given_mos.device_class,
                polarity,
                estimate,
                false,
                true,
            )?;
            let figure = format!("{}: {polarity}", given_mos.device_class);
            fill_figure(
                mine_term_slot.as_option_mut().map(|m| &mut m.gate_source),
                &given_term.gate_source,
                &figure,
                "gate_source",
                estimate,
                fills,
            )?;
            fill_figure(
                mine_term_slot.as_option_mut().map(|m| &mut m.gate_drain),
                &given_term.gate_drain,
                &figure,
                "gate_drain",
                estimate,
                fills,
            )?;
            fill_figure(
                mine_term_slot.as_option_mut().map(|m| &mut m.gate_body),
                &given_term.gate_body,
                &figure,
                "gate_body",
                estimate,
                fills,
            )?;
            fill_figure(
                mine_term_slot.as_option_mut().map(|m| &mut m.drain_source),
                &given_term.drain_source,
                &figure,
                "drain_source",
                estimate,
                fills,
            )?;
            fill_figure(
                mine_term_slot.as_option_mut().map(|m| &mut m.forward_bias),
                &given_term.forward_bias,
                &figure,
                "forward_bias",
                estimate,
                fills,
            )?;
            fill_figure(
                mine_term_slot.as_option_mut().map(|m| &mut m.reverse_bias),
                &given_term.reverse_bias,
                &figure,
                "reverse_bias",
                estimate,
                fills,
            )?;
        }
    }
    fill_passives(
        "resistors",
        &mut mine.resistors,
        &given.resistors,
        estimate,
        fills,
    )?;
    fill_passives(
        "capacitors",
        &mut mine.capacitors,
        &given.capacitors,
        estimate,
        fills,
    )?;
    fill_passives("diodes", &mut mine.diodes, &given.diodes, estimate, fills)?;
    Ok(())
}

fn validate_electromigration(
    em_parts: &[(&EstimatePart, &Electromigration)],
) -> Result<(), String> {
    for &(estimate, given) in em_parts {
        let mut stray: Vec<&str> = Vec::new();
        let given_which = match &given.answer {
            Some(EmAnswer::Limits(_)) => Some("limits"),
            Some(EmAnswer::Deck(_)) => Some("deck"),
            Some(EmAnswer::Unchecked(_)) => Some("unchecked"),
            None => None,
        };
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
        if let Some(EmAnswer::Limits(rules)) = &given.answer {
            if !rules.unlimited.is_empty() {
                stray.push("unlimited");
            }
            if !rules.resistances.is_empty() {
                stray.push("resistances");
            }
        }
        if given_which != Some("limits") || !stray.is_empty() {
            let what = if stray.is_empty() {
                given_which.unwrap_or("nothing").to_string()
            } else {
                stray.join(", ")
            };
            return Err(format!(
                "{} gives the electromigration limits' {what}, which are the PDK's: an estimate \
                 gives columns of limits alone",
                estimate.name
            ));
        }
        let Some(EmAnswer::Limits(rules)) = &given.answer else {
            unreachable!("checked given_which == Some(\"limits\") above")
        };
        if !rules.columns.is_empty() {
            return Err(format!(
                "{} gives electromigration columns, which voltages_config doesn't fill",
                estimate.name
            ));
        }
    }
    Ok(())
}

/// Fills `own` with `estimated` (each an `EstimatePart` filling `signoff.voltages`),
/// returning the compiled `VoltagesConfig`.
pub fn fill_voltages(own: &Voltages, estimated: &[EstimatePart]) -> Result<VoltagesConfig, String> {
    let mut answers = own.clone();
    let mut pending_fills: Vec<PendingFill<'_>> = Vec::new();
    let mut em_parts: Vec<(&EstimatePart, &Electromigration)> = Vec::new();
    for estimate in estimated {
        let Some(Fills::Signoff(signoff)) = &estimate.fills else {
            return Err(format!(
                "{} is no estimate of a check's figures",
                estimate.name
            ));
        };
        let has_any = signoff.tap_distance.is_set()
            || signoff.voltages.is_set()
            || signoff.electromigration.is_set()
            || signoff.matched_cuts.is_set();
        if !has_any {
            return Err(format!(
                "{} fills nothing: it gives no hazard's answer",
                estimate.name
            ));
        }
        if signoff.tap_distance.is_set() {
            return Err(format!(
                "{} gives tap_distance, by whose figures the rows draw: no estimate fills a \
                 figure that drawing reads, so that no layout depends on one",
                estimate.name
            ));
        }
        if let Some(given) = signoff.voltages.as_option() {
            let mine_which = match &answers.answer {
                Some(Answer::Limits(_)) => Some("limits"),
                Some(Answer::Deck(_)) => Some("deck"),
                Some(Answer::Unchecked(_)) => Some("unchecked"),
                None => None,
            };
            if !matches!(mine_which, Some("unchecked" | "limits")) {
                refuse_earlier(&pending_fills, "", "", estimate, false, true)?;
            }
            let Some(which) = mine_which else {
                return Err(format!(
                    "{} gives {HAZARD}, which the PDK doesn't answer: an estimate fills an answer \
                     that the PDK leaves unchecked, with why",
                    estimate.name
                ));
            };
            let given_which = match &given.answer {
                Some(Answer::Limits(_)) => Some("limits"),
                Some(Answer::Deck(_)) => Some("deck"),
                Some(Answer::Unchecked(_)) => Some("unchecked"),
                None => None,
            };
            if matches!(given_which, None | Some("unchecked")) {
                return Err(format!(
                    "{} gives {HAZARD} as {}: an estimate gives a figure or a rule",
                    estimate.name,
                    given_which.unwrap_or("nothing"),
                ));
            }
            match which {
                "unchecked" => {
                    refuse_earlier(&pending_fills, "", "", estimate, true, false)?;
                    answers = given.clone();
                    pending_fills.push(PendingFill {
                        figure: String::new(),
                        field: String::new(),
                        estimate,
                    });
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
                        refuse_earlier(&pending_fills, "", "", estimate, false, true)?;
                        return Err(format!(
                            "{} gives {HAZARD}'s {}, which the PDK answers by its figures: an \
                             estimate fills only figures that it leaves out",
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
                    fill_limits(mine_limits, given_limits, estimate, &mut pending_fills)?;
                }
                other => {
                    return Err(format!(
                        "{} gives {HAZARD}, which the PDK answers by {other}: an estimate fills \
                         only what it leaves out, and the PDK's own figure always wins",
                        estimate.name
                    ));
                }
            }
        }
        if let Some(em) = signoff.electromigration.as_option() {
            em_parts.push((estimate, em));
        }
        if signoff.matched_cuts.is_set() {
            return Err(format!(
                "{} gives matched_cuts, by whose figures the rows draw: no estimate fills a \
                 figure that drawing reads, so that no layout depends on one",
                estimate.name
            ));
        }
    }
    validate_electromigration(&em_parts)?;
    let fills = pending_fills
        .into_iter()
        .map(|pending| record_of(pending.estimate, &pending.figure, &pending.field))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(VoltagesConfig {
        own: MessageField::some(own.clone()),
        answers: MessageField::some(answers),
        fills,
        ..Default::default()
    })
}

fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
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
    let pdk = parsed.one("--pdk");
    let voltages_path = PathBuf::from(parsed.path("--voltages").expect("required --voltages"));
    let out_path = PathBuf::from(parsed.path("--out").expect("required --out"));
    let estimate_paths: Vec<PathBuf> = parsed
        .paths("--estimate")
        .into_iter()
        .map(PathBuf::from)
        .collect();

    let own_bytes = read_bytes(&voltages_path)?;
    let own = build_decode::decode::<Voltages>(&own_bytes).map_err(|e| {
        format!(
            "{}: failed to decode ledare.Voltages: {e}",
            voltages_path.display()
        )
    })?;
    let mut parts: Vec<EstimatePart> = Vec::with_capacity(estimate_paths.len());
    for path in &estimate_paths {
        let bytes = read_bytes(path)?;
        let part =
            estimates::parsed(pdk, &bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        parts.push(part);
    }
    let config = fill_voltages(&own, &parts)?;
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
    use pdk_rust_proto::ledare::voltage_figures::Kind;
    use pdk_rust_proto::ledare::{DescriptorSignoff, MosfetVoltages, TerminalVoltages, Unchecked};
    use quantity_rust_proto::ledare::Quantity;

    fn at_most(v: f64) -> MessageField<VoltageFigure, Inline<VoltageFigure>> {
        MessageField::some(VoltageFigure {
            figure: Some(Figure::AtMost(Box::new(Quantity {
                value: Some(v),
                unit: Some("V".to_string()),
                ..Default::default()
            }))),
            ..Default::default()
        })
    }

    fn unchecked(reason: &str) -> MessageField<VoltageFigure, Inline<VoltageFigure>> {
        MessageField::some(VoltageFigure {
            figure: Some(Figure::Unchecked(Box::new(Unchecked {
                reason: reason.to_string(),
                ..Default::default()
            }))),
            ..Default::default()
        })
    }

    fn sample_own() -> Voltages {
        Voltages {
            source: "manual".to_string(),
            answer: Some(Answer::Limits(Box::new(VoltageFigures {
                kind: EnumValue::from(Kind::RELIABILITY),
                mosfets: vec![MosfetVoltages {
                    device_class: "core".to_string(),
                    nmos: MessageField::some(TerminalVoltages {
                        gate_source: at_most(3.63),
                        gate_drain: at_most(3.63),
                        gate_body: unchecked("no V_GB"),
                        drain_source: at_most(3.63),
                        forward_bias: unchecked("no bias"),
                        reverse_bias: unchecked("no bias"),
                        ..Default::default()
                    }),
                    pmos: MessageField::some(TerminalVoltages {
                        gate_source: at_most(3.63),
                        gate_drain: at_most(3.63),
                        gate_body: at_most(3.63),
                        drain_source: at_most(3.63),
                        forward_bias: unchecked("no bias"),
                        reverse_bias: unchecked("no bias"),
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                resistors: vec![PassiveVoltages {
                    device_class: "poly_high".to_string(),
                    across: unchecked("no resistor voltage"),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }
    }

    fn make_estimate(name: &str, voltages: Voltages) -> EstimatePart {
        EstimatePart {
            name: name.to_string(),
            phrase: "test phrase".to_string(),
            missing: "missing from manual".to_string(),
            basis: EnumValue::from(Basis::OTHER_PDK_RULE),
            firmness: EnumValue::from(Firmness::ROUGH),
            source: "other PDK".to_string(),
            fills: Some(Fills::Signoff(Box::new(DescriptorSignoff {
                voltages: MessageField::some(voltages),
                ..Default::default()
            }))),
            ..Default::default()
        }
    }

    #[test]
    fn fills_unchecked_mosfet_and_resistor_figures_in_order() {
        let own = sample_own();
        let est1 = make_estimate(
            "estimated_forward_bias",
            Voltages {
                answer: Some(Answer::Limits(Box::new(VoltageFigures {
                    mosfets: vec![MosfetVoltages {
                        device_class: "core".to_string(),
                        nmos: MessageField::some(TerminalVoltages {
                            forward_bias: at_most(0.3),
                            ..Default::default()
                        }),
                        pmos: MessageField::some(TerminalVoltages {
                            forward_bias: at_most(0.1),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        );
        let est2 = make_estimate(
            "estimated_poly_resistor_voltage",
            Voltages {
                answer: Some(Answer::Limits(Box::new(VoltageFigures {
                    resistors: vec![PassiveVoltages {
                        device_class: "poly_high".to_string(),
                        across: at_most(5.0),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        );
        let config = fill_voltages(&own, &[est1, est2]).expect("fills succeed");
        assert_eq!(config.own.as_option(), Some(&own));
        assert_eq!(config.fills.len(), 3);
        assert_eq!(
            config
                .fills
                .iter()
                .map(|f| (
                    f.hazard.as_str(),
                    f.figure.as_str(),
                    f.field.as_str(),
                    f.estimate.as_str(),
                    f.firmness.as_str(),
                    f.estimated.as_str(),
                    f.basis.as_str(),
                    f.held,
                ))
                .collect::<Vec<_>>(),
            vec![
                (
                    "voltages",
                    "core: nmos",
                    "forward_bias",
                    "estimated_forward_bias",
                    "Ledare's rough estimate",
                    "Ledare's roughly estimated",
                    "another PDK's rule",
                    0,
                ),
                (
                    "voltages",
                    "core: pmos",
                    "forward_bias",
                    "estimated_forward_bias",
                    "Ledare's rough estimate",
                    "Ledare's roughly estimated",
                    "another PDK's rule",
                    0,
                ),
                (
                    "voltages",
                    "poly_high",
                    "across",
                    "estimated_poly_resistor_voltage",
                    "Ledare's rough estimate",
                    "Ledare's roughly estimated",
                    "another PDK's rule",
                    0,
                ),
            ]
        );
        let Some(Answer::Limits(limits)) = &config.answers.answer else {
            panic!("expected limits");
        };
        assert_eq!(limits.mosfets[0].nmos.forward_bias, at_most(0.3));
        assert_eq!(limits.mosfets[0].pmos.forward_bias, at_most(0.1));
        assert_eq!(limits.resistors[0].across, at_most(5.0));
    }

    #[test]
    fn refuses_overwriting_pdk_figure() {
        let own = sample_own();
        let est = make_estimate(
            "estimated_bad",
            Voltages {
                answer: Some(Answer::Limits(Box::new(VoltageFigures {
                    mosfets: vec![MosfetVoltages {
                        device_class: "core".to_string(),
                        nmos: MessageField::some(TerminalVoltages {
                            gate_source: at_most(1.0),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        );
        let err = fill_voltages(&own, &[est]).unwrap_err();
        assert!(
            err.contains("the PDK's own figure always wins"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn refuses_two_estimates_filling_same_figure() {
        let own = sample_own();
        let make = |name: &str| {
            make_estimate(
                name,
                Voltages {
                    answer: Some(Answer::Limits(Box::new(VoltageFigures {
                        mosfets: vec![MosfetVoltages {
                            device_class: "core".to_string(),
                            nmos: MessageField::some(TerminalVoltages {
                                forward_bias: at_most(0.3),
                                ..Default::default()
                            }),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            )
        };
        let err =
            fill_voltages(&own, &[make("estimated_first"), make("estimated_second")]).unwrap_err();
        assert!(
            err.contains("which estimated_first fills already: two estimates fill one figure"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn refuses_unknown_device_class_and_stray_fields() {
        let own = sample_own();
        let unknown = make_estimate(
            "estimated_unknown",
            Voltages {
                answer: Some(Answer::Limits(Box::new(VoltageFigures {
                    mosfets: vec![MosfetVoltages {
                        device_class: "missing".to_string(),
                        nmos: MessageField::some(TerminalVoltages {
                            forward_bias: at_most(0.3),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        );
        let err = fill_voltages(&own, &[unknown]).unwrap_err();
        assert!(err.contains("which the PDK doesn't"), "{err}");

        let stray = make_estimate(
            "estimated_stray",
            Voltages {
                source: "override".to_string(),
                answer: Some(Answer::Limits(Box::default())),
                ..Default::default()
            },
        );
        let err = fill_voltages(&own, &[stray]).unwrap_err();
        assert!(err.contains("voltages's source"), "{err}");
    }

    #[test]
    fn refuses_inner_figure_after_whole_unchecked_answer_fill() {
        let own = Voltages {
            answer: Some(Answer::Unchecked(Box::new(Unchecked {
                reason: "none published".to_string(),
                ..Default::default()
            }))),
            ..Default::default()
        };
        let whole = make_estimate("estimated_whole", sample_own());
        let filled_whole =
            fill_voltages(&own, std::slice::from_ref(&whole)).expect("whole fill alone succeeds");
        assert_eq!(filled_whole.fills.len(), 1);
        assert_eq!(filled_whole.fills[0].figure, "");
        assert_eq!(filled_whole.fills[0].field, "");

        let inner = make_estimate(
            "estimated_inner",
            Voltages {
                answer: Some(Answer::Limits(Box::new(VoltageFigures {
                    mosfets: vec![MosfetVoltages {
                        device_class: "core".to_string(),
                        pmos: MessageField::some(TerminalVoltages {
                            forward_bias: at_most(0.2),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        );
        let err = fill_voltages(&own, &[whole, inner]).unwrap_err();
        assert!(
            err.contains("which estimated_whole fills already: two estimates fill one figure"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn leaves_absent_polarity_unset_on_empty_estimate_submessage() {
        let mut own = sample_own();
        if let Some(Answer::Limits(limits)) = &mut own.answer {
            limits.mosfets[0].nmos = MessageField::none();
        }
        let est = make_estimate(
            "estimated_pmos_only",
            Voltages {
                answer: Some(Answer::Limits(Box::new(VoltageFigures {
                    mosfets: vec![MosfetVoltages {
                        device_class: "core".to_string(),
                        nmos: MessageField::some(TerminalVoltages::default()),
                        pmos: MessageField::some(TerminalVoltages {
                            forward_bias: at_most(0.1),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        );
        let config = fill_voltages(&own, &[est]).expect("pmos fill succeeds");
        let Some(Answer::Limits(limits)) = &config.answers.answer else {
            panic!("expected limits");
        };
        assert!(!limits.mosfets[0].nmos.is_set());
        assert_eq!(limits.mosfets[0].pmos.forward_bias, at_most(0.1));
    }

    #[test]
    fn accepts_noop_electromigration_and_refuses_invalid_electromigration() {
        let own = sample_own();
        let mut with_noop_em = make_estimate(
            "estimated_with_empty_em",
            Voltages {
                answer: Some(Answer::Limits(Box::new(VoltageFigures {
                    mosfets: vec![MosfetVoltages {
                        device_class: "core".to_string(),
                        nmos: MessageField::some(TerminalVoltages {
                            forward_bias: at_most(0.3),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        );
        if let Some(Fills::Signoff(signoff)) = &mut with_noop_em.fills {
            signoff.electromigration = MessageField::some(Electromigration {
                answer: Some(EmAnswer::Limits(Box::default())),
                ..Default::default()
            });
        }
        let config = fill_voltages(&own, &[with_noop_em]).expect("noop em succeeds");
        assert_eq!(config.fills.len(), 1);
        assert_eq!(config.fills[0].estimate, "estimated_with_empty_em");

        let mut with_stray_em = make_estimate("estimated_bad_em", Voltages::default());
        if let Some(Fills::Signoff(signoff)) = &mut with_stray_em.fills {
            signoff.voltages = MessageField::none();
            signoff.electromigration = MessageField::some(Electromigration {
                source: "override".to_string(),
                answer: Some(EmAnswer::Limits(Box::default())),
                ..Default::default()
            });
        }
        let err = fill_voltages(&own, &[with_stray_em]).unwrap_err();
        assert!(
            err.contains("gives the electromigration limits' source"),
            "unexpected error: {err}"
        );
    }
}
