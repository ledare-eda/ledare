// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The whole table's lines of a process, every family's at once, as
//! table_test.py's cases that read several families' lines held them
//! through table.py's `lines`: here through `slots`, on table_test.py's toy
//! block's reports (`_reports`), which pass every check, and the reports as
//! its checks write them where Ledare's estimates fill what sky130A leaves
//! out (`_estimated_reports`).
//!
//! table_test.py read each PDK's catalogue as no estimate fills it
//! (`signoff.load`); these tests read each check's own answer of its tool's
//! configuration as the PDK gives it, which an estimate hasn't filled
//! (`unfilled`), and where table_test.py read the catalogue filled
//! (`answers_of`), the configurations as the build fills them.

use std::collections::BTreeSet;

use circuit_rust_proto::ledare::__buffa::oneof::module::Body;
use circuit_rust_proto::ledare::{Instance, Module, Netlist as CircuitNetlist, Package, Port};
use diode_bias_report_rust_proto::ledare::DiodeBiasReport;
use drc_report_rust_proto::ledare::{DrcDeck, DrcReport, DrcRule};
use electromigration_report_rust_proto::ledare::{
    ElectromigrationReport, LayerCurrent, NetCurrent, WireCurrent,
};
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use high_voltage_well_rule_rust_proto::ledare::HighVoltageWellRule;
use high_voltage_wells_report_rust_proto::ledare::HighVoltageWellsReport;
use hot_carriers_config_rust_proto::ledare::HotCarriersConfig;
use hot_carriers_report_rust_proto::ledare::HotCarriersReport;
use listing::{Dict, Entry, Taken};
use lvs_report_rust_proto::ledare::LvsReport;
use matching_config_rust_proto::ledare::MatchingConfig;
use matching_report_rust_proto::ledare::{MatchingGroup, MatchingReport, MatchingRule};
use measurement_rust_proto::ledare::__buffa::oneof::limit::Kind as LimitKind;
use measurement_rust_proto::ledare::{Limit, Measurement};
use pdk_rust_proto::ledare::voltage_figures::Kind;
use poly_currents_config_rust_proto::ledare::PolyCurrentsConfig;
use poly_currents_report_rust_proto::ledare::PolyCurrentsReport;
use quantity_rust_proto::ledare::Quantity;
use report_rust_proto::ledare::{SignoffFinding, SignoffReport, StatedSingleCuts};
use resistor_currents_report_rust_proto::ledare::ResistorCurrentsReport;
use signoff_table_rust_proto::ledare::signoff::table::{Basis, Line, Rating};
use signoff_tool_rust_proto::ledare::SignoffToolConfig;
use spec_report_rust_proto::ledare::{SpecReport, spec_report::Netlist};
use symmetry_report_rust_proto::ledare::{GroupParasitics, ParasiticRule, SymmetryReport};
use voltages_config_rust_proto::ledare::VoltagesConfig;
use voltages_report_rust_proto::ledare::{VoltageFinding, VoltagesReport};

use super::*;
use crate::arguments::Estimate;
use crate::heading::{heading, summary};
use crate::inputs::{Listed, ProcessInputs};
use crate::pool_shared::testing::{configured, pdk_list, read, signoff_unchecked};

const BLOCK: &str = "//blocks/toy:toy";
const DECLARED: &str = "the DC state midway";
const CONDITIONS: &str = "tt, 90 °C, vdd 1.62, 1.8 and 1.949 V";
const NO_ACTIVITY: &str = "biased at DC";
const UNFINISHING: [&str; 4] = ["antenna", "drc", "postlayout", "tap_distance"];

/// What sky130A's matching line says of the non-minimum size, which it
/// answers unchecked (`_SIZES`).
const SIZES: &str =
    "Non-minimum size isn't checked: SkyWater publishes no matched-pair size guideline";

/// What sky130A's answers say its decks leave out, on the DRC line
/// (`_DENSITY`).
const DENSITY: &str = "Density isn't checked: its rules are a die's, in windows of 700 um, \
                       which fill brings up to their coverage; a block alone can't be held to \
                       them";

/// The prefix of `pdk`'s variables in the test's environment.
fn prefix(pdk: &str) -> &'static str {
    if pdk == "gf180mcuD" {
        "GF180MCUD"
    } else {
        "SKY130A"
    }
}

/// Each figure that an estimate filled, of the configurations of `pdk`'s
/// build that the table's lines read: the sign-off tool's, the voltages',
/// the hot carriers', the poly checks' and the matching configuration's.
fn fills(pdk: &str) -> Vec<EstimatedFigure> {
    let at = prefix(pdk);
    let signoff: SignoffToolConfig = read(&format!("{at}_SIGNOFF_TOOL"));
    let voltages: VoltagesConfig = read(&format!("{at}_VOLTAGES"));
    let hot_carriers: HotCarriersConfig = read(&format!("{at}_HOT_CARRIERS"));
    let poly: PolyCurrentsConfig = read(&format!("{at}_POLY_CURRENTS"));
    let narrow: PolyCurrentsConfig = read(&format!("{at}_NARROW_POLY"));
    let matching: MatchingConfig = read(&format!("{at}_MATCHING"));
    [
        signoff.fills,
        voltages.fills,
        hot_carriers.fills,
        poly.fills,
        narrow.fills,
        matching.fills,
    ]
    .concat()
}

/// `pdk`'s list as a table without Ledare's estimates reads it: each entry
/// that a check's own answer, of its tool's configuration as the PDK gives
/// it, answers unchecked whole becomes `Unimplemented` with that reason, but
/// those of `filled`, which their estimates fill; the inputs' sign-off
/// tool's configuration that own one; and, but where `filled` names
/// `matching`, the matching figures the PDK's own.
fn unfilled_of(pdk: &str, filled: &[&str], inputs: &mut ProcessInputs) {
    use list_rust_proto::ledare::UnimplementedCheck;
    let at = prefix(pdk);
    let own: SignoffToolConfig = read(&format!("{at}_SIGNOFF_TOOL_OWN"));
    let hot_carriers: HotCarriersConfig = read(&format!("{at}_HOT_CARRIERS"));
    let poly: PolyCurrentsConfig = read(&format!("{at}_POLY_CURRENTS"));
    let narrow: PolyCurrentsConfig = read(&format!("{at}_NARROW_POLY"));
    let unchecked = |key: &str| -> Option<String> {
        use pdk_rust_proto::ledare::Unchecked;
        let reason = |found: Option<&Unchecked>| found.map(|u| u.reason.clone());
        match key {
            "hot_carriers" => match &hot_carriers.own.answer {
                Some(signoff_rust_proto::ledare::hot_carriers::Answer::Unchecked(u)) => {
                    reason(Some(u))
                }
                _ => None,
            },
            "poly_currents" | "narrow_poly" => {
                let config = if key == "poly_currents" {
                    &poly
                } else {
                    &narrow
                };
                match &config.own.answer {
                    Some(signoff_rust_proto::ledare::poly_currents::Answer::Unchecked(u)) => {
                        reason(Some(u))
                    }
                    _ => None,
                }
            }
            _ => signoff_configs::signoff_answer(&own, key)
                .filter(|answer| answer.answered)
                .and_then(|_| signoff_unchecked(&own, key)),
        }
    };
    for entry in &mut inputs.list.checks {
        if filled.contains(&entry.key.as_str()) {
            continue;
        }
        if let Some(reason) = unchecked(&entry.key) {
            entry.kind = Some(CheckKind::Unimplemented(Box::new(UnimplementedCheck {
                reason,
                ..Default::default()
            })));
        }
    }
    inputs.signoff_tool = own;
    if !filled.contains(&"matching") {
        inputs.matching = read(&format!("{at}_MATCHING_OWN"));
    }
}

/// The estimates of a check's figures and their readers, as the build's
/// arguments give them (`--estimate`, `--estimate-reader`).
fn block(layout: bool, spec: bool) -> Block {
    let estimates = [
        (
            "estimated_contact_coverage",
            "gf180mcuD",
            "contact_coverage",
            "µm",
        ),
        (
            "estimated_electromigration_at_125c",
            "sky130A",
            "electromigration",
            "times the 90 °C limits",
        ),
        ("estimated_forward_bias", "gf180mcuD", "voltages", "V"),
        ("estimated_gate_body_voltage", "sky130A", "voltages", "V"),
        (
            "estimated_hot_carriers",
            "gf180mcuD,sky130A",
            "hot_carriers",
            "of the most V_DS",
        ),
        (
            "estimated_hot_carriers_current",
            "gf180mcuD,sky130A",
            "hot_carriers",
            "nA a square",
        ),
        (
            "estimated_licon_electromigration",
            "sky130A",
            "electromigration",
            "mA a contact",
        ),
        (
            "estimated_matched_sizes",
            "sky130A",
            "matching",
            "times the least",
        ),
        (
            "estimated_mos_capacitor_area",
            "gf180mcuD,sky130A",
            "mos_capacitor_area",
            "um^2",
        ),
        (
            "estimated_narrow_poly",
            "gf180mcuD,sky130A",
            "narrow_poly",
            "times the least",
        ),
        (
            "estimated_narrow_poly_drop",
            "gf180mcuD,sky130A",
            "narrow_poly",
            "mV",
        ),
        (
            "estimated_poly_currents",
            "sky130A",
            "poly_currents",
            "mA per um",
        ),
        (
            "estimated_poly_resistor_voltage",
            "gf180mcuD",
            "voltages",
            "V",
        ),
        (
            "estimated_speed_critical_fanout",
            "sky130A",
            "speed_critical_fanout",
            "devices",
        ),
        ("estimated_tap_contacts", "sky130A", "tap_contacts", "%"),
        ("estimated_well_bias", "sky130A", "well_bias", ""),
    ];
    let readers: [(&str, &[&str]); 8] = [
        ("diode_bias", &["voltages"]),
        ("electromigration", &["electromigration"]),
        ("hot_carriers", &["hot_carriers"]),
        ("matching", &["matching"]),
        ("narrow_poly", &["narrow_poly"]),
        ("poly_currents", &["poly_currents"]),
        (
            "signoff",
            &[
                "well_bias",
                "tap_contacts",
                "contact_coverage",
                "redundant_cuts",
                "mos_capacitor_area",
                "speed_critical_fanout",
            ],
        ),
        ("voltages", &["voltages"]),
    ];
    Block {
        label: BLOCK.into(),
        layout,
        spec,
        estimates: estimates
            .iter()
            .map(|(name, pdks, answers, unit)| Estimate {
                name: name.to_string(),
                pdks: pdks.split(',').map(String::from).collect(),
                answers: answers.to_string(),
                unit: unit.to_string(),
            })
            .collect(),
        readers: readers
            .iter()
            .map(|(reader, answers)| {
                (
                    reader.to_string(),
                    answers.iter().map(|a| a.to_string()).collect(),
                )
            })
            .collect(),
        ..Default::default()
    }
}

/// What the block lists, of `<check>|<item>|<at_most>|<why>` lines, its
/// opt-outs, of `<check>|<why>` lines, and the checks whose listed
/// shortfall marks it unfinished (`_listed`, `_UNFINISHING`).
fn listed(known: &[&str], unchecked: &[&str], taken: Taken) -> Listed {
    let mut entries: Dict<Dict<Entry>> = Dict::new();
    for line in known {
        let parts: Vec<&str> = line.splitn(4, '|').collect();
        let at_most = (!parts[2].is_empty()).then(|| parts[2].parse().expect("a float"));
        entries.entry(parts[0], Dict::new).set(
            parts[1],
            Entry {
                why: parts[3].into(),
                at_most,
            },
        );
    }
    let mut opted_out: Dict<String> = Dict::new();
    for line in unchecked {
        let (check, why) = line.split_once('|').expect("<check>|<why>");
        opted_out.set(check, why.to_string());
    }
    Listed {
        unfinishing: UNFINISHING
            .iter()
            .map(|s| s.to_string())
            .collect::<BTreeSet<_>>(),
        taken,
        listed_entries: entries,
        listed_unchecked: opted_out,
        ..Listed::default()
    }
}

/// SKY130's PDK and own decks, with no antenna finding (`_drc`).
fn drc(rules: Vec<DrcRule>) -> DrcReport {
    let violations: i64 = rules.iter().map(|rule| rule.violations).sum();
    let antenna = [
        ".poly.1", ".licon.1", ".li.1", ".mcon.1", ".met1.1", ".via.1", ".met2.1", ".via2.1",
        ".met3.1", "via3.1", "met4.1", "via4.1", "met5.1",
    ];
    DrcReport {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        violations,
        decks: vec![
            DrcDeck {
                kind: signoff_configs::KLAYOUT_DRC.into(),
                deck: "sky130A_mr.drc".into(),
                options: vec!["feol=true".into(), "beol=true".into()],
                violations,
                rules,
                ..Default::default()
            },
            DrcDeck {
                kind: signoff_configs::OWN.into(),
                deck: "own.drc".into(),
                rules: antenna
                    .iter()
                    .map(|name| DrcRule {
                        name: name.to_string(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn rule(name: &str, description: &str, violations: i64) -> DrcRule {
    DrcRule {
        name: name.into(),
        description: description.into(),
        violations,
        ..Default::default()
    }
}

/// A spec check's report of `netlist`, of one expectation (`_spec`).
fn spec(netlist: Netlist, passed: bool) -> SpecReport {
    SpecReport {
        block: BLOCK.into(),
        pdk: "sky130A".into(),
        module: "toy_0123".into(),
        netlist: netlist.into(),
        measurements: vec![Measurement {
            test: "test_delay".into(),
            label: "delay".into(),
            value: if passed { 1.0 } else { 3.0 },
            passed,
            relative_margin: if passed { 0.5 } else { -0.5 },
            limit: buffa::MessageField::some(Limit {
                kind: Some(LimitKind::AtMost(2.0)),
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn finding(item: &str, quantity: &str, volts: f64, limit_v: f64, ratio: f64) -> VoltageFinding {
    VoltageFinding {
        item: item.into(),
        quantity: quantity.into(),
        sources: if limit_v > 0.0 {
            vec!["SkyWater's ranges".into()]
        } else {
            vec![]
        },
        volts,
        limit_v,
        ratio,
        ..Default::default()
    }
}

/// The toy block's circuit, of a block with no resistor and no port of
/// supply or ground, which no guideline that a spec's limit holds is of
/// (`_circuit(ports=())`).
fn circuit() -> Package {
    Package {
        modules: vec![
            Module {
                name: "child_0123".into(),
                body: Some(Body::Netlist(Box::default())),
                ..Default::default()
            },
            Module {
                name: "toy_0123".into(),
                ports: vec![Port {
                    name: "out".into(),
                    role: circuit_rust_proto::ledare::port::Role::SIGNAL.into(),
                    ..Default::default()
                }],
                body: Some(Body::Netlist(Box::new(CircuitNetlist {
                    instances: vec![Instance {
                        name: "X1".into(),
                        module: "child_0123".into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        top: "toy_0123".into(),
        ..Default::default()
    }
}

/// The toy block's inputs on sky130A, every report passing (`_reports`),
/// on `pdk`'s list and the configurations of its build.
fn toy(pdk: &str) -> ProcessInputs {
    let mut found = configured(
        pdk,
        ProcessInputs {
            pdk: "sky130A".into(),
            list: pdk_list(pdk),
            listed: listed(&[], &[], Taken::default()),
            ..Default::default()
        },
    );
    let reports = &mut found.reports;
    let declared = vec![DECLARED.to_string()];
    reports.drc = Some(drc(Vec::new()));
    reports.lvs = Some(LvsReport {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        netlists_match: true,
        properties_match: true,
        result: "Circuits match uniquely.".into(),
        ..Default::default()
    });
    reports.signoff = Some(SignoffReport {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        findings: vec![
            SignoffFinding {
                hazard: "tap_distance".into(),
                item: "M3".into(),
                value: 4.75,
                limit: 15.0,
                ratio: 0.3167,
                unit: "um".into(),
                ..Default::default()
            },
            SignoffFinding {
                hazard: "contact_coverage".into(),
                item: "vss: li".into(),
                value: 1.5,
                limit: 10.0,
                ratio: 0.15,
                unit: "squares".into(),
                ..Default::default()
            },
        ],
        checked: [
            "tap_distance",
            "contact_coverage",
            "redundant_cuts",
            "matched_cuts",
            "device_sizes",
            "mos_capacitor_area",
            "speed_critical_fanout",
            "routing_over_resistors",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect(),
        ..Default::default()
    });
    reports.matching = Some(MatchingReport {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        groups: vec![
            MatchingGroup {
                name: "M1+M2".into(),
                members: vec!["M1".into(), "M2".into()],
                level: "precise".into(),
                rules: vec![MatchingRule {
                    rule: "end_dummies".into(),
                    passed: true,
                    ..Default::default()
                }],
                ..Default::default()
            },
            MatchingGroup {
                name: "X1+X2".into(),
                members: vec!["X1".into(), "X2".into()],
                level: "moderate".into(),
                unchecked: "its members are instances".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    });
    reports.symmetry = Some(SymmetryReport {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        symmetric: true,
        typical_state: DECLARED.into(),
        groups: vec![GroupParasitics {
            group: "M1+M2".into(),
            members: vec!["M1".into(), "M2".into()],
            level: "precise".into(),
            rules: vec![
                ParasiticRule {
                    rule: "wiring_drop_match".into(),
                    compared: 1,
                    ..Default::default()
                },
                ParasiticRule {
                    rule: "equal_coupling_per_unit".into(),
                    covered: 1,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    });
    reports.electromigration = Some(ElectromigrationReport {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        declared: declared.clone(),
        no_activity: NO_ACTIVITY.into(),
        temperature_c: 90.0,
        limits_c: 90.0,
        conditions: CONDITIONS.into(),
        states: vec!["midway".into()],
        // Mirror images, within the solver's noise of each other.
        nets: [("outp", 0.8812), ("outn", 0.8779)]
            .iter()
            .map(|&(net, ratio)| NetCurrent {
                net: net.into(),
                layers: vec![
                    LayerCurrent {
                        layer: "li".into(),
                        worst: WireCurrent {
                            value_ma: 0.01,
                            ..Default::default()
                        }
                        .into(),
                        ..Default::default()
                    },
                    LayerCurrent {
                        layer: "via2".into(),
                        worst: WireCurrent {
                            value_ma: 0.42,
                            limit_ma: 0.48,
                            ratio,
                            ..Default::default()
                        }
                        .into(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    });
    reports.voltages = Some(VoltagesReport {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        device_count: 2,
        declared: declared.clone(),
        no_activity: NO_ACTIVITY.into(),
        kind: Kind::MODEL_VALIDITY.into(),
        source: "SkyWater's ranges".into(),
        conditions: CONDITIONS.into(),
        supply_v: 1.949,
        states: vec!["midway".into()],
        supplies: vec![finding("core: supply", "", 1.949, 1.95, 0.99949)],
        terminals: vec![
            finding("M1: reverse V_DB", "reverse V_DB", 1.949, 1.95, 0.99949),
            VoltageFinding {
                unchecked: "SkyWater's ranges give none".into(),
                ..finding("M1: V_GB", "V_GB", 1.4, 0.0, 0.0)
            },
            finding("M2: V_GS", "V_GS", 0.9, 1.95, 0.46),
        ],
        ..Default::default()
    });
    let resistor_currents = |kind: Kind, source: &str, guideline: bool| ResistorCurrentsReport {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        declared: declared.clone(),
        kind: kind.into(),
        source: source.into(),
        guideline,
        conditions: CONDITIONS.into(),
        states: vec!["midway".into()],
        ..Default::default()
    };
    reports.resistor_currents = Some(resistor_currents(
        Kind::MODEL_VALIDITY,
        "SkyWater's res_high_po",
        false,
    ));
    reports.preferred_resistor_currents = Some(resistor_currents(
        Kind::PREFERRED_USE,
        "SkyWater's res_high_po, its preferred use",
        true,
    ));
    reports.high_voltage_wells = Some(HighVoltageWellsReport {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        declared: declared.clone(),
        rule: HighVoltageWellRule {
            well: "nwell".into(),
            above: Quantity {
                value: Some(1.8),
                unit: Some("V".into()),
                ..Default::default()
            }
            .into(),
            marker: "hvi".into(),
            ..Default::default()
        }
        .into(),
        source: "SkyWater's note on hvnwell".into(),
        ..Default::default()
    });
    // The poly checks and the hot carriers, as their actions write them
    // where sky130A answers them unchecked (`_poly_unchecked`,
    // `_hot_carriers_unchecked`).
    let unchecked = "sky130A answers it unchecked: no figure".to_string();
    reports.poly_currents = Some(PolyCurrentsReport {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        declared: declared.clone(),
        unchecked: unchecked.clone(),
        ..Default::default()
    });
    reports.narrow_poly = reports.poly_currents.clone();
    reports.hot_carriers = Some(HotCarriersReport {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        declared: declared.clone(),
        unchecked,
        ..Default::default()
    });
    // The toy block has no diode.
    reports.diode_bias = Some(DiodeBiasReport {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        declared,
        rule: "AntennaDiode".into(),
        source: "SkyWater's antenna rules".into(),
        kind: Kind::MODEL_VALIDITY.into(),
        figures_source: "SkyWater's device details".into(),
        ..Default::default()
    });
    reports.spec = vec![spec(Netlist::SCHEMATIC, true)];
    reports.postlayout = vec![spec(Netlist::EXTRACTED, true)];
    reports.circuit = Some(circuit());
    found
}

/// The toy block on sky130A's own answers, as no estimate fills them but
/// the poly current check's: its line is Unlisted as table_test.py's was,
/// though by another branch of the dispatch: the answer filled, its line is
/// the poly current check's own, which the toy report's own reason that it
/// had nothing to read leaves Unlisted, where table_test.py's unfilled
/// answer made it the line of a hazard that the PDK answers unchecked. No
/// asserted line's presence or rating differs. spec_held_tests.rs's whole
/// Guidelines heading reads it too.
pub(crate) fn unfilled() -> ProcessInputs {
    let mut inputs = toy("sky130A");
    unfilled_of("sky130A", &["poly_currents"], &mut inputs);
    inputs
}

/// The listed lines of `inputs`, by check, in their order (`_results`).
fn results(inputs: &ProcessInputs, layout: bool, spec: bool) -> Vec<Line> {
    slots(&block(layout, spec), inputs)
        .expect("slots")
        .iter()
        .filter_map(Slot::listed)
        .cloned()
        .collect()
}

fn of<'a>(lines: &'a [Line], check: &str) -> &'a Line {
    lines
        .iter()
        .find(|line| line.check == check)
        .unwrap_or_else(|| panic!("no line {check}"))
}

fn checks(lines: &[Line]) -> Vec<&str> {
    lines.iter().map(|line| line.check.as_str()).collect()
}

fn rating(line: &Line) -> Rating {
    line.rating.as_known().expect("rated")
}

/// What table.py's `Line` held, which table_test.py compared whole: its
/// check, what checked it, its result, its rating, what follows the rating
/// and its basis.
fn python(line: &Line) -> (&str, &str, &str, Option<Rating>, &str, Option<Basis>) {
    (
        line.check.as_str(),
        line.by.as_str(),
        line.result.as_str(),
        line.rating.as_known(),
        line.resting.as_str(),
        line.basis.as_known(),
    )
}

/// LinesTest.test_a_block_that_passes: every line of the toy block, the
/// catalogue's hazards in its order, none of those that sky130A answers
/// unchecked, nor the chip's; and each family's words of a pass.
#[test]
fn a_block_that_passes() {
    let found = results(&unfilled(), true, true);
    assert_eq!(
        checks(&found),
        [
            "DRC",
            "LVS",
            "Matching",
            "Symmetry",
            "Drops",
            // The catalogue's hazards, in its order.
            "Antenna",
            "Tap distance",
            "Voltages: supply",
            "Voltages: gate and channel",
            "Voltages: junctions",
            "Resistor currents",
            "Preferred resistor currents",
            "High-voltage wells",
            "Electromigration",
            "Contact coverage",
            "Redundant cuts",
            "Matched cuts",
            "Device sizes",
            "Diode bias",
            "Routing over resistors",
            "Spec",
            // Not the well bias, the tap contacts, the aging, the stress
            // migration, the density gradients, the self-heating or the
            // substrate injection, which sky130A answers unchecked:
            // Unlisted. Nor the chip's, which the introduction names.
        ]
    );
    assert_eq!(
        python(of(&found, "DRC")),
        (
            "DRC",
            "KLayout's `sky130A_mr.drc` with `feol=true` and `beol=true`; the DRC package's \
             `own.drc`",
            format!("No violations. {DENSITY}").as_str(),
            Some(Rating::OK),
            "",
            Some(Basis::RULE)
        )
    );
    assert_eq!(
        of(&found, "Antenna").by,
        "the DRC package's `own.drc`, by the 13 of its rules that report the hazard"
    );
    assert_eq!(
        of(&found, "Matching").result,
        format!("Every rule met. `X1+X2` not checked: its members are instances. {SIZES}")
    );
    assert_eq!(
        of(&found, "Drops").by,
        "The same drops of `M1+M2` across their wiring, at the DC state midway"
    );
    assert_eq!(
        of(&found, "Tap distance").result,
        "Worst 0.32 of 15 µm, `M3`"
    );
    let coverage = of(&found, "Contact coverage");
    assert_eq!(coverage.result, "Worst 0.15 of 10 squares, `vss: li`");
    assert_eq!(
        coverage.by,
        "SkyWater's periphery rules, licon.12 and li.2, a guideline; for electrical \
         performance (the DRC package's reading)"
    );
    // Every item at the worst ratio, to two significant figures, by name;
    // the quantities that no figure holds, with the PDK's reason; and what
    // the spec refuses, with its reason.
    let gate = of(&found, "Voltages: gate and channel");
    assert_eq!(
        gate.result,
        "Worst 0.46 of 1.95 V, `M2: V_GS`. `V_GB` unchecked: SkyWater's ranges give none. No \
         activity: \"biased at DC\", as the spec says"
    );
    assert!(
        gate.by
            .contains("(model validity, not limits for a device's life)"),
        "{}",
        gate.by
    );
    // Mirror images that the solver doesn't put exactly level.
    assert_eq!(
        of(&found, "Electromigration").result,
        "Worst 0.88 of its limit, `outn: via2` and `outp: via2`. `li` unchecked: no source \
         limits it. No activity: \"biased at DC\", as the spec says"
    );
    assert_eq!(of(&found, "Resistor currents").result, "No resistors");
    assert_eq!(
        of(&found, "Preferred resistor currents").result,
        "No resistors"
    );
    assert_eq!(of(&found, "High-voltage wells").result, "No `nwell`");
    assert_eq!(
        of(&found, "Spec").result,
        "Its expectation met, before and after layout"
    );
}

/// LinesTest.test_each_line_is_rated: OK where its check identified no
/// issue, also where it checked part of what the line names; Not OK where
/// it identified one, also one that the block accepts; Unchecked where the
/// block leaves it unchecked; Unlisted, no line, where the PDK doesn't
/// support checking it in the block; and no line of the chip's.
#[test]
fn each_line_is_rated() {
    let found = results(&unfilled(), true, true);
    assert!(found.iter().all(|line| rating(line) == Rating::OK));
    for check in [
        "DRC",
        "LVS",
        "Matching",
        "Voltages: gate and channel",
        "Tap distance",
        "Redundant cuts",
        "Matched cuts",
        "Spec",
    ] {
        assert_eq!(rating(of(&found, check)), Rating::OK, "{check}");
    }
    for check in ["Well bias", "Aging", "The chip's"] {
        assert!(!checks(&found).contains(&check), "{check}");
    }
    let mut failing = unfilled();
    failing.reports.drc = Some(drc(vec![rule("M1.1", "M1.1", 1)]));
    assert_eq!(
        rating(of(&results(&failing, true, true), "DRC")),
        Rating::NOT_OK
    );
    failing.listed = listed(&["drc|M1.1||a stub"], &[], Taken::default());
    assert_eq!(
        rating(of(&results(&failing, true, true), "DRC")),
        Rating::NOT_OK
    );
    let mut unlaid = unfilled();
    let spec = unlaid.reports.spec.clone();
    unlaid.reports = Default::default();
    unlaid.reports.spec = spec;
    assert_eq!(
        rating(of(&results(&unlaid, false, true), "Layout")),
        Rating::UNCHECKED
    );
}

/// LinesTest.test_guidelines_rate_not_followed_while_rules_stay_not_ok:
/// an accepted rule's finding is Not OK, a declined guideline's finding
/// and an undeclined, failing one are Not followed.
#[test]
fn guidelines_rate_not_followed_while_rules_stay_not_ok() {
    let mut inputs = unfilled();
    inputs.reports.drc = Some(drc(vec![rule("M1.1", "M1.1", 1)]));
    let signoff = inputs.reports.signoff.as_mut().expect("a report");
    signoff.stated.push(StatedSingleCuts {
        item: "vdd: via1".into(),
        cuts: 2,
        why: "room".into(),
        singles: [0, 1000]
            .map(|x0| cell_rust_proto::ledare::Rect {
                x0,
                y0: 0,
                x1: x0 + 260,
                y1: 260,
                ..Default::default()
            })
            .to_vec(),
        ..Default::default()
    });
    signoff.findings.push(SignoffFinding {
        hazard: "matched_cuts".into(),
        item: "M1: mcon".into(),
        value: 0.05,
        limit: 0.12,
        ratio: 0.12 / 0.05,
        unit: "um".into(),
        at_least: true,
        may_equal: true,
        guideline: true,
        ..Default::default()
    });
    let basis_and_rating = |line: &Line| (line.basis.as_known().expect("a basis"), rating(line));
    inputs.listed = listed(
        &["drc|M1.1||a stub", "redundant_cuts|vdd: via1|2|room"],
        &[],
        Taken::default(),
    );
    let found = results(&inputs, true, true);
    assert_eq!(
        basis_and_rating(of(&found, "DRC")),
        (Basis::RULE, Rating::NOT_OK)
    );
    assert_eq!(
        basis_and_rating(of(&found, "Redundant cuts")),
        (Basis::GUIDELINE, Rating::NOT_FOLLOWED)
    );
    let matched = of(&found, "Matched cuts");
    assert_eq!(
        basis_and_rating(matched),
        (Basis::GUIDELINE, Rating::NOT_FOLLOWED)
    );
    assert!(matched.result.starts_with("Fails: "), "{}", matched.result);
    inputs.listed = listed(&[], &[], Taken::default());
    let unlisted = results(&inputs, true, true);
    assert_eq!(rating(of(&unlisted, "DRC")), Rating::NOT_OK);
    assert_eq!(
        rating(of(&unlisted, "Redundant cuts")),
        Rating::NOT_FOLLOWED
    );
    assert_eq!(rating(of(&unlisted, "Matched cuts")), Rating::NOT_FOLLOWED);
}

/// LinesTest.test_what_the_block_lists_with_why_and_its_bound, the whole
/// table's: each family's acceptance of what the block lists, why and its
/// bound, a rule of DRC's marking the block unfinished and the matching
/// test's not, each line Not OK.
#[test]
fn what_the_block_lists_with_why_and_its_bound() {
    let mut inputs = unfilled();
    inputs.reports.drc = Some(drc(vec![rule("M1.1", "M1.1 : width", 2)]));
    inputs.reports.matching.as_mut().expect("a report").groups[0].rules[0].passed = false;
    let voltages = inputs.reports.voltages.as_mut().expect("a report");
    for item in ["M3: V_DS", "M4: V_DS"] {
        voltages.terminals.push(VoltageFinding {
            over: true,
            ..finding(item, "V_DS", 2.1, 1.95, 1.077)
        });
    }
    inputs.listed = listed(
        &[
            "drc|M1.1||a stub of the picture's",
            "matching|M1+M2: end_dummies||no room",
            "voltages|M3: V_DS|1.09|kicked past the rail",
            "voltages|M4: V_DS|1.09|kicked past the rail",
        ],
        &[],
        Taken::default(),
    );
    let found = results(&inputs, true, true);
    assert_eq!(
        of(&found, "DRC").result,
        format!(
            "Accepts `M1.1` (2 violations): a stub of the picture's. Listing it marks the \
             block unfinished: no other block can use it. {DENSITY}"
        )
    );
    assert_eq!(
        of(&found, "Matching").result,
        format!(
            "Every other rule met. Accepts `M1+M2: end_dummies`: no room. `X1+X2` not checked: its \
             members are instances. {SIZES}"
        )
    );
    let gate = of(&found, "Voltages: gate and channel");
    assert!(
        gate.result.contains(
            "Worst 1.1 of 1.95 V, `M3: V_DS` and `M4: V_DS`. Accepts `M3: V_DS` and `M4: V_DS` \
             (each at most 1.09): kicked past the rail"
        ),
        "{}",
        gate.result
    );
    for check in ["DRC", "Matching", "Voltages: gate and channel"] {
        assert_eq!(rating(of(&found, check)), Rating::NOT_OK, "{check}");
    }
}

/// LinesTest.test_what_nothing_could_check_in_the_block, the whole
/// table's: Unsupported, listed, what Ledare can't check yet in what the
/// block has, a matched group of instances, which the block's exceptions
/// file lists alone for the symmetry test, and a hazard that the PDK's
/// descriptor doesn't answer; Unlisted what the PDK doesn't support
/// checking, a line checked in part where no source gives a figure for
/// anything that it measured. DRC's, LVS's and the spec's lines stay.
/// Unlisted, the group fails the symmetry line, Not OK.
#[test]
fn what_nothing_could_check_in_the_block() {
    let mut inputs = unfilled();
    inputs
        .list
        .checks
        .iter_mut()
        .find(|entry| entry.key == "aging")
        .expect("aging")
        .kind = None;
    let instances = MatchingGroup {
        name: "X1+X2".into(),
        members: vec!["X1".into(), "X2".into()],
        level: "moderate".into(),
        unchecked: "its members are instances".into(),
        ..Default::default()
    };
    inputs.listed = listed(
        &["symmetry|X2+X1||each instance's own block matches it"],
        &[],
        Taken::default(),
    );
    inputs.reports.matching = Some(MatchingReport {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        groups: vec![instances],
        ..Default::default()
    });
    inputs.reports.symmetry = Some(SymmetryReport {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        typical_state: DECLARED.into(),
        groups: vec![GroupParasitics {
            group: "X1+X2".into(),
            members: vec!["X1".into(), "X2".into()],
            level: "moderate".into(),
            not_checked: "groups of instances aren't compared yet".into(),
            ..Default::default()
        }],
        ..Default::default()
    });
    for net in &mut inputs
        .reports
        .electromigration
        .as_mut()
        .expect("a report")
        .nets
    {
        net.layers.truncate(1);
    }
    let voltages = inputs.reports.voltages.as_mut().expect("a report");
    for finding in &mut voltages.supplies {
        finding.quantity = "supply".into();
    }
    for finding in voltages.supplies.iter_mut().chain(&mut voltages.terminals) {
        finding.limit_v = 0.0;
        finding.ratio = 0.0;
        finding.unchecked = "SkyWater's ranges give none".into();
    }
    for report in [
        inputs.reports.resistor_currents.as_mut(),
        inputs.reports.preferred_resistor_currents.as_mut(),
    ] {
        let report = report.expect("a report");
        report.resistor_count = 1;
        report.resistors.push(
            resistor_currents_report_rust_proto::ledare::ResistorCurrentFinding {
                item: "R1".into(),
                device_class: "poly_high".into(),
                width_um: 1.0,
                ma: 0.01,
                ma_per_um: 0.01,
                state: "midway".into(),
                unchecked: "no figure".into(),
                ..Default::default()
            },
        );
    }
    let found = results(&inputs, true, true);
    // Not the electromigration, the voltages, the resistor currents or the
    // preferred ones.
    assert_eq!(
        checks(&found),
        [
            "DRC",
            "LVS",
            "Matching",
            "Symmetry",
            "Drops",
            "Antenna",
            "Tap distance",
            "High-voltage wells",
            "Contact coverage",
            "Redundant cuts",
            "Matched cuts",
            "Device sizes",
            "Diode bias",
            "Routing over resistors",
            "Aging",
            "Spec",
        ]
    );
    assert_eq!(
        python(of(&found, "Aging")),
        (
            "Aging",
            "",
            "Unanswered by the PDK's descriptor",
            Some(Rating::UNSUPPORTED),
            "",
            Some(Basis::RULE)
        )
    );
    assert_eq!(
        of(&found, "Matching").result,
        "No group checked. `X1+X2` not checked: its members are instances"
    );
    let symmetry = of(&found, "Symmetry");
    assert_eq!(
        symmetry.result,
        "No mirrored pairs, and no group compared by a parasitic rule but the drops. Accepts \
         `X2+X1`: each instance's own block matches it. `X1+X2` not compared: groups of \
         instances aren't compared yet"
    );
    // The group's own item, linked to the acceptance that names it, by the
    // members in the block's order.
    let group = &symmetry.items[0];
    assert_eq!(
        (
            group.item.as_str(),
            group.accepted.as_str(),
            group.accepted_as.as_str()
        ),
        ("X1+X2", "each instance's own block matches it", "X2+X1")
    );
    assert_eq!(group.acceptance, Some(1));
    assert_eq!(group.accepted_item, Some(0));
    assert_eq!(
        of(&found, "Drops").result,
        "No compared group asks for the same drops. `X1+X2` not compared: groups of instances \
         aren't compared yet"
    );
    for check in ["Matching", "Symmetry", "Drops", "Aging"] {
        assert_eq!(rating(of(&found, check)), Rating::UNSUPPORTED, "{check}");
    }
    inputs.listed = listed(&[], &[], Taken::default());
    let found = results(&inputs, true, true);
    let symmetry = of(&found, "Symmetry");
    assert_eq!(rating(symmetry), Rating::NOT_OK);
    assert_eq!(
        symmetry.result,
        "Fails: X1+X2 isn't compared, which known_violations doesn't list for symmetry on \
         sky130A: groups of instances aren't compared yet; if the block accepts it unchecked, \
         list the group alone, X1+X2, under symmetry, with why"
    );
    assert_eq!(rating(of(&found, "Drops")), Rating::UNSUPPORTED);
}

/// LinesTest.test_a_report_s_own_reason_is_the_pdk_s: a check's report
/// that says why it had nothing to read, which the block's exceptions file
/// doesn't list, its test passing: the PDK's reason alone, Unlisted, here
/// of every voltage row.
#[test]
fn a_report_s_own_reason_is_the_pdk_s() {
    let mut inputs = unfilled();
    inputs
        .reports
        .voltages
        .as_mut()
        .expect("a report")
        .unchecked = "sky130A answers it unchecked: no figures".into();
    let found = slots(&block(true, true), &inputs).expect("slots");
    let rows: Vec<&Slot> = found
        .iter()
        .filter(|slot| slot.check.starts_with("Voltages: "))
        .collect();
    assert_eq!(rows.len(), 5);
    assert!(rows.iter().all(|slot| slot.listed().is_none()));
    let gate = crate::voltages::voltages_lines(
        inputs.reports.voltages.as_ref().expect("a report"),
        &block(true, true),
        &inputs.listed,
        inputs.reports.circuit.as_ref(),
    )
    .expect("rows")
    .into_iter()
    .find(|line| line.check == "Voltages: gate and channel")
    .expect("the row");
    assert_eq!(
        python(&gate),
        (
            "Voltages: gate and channel",
            "",
            "sky130A answers it unchecked: no figures",
            Some(UNLISTED),
            "",
            Some(Basis::RULE)
        )
    );
}

/// LinesTest.test_a_line_unchecked_through_the_block_and_the_pdk, the
/// whole table's: the resistor currents of a spec that refuses DC states,
/// whose activities no figure holds, Unchecked; and on gf180mcuD, which
/// answers the high-voltage wells unchecked, their hazard, which the block
/// lists in `unchecked` too, Unlisted.
#[test]
fn a_line_unchecked_through_the_block_and_the_pdk() {
    let mut inputs = unfilled();
    let currents = inputs.reports.resistor_currents.as_mut().expect("a report");
    currents.states.clear();
    currents.resistor_count = 1;
    currents.declared = vec!["the activity cycling".into()];
    currents.no_operating_point = "clocked".into();
    currents.activities.push("cycling".into());
    currents.transients_unchecked = "no figure holds them".into();
    currents.transients.push(
        resistor_currents_report_rust_proto::ledare::ResistorCurrentFinding {
            item: "R1".into(),
            ma: 0.1,
            ma_per_um: 0.1,
            state: "cycling".into(),
            unchecked: "no figure".into(),
            ..Default::default()
        },
    );
    let found = results(&inputs, true, true);
    let line = of(&found, "Resistor currents");
    assert_eq!(
        line.result,
        "Over the activity cycling, unchecked: no figure holds them. No DC state: \"clocked\", \
         as the spec says"
    );
    assert_eq!(rating(line), Rating::UNCHECKED);
    let wells = inputs
        .reports
        .high_voltage_wells
        .as_mut()
        .expect("a report");
    wells.well_count = 1;
    wells.declared.clear();
    wells.no_operating_point = "none".into();
    wells.no_activity = "none".into();
    inputs.pdk = "gf180mcuD".into();
    inputs.list = pdk_list("gf180mcuD");
    let mut inputs = configured("gf180mcuD", inputs);
    unfilled_of("gf180mcuD", &[], &mut inputs);
    inputs.listed = listed(&[], &["high_voltage_wells|no spec yet"], Taken::default());
    let found = results(&inputs, true, true);
    assert!(!checks(&found).contains(&"High-voltage wells"));
}

/// LinesTest.test_a_hazard_that_the_pdk_leaves_unchecked_isn_t_listed, the
/// whole table's: gf180mcuD answers the high-voltage wells unchecked, so
/// their line isn't listed, though a check of Ledare's reports on it, nor
/// counted in the heading.
#[test]
fn a_hazard_that_the_pdk_leaves_unchecked_isn_t_listed() {
    let mut inputs = unfilled();
    inputs.pdk = "gf180mcuD".into();
    inputs.list = pdk_list("gf180mcuD");
    let mut inputs = configured("gf180mcuD", inputs);
    unfilled_of("gf180mcuD", &[], &mut inputs);
    let found = results(&inputs, true, true);
    assert!(!checks(&found).contains(&"High-voltage wells"));
    assert!(!heading("gf180mcuD", "", &summary(&found).0).contains(';'));
}

/// LinesTest.test_a_block_without_a_spec, the whole table's: the Spec line
/// says that nothing judges it, Unchecked; and the block without a layout
/// has Layout's and the spec's lines alone, no guideline's
/// (`test_a_block_without_a_layout`, `test_what_the_block_leaves_
/// unchecked_is_its_own`).
#[test]
fn a_block_without_a_spec_or_a_layout() {
    let found = results(&unfilled(), true, false);
    let spec = of(&found, "Spec");
    assert_eq!(
        (spec.result.as_str(), rating(spec)),
        (
            "None: nothing judges the block, so no other block can use it",
            Rating::UNCHECKED
        )
    );
    let mut unlaid = unfilled();
    let spec = unlaid.reports.spec.clone();
    unlaid.reports = Default::default();
    unlaid.reports.spec = spec;
    let found = results(&unlaid, false, true);
    assert_eq!(checks(&found), ["Layout", "Spec"]);
    assert!(
        found
            .iter()
            .all(|line| line.basis.as_known() == Some(Basis::RULE))
    );
    assert_eq!(
        python(of(&found, "Layout")),
        (
            "Layout",
            "",
            "None, so DRC, LVS and every check of a layout don't apply",
            Some(Rating::UNCHECKED),
            "",
            Some(Basis::RULE)
        )
    );
    assert_eq!(
        python(of(&found, "Spec")),
        (
            "Spec",
            "Its requirements, before layout, at their conditions: it has no layout",
            "Its expectation met",
            Some(Rating::OK),
            "",
            Some(Basis::RULE)
        )
    );
}

/// The toy block's reports as its checks write them where Ledare's
/// estimates fill what sky130A leaves out, its bodies on its rails, its
/// regions' tap contacts and its NMOS's |V_GB| against them, all within
/// (`_estimated_reports`), on the table's answers, which `fills` gives the
/// words of each estimate of.
fn estimated() -> ProcessInputs {
    let mut inputs = toy("sky130A");
    let fills = fills("sky130A");
    let words = |name: &str, held: i32| -> Vec<EstimatedFigure> {
        let found: Vec<EstimatedFigure> = fills
            .iter()
            .filter(|fill| fill.estimate == name)
            .map(|fill| EstimatedFigure {
                held,
                ..fill.clone()
            })
            .collect();
        assert!(!found.is_empty(), "{name}");
        found
    };
    let signoff = inputs.reports.signoff.as_mut().expect("a report");
    for (item, value) in [("n-well of M2", 9.6), ("substrate", 19.3)] {
        signoff.findings.push(SignoffFinding {
            hazard: "tap_contacts".into(),
            item: item.into(),
            value,
            limit: 3.0,
            ratio: 3.0 / value,
            unit: "%".into(),
            at_least: true,
            source: "GF180MCU design manual, 14.3.1 (LU.7)".into(),
            guideline: true,
            estimate: "estimated_tap_contacts".into(),
            ..Default::default()
        });
    }
    signoff.checked = [
        "tap_distance",
        "well_bias",
        "tap_contacts",
        "contact_coverage",
        "redundant_cuts",
        "matched_cuts",
        "device_sizes",
        "mos_capacitor_area",
        "speed_critical_fanout",
        "routing_over_resistors",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    signoff.estimated.extend(
        [
            words("estimated_well_bias", 4),
            words("estimated_tap_contacts", 2),
            words("estimated_mos_capacitor_area", 0),
            words("estimated_speed_critical_fanout", 0),
        ]
        .concat(),
    );
    let voltages = inputs.reports.voltages.as_mut().expect("a report");
    let gate_body = voltages
        .terminals
        .iter_mut()
        .find(|f| f.quantity == "V_GB")
        .expect("V_GB");
    gate_body.unchecked.clear();
    gate_body.device_class = "core".into();
    gate_body.kind = "nmos".into();
    gate_body.limit_v = 1.95;
    gate_body.ratio = 1.4 / 1.95;
    gate_body.beyond_v = 1.4;
    gate_body.estimate = "estimated_gate_body_voltage".into();
    voltages.estimated.extend(
        words("estimated_gate_body_voltage", 1)
            .into_iter()
            .map(|e| {
                let held = if e.figure == "core: nmos" { e.held } else { 0 };
                EstimatedFigure { held, ..e }
            }),
    );
    let matching = inputs.reports.matching.as_mut().expect("a report");
    matching.groups[0].rules.push(MatchingRule {
        rule: "non_minimum_size".into(),
        value: 3.33,
        limit: 2.0,
        passed: true,
        estimate: "estimated_matched_sizes".into(),
        ..Default::default()
    });
    matching
        .estimated
        .extend(words("estimated_matched_sizes", 1));
    inputs
}

/// EstimatesTest.test_each_is_rated_against_ledares_estimate, the whole
/// table's: the voltages' and the matched pair size's lines against the
/// estimates that fill them, and the heading's counts of every line, with
/// those against Ledare's estimates.
#[test]
fn each_is_rated_against_ledares_estimate() {
    let found = results(&estimated(), true, true);
    let gate = of(&found, "Voltages: gate and channel");
    assert_eq!(
        gate.resting,
        "V_GB against the PDK package's rough estimate"
    );
    assert!(!gate.result.contains("unchecked"), "{}", gate.result);
    assert!(
        gate.by.contains(
            "; `V_GB` by the PDK package's rough estimate, from another PDK's rule, GF180MCU's gate \
             maximum to any node, and IHP's VGB_MAX, as SkyWater's ranges give none"
        ),
        "{}",
        gate.by
    );
    let size = of(&found, "Matched pair size");
    assert_eq!(
        size.resting,
        "non-minimum size against the PDK package's rough estimate"
    );
    assert!(
        size.result.contains(
            "Non-minimum size holds 2 times each class's least L and W, by the PDK package's \
             rough estimate, from another PDK's rule, GF180MCU's MP.9"
        ),
        "{}",
        size.result
    );
    assert_eq!(
        heading("sky130A", "", &summary(&found).0),
        "## sky130A: 26 OK (4 against the PDK package's estimates)"
    );
}

/// TwoPdksTest.test_a_not_ok_line_is_against_an_estimate_where_its_items_
/// fall_short: a matching line Not OK for a rule of Ledare's own, the
/// estimate's groups meeting it, rated plainly, its size's sentence naming
/// the estimate once; Not followed against it where a group falls short of
/// the estimate, which the heading counts.
#[test]
fn a_not_ok_line_is_against_an_estimate_where_its_items_fall_short() {
    let mut inputs = estimated();
    let rules = &mut inputs.reports.matching.as_mut().expect("a report").groups[0].rules;
    rules
        .iter_mut()
        .find(|r| r.rule == "end_dummies")
        .expect("end_dummies")
        .passed = false;
    inputs.listed = listed(
        &["matching|M1+M2: end_dummies||a test's"],
        &[],
        Taken::default(),
    );
    let found = results(&inputs, true, true);
    let line = of(&found, "Matching");
    assert_eq!((rating(line), line.resting.as_str()), (Rating::NOT_OK, ""));
    let size = of(&found, "Matched pair size");
    assert!(
        size.result.contains(
            "by the PDK package's rough estimate, from another PDK's rule, GF180MCU's MP.9, as \
             SkyWater publishes no matched-pair size guideline"
        ),
        "{}",
        size.result
    );
    assert_eq!(
        size.result
            .matches("the PDK package's rough estimate")
            .count(),
        1
    );
    assert!(!heading("sky130A", "", &summary(&found).0).contains("Not OK ("));
    let rules = &mut inputs.reports.matching.as_mut().expect("a report").groups[0].rules;
    rules
        .iter_mut()
        .find(|r| r.rule == "non_minimum_size")
        .expect("the size")
        .passed = false;
    inputs.listed = listed(
        &[
            "matching|M1+M2: end_dummies||a test's",
            "matching|M1+M2: non_minimum_size||a test's",
        ],
        &[],
        Taken::default(),
    );
    let found = results(&inputs, true, true);
    let size = of(&found, "Matched pair size");
    assert_eq!(
        (rating(size), size.resting.as_str()),
        (
            Rating::NOT_FOLLOWED,
            "non-minimum size against the PDK package's rough estimate"
        )
    );
    assert!(
        heading("sky130A", "", &summary(&found).0)
            .contains("1 Not OK, 1 Not followed (1 against the PDK package's estimate)")
    );
}

/// TwoPdksTest.test_a_decline_of_another_pdks_estimate_reaches_no_line: a
/// block that declines sky130A's estimates on both PDKs: its declines
/// reach none of gf180mcuD's lines, which the PDK's own figures and rules
/// hold.
#[test]
fn a_decline_of_another_pdks_estimate_reaches_no_line() {
    let mut taken = Taken::default();
    for name in [
        "estimated_gate_body_voltage",
        "estimated_matched_sizes",
        "estimated_tap_contacts",
        "estimated_well_bias",
    ] {
        taken.declined.set(name, "a test's".to_string());
    }
    let mut inputs = toy("gf180mcuD");
    inputs.pdk = "gf180mcuD".into();
    inputs.listed = listed(&[], &[], taken);
    let signoff = inputs.reports.signoff.as_mut().expect("a report");
    signoff.pdk = "gf180mcuD".into();
    signoff
        .checked
        .extend(["well_bias".into(), "tap_contacts".into()]);
    signoff.findings.push(SignoffFinding {
        hazard: "tap_contacts".into(),
        item: "substrate".into(),
        value: 9.6,
        limit: 3.0,
        ratio: 3.0 / 9.6,
        unit: "%".into(),
        at_least: true,
        source: "GF180MCU design manual, 14.3.1 (LU.7)".into(),
        ..Default::default()
    });
    inputs.reports.voltages.as_mut().expect("a report").pdk = "gf180mcuD".into();
    inputs.reports.matching.as_mut().expect("a report").pdk = "gf180mcuD".into();
    let found: Vec<Slot> = slots(&block(true, true), &inputs).expect("slots");
    let line = |check: &str| {
        found
            .iter()
            .find(|slot| slot.check == check)
            .and_then(Slot::listed)
            .unwrap_or_else(|| panic!("{check}"))
    };
    for check in ["Well bias", "Tap contacts"] {
        let line = line(check);
        assert_eq!(
            (rating(line), line.resting.as_str()),
            (Rating::OK, ""),
            "{check}"
        );
    }
    assert!(!line("Voltages: gate and channel").result.contains("Fails"));
    assert_eq!(rating(line("Matching")), Rating::OK);
}

/// The markdown of `inputs`' table on sky130A, as its binary prints it,
/// its introduction its lines', as `table::compose` fills it.
fn rendered(inputs: &ProcessInputs) -> String {
    let found = slots(&block(true, true), inputs).expect("slots");
    let processes = vec![crate::table::process_table("sky130A", &found)];
    crate::render::render(
        &signoff_table_rust_proto::ledare::signoff::table::SignoffTable {
            target: "//blocks/toy:toy_signoff_table".into(),
            block: BLOCK.into(),
            introduction: crate::render::introduction(&processes),
            processes,
            ..Default::default()
        },
    )
    .expect("rendered")
}

/// MainTest.test_it_prints_the_table_of_the_reports, the whole table's:
/// the toy block's reports with Ledare's estimates, its Rules' heading,
/// counting those against them, its header, a Guidelines part, the Tap
/// distance's row, and no line Unlisted.
#[test]
fn it_prints_the_table_of_the_reports() {
    let text = rendered(&estimated());
    assert!(text.starts_with(
        "<!-- Rendered by `bazel run //blocks/toy:toy_signoff_table`. -->\n\n# Sign-off of \
         //blocks/toy:toy\n"
    ));
    let rules = text
        .split('\n')
        .find(|line| line.starts_with("## sky130A rules: "))
        .expect("the rules' heading");
    // table_test.py's `## sky130A rules: \d+ OK(?: \(\d against Ledare's
    // estimates?\))?`, and nothing after it.
    let counts = rules.trim_start_matches("## sky130A rules: ");
    let (ok, against) = counts.split_once(" OK").expect("OK");
    assert!(
        !ok.is_empty() && ok.bytes().all(|b| b.is_ascii_digit()),
        "{rules}"
    );
    let digit = |words: &str| words.len() == 1 && words.bytes().all(|b| b.is_ascii_digit());
    assert!(
        against.is_empty()
            || against
                .strip_prefix(" (")
                .and_then(|rest| {
                    rest.strip_suffix(" against the PDK package's estimates)")
                        .or_else(|| rest.strip_suffix(" against the PDK package's estimate)"))
                })
                .is_some_and(digit),
        "{rules}"
    );
    assert!(text.contains(&format!(
        "{rules}\n\n| Check | Result | What checked it |\n|---|---|---|\n"
    )));
    assert!(text.contains("## sky130A guidelines:"));
    assert!(text.contains("| Tap distance: OK | Worst 0.32 of 15 µm, `M3` | "));
    assert!(!text.contains("Unlisted"));
}

/// MainTest.test_rendered_table_uses_not_ok_in_rules_and_not_followed_in_
/// guidelines, the whole table's: a rule that the block accepts Not OK in
/// Rules, a guideline that it declines Not followed in Guidelines, against
/// Ledare's estimate, each part's heading counting it, and the
/// introduction's legend.
#[test]
fn rendered_table_uses_not_ok_in_rules_and_not_followed_in_guidelines() {
    let mut inputs = estimated();
    let rules = &mut inputs.reports.matching.as_mut().expect("a report").groups[0].rules;
    for rule in rules.iter_mut() {
        if rule.rule == "end_dummies" || rule.rule == "non_minimum_size" {
            rule.passed = false;
        }
    }
    inputs.listed = listed(
        &[
            "matching|M1+M2: end_dummies||a rule's",
            "matching|M1+M2: non_minimum_size||a guideline's",
        ],
        &[],
        Taken::default(),
    );
    let text = rendered(&inputs);
    assert!(text.contains("- **Not OK**: a rule's check found one"));
    assert!(text.contains("- **Not followed**: a guideline's check found one"));
    assert!(text.contains("and is not the foundry's sign-off;"));
    let heading = |part: &str| -> String {
        text.split('\n')
            .find(|line| line.starts_with(&format!("## sky130A {part}: ")))
            .expect("a heading")
            .to_string()
    };
    assert!(
        heading("rules").ends_with(", 1 Not OK"),
        "{}",
        heading("rules")
    );
    assert!(
        heading("guidelines").ends_with(", 1 Not followed (1 against the PDK package's estimate)"),
        "{}",
        heading("guidelines")
    );
    assert!(text.contains("| Matching: Not OK | "));
    assert!(text.contains(
        "| Matched pair size: Not followed, non-minimum size against the PDK package's rough estimate | "
    ));
}
