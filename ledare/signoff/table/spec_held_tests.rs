//! The guidelines that only a spec's limit holds, as table_test.py's
//! SpecHeldTest holds them, on its fixtures: two guidelines of the test's
//! own, a toy circuit and the spec's reports of a spread and a drop.

use std::path::PathBuf;

use buffa::{Message, MessageField};
use circuit_rust_proto::ledare::{
    Device, Instance, Module, Netlist as CircuitNetlist, PdkResistor, Port, port,
};
use measurement_rust_proto::ledare::__buffa::oneof::limit::Kind as LimitKind;
use measurement_rust_proto::ledare::{Condition, Limit, Measurement, Sampled};
use pdk_rust_proto::ledare::{MismatchCell, Simulation};
use quantity_rust_proto::ledare::Quantity;
use rules_rust_proto::drc::{GuidelinePurpose, PurposeAttribution, PurposeSource};
use spec_report_rust_proto::ledare::TestError;

use super::*;
use crate::arguments::Block;
use crate::heading::{heading, summary};
use crate::inputs::ProcessInputs;
use crate::lines::{Slot, slots};

const BLOCK: &str = "//blocks/toy:toy";

fn held(title: &str, source: &str, kind: Holds) -> SpecHeldGuideline {
    SpecHeldGuideline {
        title: title.to_string(),
        source: source.to_string(),
        purposes: vec![PurposeAttribution {
            purpose: GuidelinePurpose::electrical_performance.into(),
            source: PurposeSource::stated.into(),
            ..Default::default()
        }],
        holds: kind.into(),
        ..Default::default()
    }
}

/// table_test.py's `_TOP_METAL` and `_SIZE`.
fn guidelines() -> Vec<SpecHeldGuideline> {
    vec![
        held("Top metal", "A manual, 1", Holds::SUPPLY_WIRING),
        held("Resistor size", "A manual, 2", Holds::RESISTOR_SIZE),
    ]
}

/// table_test.py's `_DESCRIPTOR`: its models draw `drawn_res`'s mismatch.
fn descriptor() -> Pdk {
    Pdk {
        simulation: MessageField::some(Simulation {
            mismatch_cells: vec![MismatchCell {
                cell: "drawn_res".to_string(),
                parameters: vec!["rsh".to_string()],
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// table_test.py's `_circuit`: a toy block with ports `out` and the
/// supply's and ground's of `ports`, placing a child of a resistor of each
/// class and cell of `resistors`.
fn circuit(resistors: &[(&str, &str)], ports: &[&str]) -> Package {
    let child = Module {
        name: "child_0123".to_string(),
        body: Some(Body::Netlist(Box::new(CircuitNetlist {
            devices: resistors
                .iter()
                .enumerate()
                .map(|(index, (class, cell))| Device {
                    name: format!("R{index}"),
                    kind: Some(DeviceKind::PdkResistor(Box::new(PdkResistor {
                        a: "a".to_string(),
                        b: "b".to_string(),
                        device_class: class.to_string(),
                        cell: cell.to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mut top_ports = vec![Port {
        name: "out".to_string(),
        role: port::Role::SIGNAL.into(),
        ..Default::default()
    }];
    for (name, role) in ports.iter().zip([port::Role::SUPPLY, port::Role::GROUND]) {
        top_ports.push(Port {
            name: name.to_string(),
            role: role.into(),
            ..Default::default()
        });
    }
    let top = Module {
        name: "toy_0123".to_string(),
        ports: top_ports,
        body: Some(Body::Netlist(Box::new(CircuitNetlist {
            instances: vec![Instance {
                name: "X1".to_string(),
                module: "child_0123".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    Package {
        modules: vec![child, top],
        top: "toy_0123".to_string(),
        ..Default::default()
    }
}

fn estimated() -> Package {
    circuit(&[("estimated", "estimated_res")], &["vdd", "vss"])
}

/// table_test.py's `_measured`.
fn measured(
    test: &str,
    label: &str,
    value: f64,
    at_most: f64,
    sampled: bool,
    kind: Holds,
) -> Measurement {
    Measurement {
        test: test.to_string(),
        label: label.to_string(),
        holds: kind.into(),
        value,
        passed: value <= at_most,
        relative_margin: (at_most - value) / at_most,
        limit: MessageField::some(Limit {
            kind: Some(LimitKind::AtMost(at_most)),
            ..Default::default()
        }),
        sampled: if sampled {
            MessageField::some(Sampled {
                estimate: 0.8 * value,
                samples: 64,
                confidence: 0.95,
                ..Default::default()
            })
        } else {
            MessageField::none()
        },
        ..Default::default()
    }
}

/// table_test.py's `_held_reports`' arguments.
struct Held<'a> {
    spread: f64,
    drop: Option<f64>,
    tests: &'a [&'a str],
    declined: bool,
    label: &'a str,
    holds: bool,
}

impl Default for Held<'_> {
    fn default() -> Self {
        Held {
            spread: 0.01,
            drop: Some(0.05),
            tests: &["test_spread"],
            declined: false,
            label: "ratio_3sigma",
            holds: true,
        }
    }
}

/// table_test.py's `_held_reports`: the spec's reports before and after
/// layout, a spread of Monte Carlo samples and, after layout, a drop.
fn reports(held: Held<'_>) -> (Vec<SpecReport>, Vec<SpecReport>) {
    let kinds = if held.holds {
        (Holds::RESISTOR_SIZE, Holds::SUPPLY_WIRING)
    } else {
        (Holds::HOLDS_UNSPECIFIED, Holds::HOLDS_UNSPECIFIED)
    };
    let mut found = Vec::new();
    for netlist in [Netlist::SCHEMATIC, Netlist::EXTRACTED] {
        let mut measurements = vec![measured(
            "test_spread",
            held.label,
            held.spread,
            0.02,
            true,
            kinds.0,
        )];
        if let Some(drop) = held.drop
            && netlist == Netlist::EXTRACTED
        {
            measurements.push(measured(
                "test_drop",
                "drop_budget",
                drop,
                0.1,
                false,
                kinds.1,
            ));
        }
        found.push(SpecReport {
            block: BLOCK.to_string(),
            pdk: "toy".to_string(),
            module: "toy_0123".to_string(),
            netlist: netlist.into(),
            measurements,
            chosen: vec![ChosenMismatch {
                estimate: "estimated_resistor_mismatch".to_string(),
                phrase: "resistor mismatch".to_string(),
                firmness: "Ledare's estimate".to_string(),
                estimated: "Ledare's estimated".to_string(),
                device_class: "estimated".to_string(),
                cell: "estimated_res".to_string(),
                coefficient_percent_um: 3.47,
                tests: held.tests.iter().map(|t| t.to_string()).collect(),
                declined: held.declined,
                ..Default::default()
            }],
            ..Default::default()
        });
    }
    let after = found.split_off(1);
    (found, after)
}

fn listed(known: &[&str], unsimulated: &[&str], estimates: &[(&str, &str)]) -> Listed {
    let mut entries: listing::Dict<listing::Dict<listing::Entry>> = listing::Dict::new();
    for line in known {
        let [check, item, at_most, why] = line.splitn(4, '|').collect::<Vec<_>>()[..] else {
            panic!("{line}")
        };
        entries.entry(check.as_bytes(), listing::Dict::new).set(
            item.as_bytes(),
            listing::Entry {
                why: why.to_string(),
                at_most: (!at_most.is_empty()).then(|| at_most.parse().unwrap()),
            },
        );
    }
    let mut reasons = listing::Dict::new();
    for (estimate, why) in estimates {
        reasons.set(estimate.as_bytes(), why.as_bytes().to_vec());
    }
    Listed {
        unsimulated: unsimulated.iter().map(|l| l.to_string()).collect(),
        estimates: reasons,
        listed_entries: entries,
        ..Listed::default()
    }
}

/// table_test.py's `_held_lines`: the lines by their checks, in order.
fn lines_of(
    circuit: &Package,
    reports: &(Vec<SpecReport>, Vec<SpecReport>),
    listed: &Listed,
    spec: bool,
) -> Vec<(String, Line)> {
    spec_held_lines(
        &guidelines(),
        circuit,
        &descriptor(),
        &reports.0,
        &reports.1,
        listed,
        spec,
    )
    .unwrap()
    .into_iter()
    .map(|line| (line.check.clone(), line))
    .collect()
}

fn of<'a>(found: &'a [(String, Line)], check: &str) -> &'a Line {
    &found.iter().find(|(c, _)| c == check).expect(check).1
}

fn plain() -> Listed {
    listed(&[], &[], &[])
}

fn checks(found: &[(String, Line)]) -> Vec<&str> {
    found.iter().map(|(c, _)| c.as_str()).collect()
}

const NONE_STATED: &str = "Its spec states no limit with `holds=RESISTOR_SIZE` on a spread of \
                           Monte Carlo samples that vary `estimated`: it could state one of the \
                           spread that their mismatch gives what its use requires, as a \
                           divider's of its ratio";
const NO_DROP_STATED: &str = "Its spec states no limit with `holds=SUPPLY_WIRING` on a drop of \
                              `vdd` or `vss`: it could state one from port to port, at the \
                              current that its use draws, as a power switch's of a supply that \
                              it passes on, but none yet of a drop within a net's wiring, which \
                              no bench measures";

fn rated(line: &Line) -> Option<Rating> {
    line.rating.as_known()
}

#[test]
fn a_spec_that_states_the_holding_limits() {
    let found = lines_of(&estimated(), &reports(Held::default()), &plain(), true);
    assert_eq!(checks(&found), ["Top metal", "Resistor size"]);
    let size = of(&found, "Resistor size");
    assert_eq!(
        (
            size.by.as_str(),
            size.result.as_str(),
            rated(size),
            size.resting.as_str(),
            size.basis.as_known(),
        ),
        (
            "Its spec's limits that state `holds=RESISTOR_SIZE`, on a spread of Monte Carlo \
             samples that vary its resistors, before and after layout; A manual, 2, a \
             guideline; for electrical performance",
            "Held by `spread: ratio_3sigma`, a spread of Monte Carlo samples that vary \
             `estimated`",
            Some(Rating::OK),
            "with Ledare's estimated resistor mismatch",
            Some(Basis::GUIDELINE),
        )
    );
    let top = of(&found, "Top metal");
    assert_eq!(rated(top), Some(Rating::OK));
    assert_eq!(top.result, "Held by `drop: drop_budget`");
    assert_eq!(top.basis.as_known(), Some(Basis::GUIDELINE));
    assert_eq!(
        top.by,
        "Its spec's limit, after layout, that states `holds=SUPPLY_WIRING`, on a drop of its \
         supply or ground from port to port, which its wiring's extracted resistance adds to; A \
         manual, 1, a guideline; for electrical performance"
    );
    // Its structure: the family and key, the guideline's source and
    // purposes, and the holding limits by when.
    assert_eq!(
        (top.family.as_known(), top.key.as_str(), size.key.as_str()),
        (Some(Family::SPEC_HELD), "SUPPLY_WIRING", "RESISTOR_SIZE")
    );
    let by = top.checked_by.as_option().expect("what checked it");
    assert!(by.sources[0].guideline && by.sources[0].words == "A manual, 1");
    assert_eq!(by.purposes[0].words, "electrical performance");
    assert_eq!(
        size.items
            .iter()
            .map(|i| (i.item.as_str(), i.state.as_str(), i.over))
            .collect::<Vec<_>>(),
        [
            ("spread: ratio_3sigma", BEFORE, false),
            ("spread: ratio_3sigma", AFTER, false)
        ]
    );
    assert_eq!(top.items.len(), 1);
}

#[test]
fn a_class_that_the_models_vary_is_held_by_every_holding_spread() {
    let found = lines_of(
        &circuit(&[("drawn", "drawn_res")], &["vdd", "vss"]),
        &reports(Held {
            tests: &[],
            ..Held::default()
        }),
        &plain(),
        true,
    );
    let size = of(&found, "Resistor size");
    assert_eq!(rated(size), Some(Rating::OK));
    assert_eq!(
        size.result,
        "Held by `spread: ratio_3sigma`, a spread of Monte Carlo samples that vary `drawn`"
    );
    // It rests on no mismatch of Ledare's choosing.
    assert_eq!(size.resting, "");
}

/// Unchecked, not Not OK, its result saying what the spec could state.
#[test]
fn a_spec_that_states_none_leaves_them_unchecked() {
    let found = lines_of(
        &estimated(),
        &reports(Held {
            drop: None,
            tests: &[],
            ..Held::default()
        }),
        &plain(),
        true,
    );
    let size = of(&found, "Resistor size");
    assert_eq!(rated(size), Some(Rating::UNCHECKED));
    assert_eq!(
        size.result,
        format!("{NONE_STATED}. `spread: ratio_3sigma` varies none of its resistors")
    );
    assert_eq!(size.resting, "");
    let top = of(&found, "Top metal");
    assert_eq!(rated(top), Some(Rating::UNCHECKED));
    assert_eq!(top.result, NO_DROP_STATED);
}

/// A limit holds a guideline where it states `holds`, whatever its label.
#[test]
fn only_a_limit_that_states_it_holds_them() {
    for label in ["resistor_spread", "ratio_3sigma", "offset_mean"] {
        let found = lines_of(
            &estimated(),
            &reports(Held {
                label,
                holds: false,
                ..Held::default()
            }),
            &plain(),
            true,
        );
        let size = of(&found, "Resistor size");
        assert_eq!(
            (rated(size), size.result.as_str()),
            (Some(Rating::UNCHECKED), NONE_STATED)
        );
        let top = of(&found, "Top metal");
        assert_eq!(
            (rated(top), top.result.as_str()),
            (Some(Rating::UNCHECKED), NO_DROP_STATED)
        );
    }
    let found = lines_of(
        &estimated(),
        &reports(Held {
            label: "offset_3sigma",
            ..Held::default()
        }),
        &plain(),
        true,
    );
    let size = of(&found, "Resistor size");
    assert_eq!(rated(size), Some(Rating::OK));
    assert_eq!(
        size.result,
        "Held by `spread: offset_3sigma`, a spread of Monte Carlo samples that vary `estimated`"
    );
}

/// An expectation that states `holds` at only some of its evaluations holds
/// nothing: Not followed, saying when it states it.
#[test]
fn a_limit_must_state_it_at_every_evaluation() {
    let unset = Holds::HOLDS_UNSPECIFIED;
    let (mut before, mut after) = reports(Held::default());
    before[0].measurements.push(measured(
        "test_drop",
        "drop_budget",
        0.05,
        0.1,
        false,
        Holds::SUPPLY_WIRING,
    ));
    for m in &mut after[0].measurements {
        if m.test == "test_drop" {
            m.holds = unset.into();
        }
    }
    let found = lines_of(&estimated(), &(before, after), &plain(), true);
    let top = of(&found, "Top metal");
    assert_eq!(rated(top), Some(Rating::NOT_FOLLOWED));
    assert_eq!(
        top.result,
        "`drop: drop_budget` states `holds=SUPPLY_WIRING` at only some of its evaluations \
         (before layout, at every one; after layout, at none), so it holds nothing: a spec \
         states it with every evaluation of the limit"
    );
    let (before, mut after) = reports(Held::default());
    for m in &mut after[0].measurements {
        if m.test == "test_spread" {
            m.holds = unset.into();
        }
    }
    let found = lines_of(&estimated(), &(before, after), &plain(), true);
    let size = of(&found, "Resistor size");
    assert_eq!(rated(size), Some(Rating::NOT_FOLLOWED));
    assert_eq!(
        size.result,
        "`spread: ratio_3sigma` states `holds=RESISTOR_SIZE` at only some of its evaluations \
         (before layout, at every one; after layout, at none), so it holds nothing: a spec \
         states it with every evaluation of the limit"
    );
    assert_eq!(rated(of(&found, "Top metal")), Some(Rating::OK));
    let (before, mut after) = reports(Held::default());
    let mut other = measured("test_drop", "drop_budget", 0.05, 0.1, false, unset);
    other.condition = MessageField::some(Condition {
        corner: "ss".to_string(),
        ..Default::default()
    });
    after[0].measurements.push(other);
    let found = lines_of(&estimated(), &(before, after), &plain(), true);
    let top = of(&found, "Top metal");
    assert_eq!(rated(top), Some(Rating::NOT_FOLLOWED));
    assert!(top.result.contains("(after layout, at some)"));
}

/// A block without a spec, one that leaves its Monte Carlo tests out, and
/// one that declines Ledare's estimate of its resistors' mismatch: each
/// Unchecked, with why.
#[test]
fn what_leaves_them_unchecked_is_the_blocks() {
    let found = lines_of(&estimated(), &(vec![], vec![]), &plain(), false);
    for (_, line) in &found {
        assert_eq!(rated(line), Some(Rating::UNCHECKED));
        assert_eq!(
            line.result,
            "None: it has no spec, which would state the limit that holds it"
        );
        assert_eq!(line.basis.as_known(), Some(Basis::GUIDELINE));
    }
    let found = lines_of(
        &estimated(),
        &reports(Held::default()),
        &listed(&[], &["monte_carlo|slow"], &[]),
        true,
    );
    let size = of(&found, "Resistor size");
    assert_eq!(rated(size), Some(Rating::UNCHECKED));
    assert_eq!(
        size.result,
        "Its tests of Monte Carlo samples aren't simulated, as its BUILD.bazel lists: slow"
    );
    let found = lines_of(
        &estimated(),
        &reports(Held {
            declined: true,
            ..Held::default()
        }),
        &listed(&[], &[], &[("estimated_resistor_mismatch", "why")]),
        true,
    );
    let size = of(&found, "Resistor size");
    assert_eq!(rated(size), Some(Rating::UNCHECKED));
    assert_eq!(
        size.result,
        "`spread: ratio_3sigma` varies none of its resistors. Its Monte Carlo tests leave \
         `estimated` at nominal, as its BUILD.bazel declines Ledare's estimate: why"
    );
    assert_eq!(size.resting, "without Ledare's estimated resistor mismatch");
}

/// Unchecked, as the spec could state a limit of samples that vary it.
#[test]
fn a_resistor_that_no_monte_carlo_test_varies() {
    let found = lines_of(
        &circuit(&[("fixed", "fixed_res")], &["vdd", "vss"]),
        &reports(Held::default()),
        &plain(),
        true,
    );
    let size = of(&found, "Resistor size");
    assert_eq!(rated(size), Some(Rating::UNCHECKED));
    assert!(size.result.contains("vary `fixed`: it could state"));
}

/// Not followed, naming the limit, and what the block accepts of it after
/// layout.
#[test]
fn a_holding_limit_that_falls_short() {
    let found = lines_of(
        &estimated(),
        &reports(Held {
            spread: 0.03,
            drop: Some(0.2),
            ..Held::default()
        }),
        &listed(&["postlayout|drop: drop_budget||a long feed"], &[], &[]),
        true,
    );
    let size = of(&found, "Resistor size");
    assert_eq!(rated(size), Some(Rating::NOT_FOLLOWED));
    assert_eq!(
        size.result,
        "`spread: ratio_3sigma` falls short before layout. `spread: ratio_3sigma` falls short \
         after layout"
    );
    let top = of(&found, "Top metal");
    assert_eq!(rated(top), Some(Rating::NOT_FOLLOWED));
    assert_eq!(
        top.result,
        "`drop: drop_budget` falls short after layout, which its exceptions file accepts: a long \
         feed"
    );
    assert_eq!(
        top.items
            .iter()
            .map(|i| (i.over, i.accepted.as_str()))
            .collect::<Vec<_>>(),
        [(true, "a long feed")]
    );
}

fn quantity(value: f64, unit: &str) -> MessageField<Quantity, buffa::Inline<Quantity>> {
    MessageField::some(Quantity {
        value: Some(value),
        unit: Some(unit.to_string()),
        ..Default::default()
    })
}

/// A spread whose test errs after layout and a drop whose test errs at
/// another condition: Not followed, with the error; a stage that doesn't
/// evaluate a holding limit, with no error, leaves it Unchecked.
#[test]
fn a_limit_must_hold_at_every_stage_and_condition() {
    let (mut before, mut after) = reports(Held::default());
    after[0].measurements.retain(|m| m.test != "test_spread");
    after[0].errors.push(TestError {
        test: "test_spread".to_string(),
        condition: MessageField::some(Condition {
            corner: "tt".to_string(),
            temperature: quantity(27.0, "degC"),
            vdd: quantity(1.8, "V"),
            ..Default::default()
        }),
        message: "the samples don't spread".to_string(),
        ..Default::default()
    });
    after[0].errors.push(TestError {
        test: "test_drop".to_string(),
        condition: MessageField::some(Condition {
            corner: "ss".to_string(),
            temperature: quantity(125.0, "degC"),
            vdd: quantity(1.62, "V"),
            ..Default::default()
        }),
        message: "no operating point".to_string(),
        ..Default::default()
    });
    let found = lines_of(
        &estimated(),
        &(before.clone(), after.clone()),
        &plain(),
        true,
    );
    let size = of(&found, "Resistor size");
    assert_eq!(rated(size), Some(Rating::NOT_FOLLOWED));
    assert_eq!(
        size.result,
        "`spread` [tt, 27 °C, vdd 1.8 V] errs after layout: the samples don't spread"
    );
    let top = of(&found, "Top metal");
    assert_eq!(rated(top), Some(Rating::NOT_FOLLOWED));
    assert_eq!(
        top.result,
        "`drop` [ss, 125 °C, vdd 1.62 V] errs after layout: no operating point"
    );
    after[0].errors.clear();
    let found = lines_of(
        &estimated(),
        &(before.clone(), after.clone()),
        &plain(),
        true,
    );
    let size = of(&found, "Resistor size");
    assert_eq!(rated(size), Some(Rating::UNCHECKED));
    assert_eq!(
        size.result,
        "Held by `spread: ratio_3sigma`, a spread of Monte Carlo samples that vary `estimated`. \
         `spread: ratio_3sigma` isn't evaluated after layout"
    );
    after[0].measurements.retain(|m| m.test != "test_drop");
    before[0].measurements.push(measured(
        "test_drop",
        "drop_budget",
        0.05,
        0.1,
        false,
        Holds::SUPPLY_WIRING,
    ));
    let found = lines_of(&estimated(), &(before, after), &plain(), true);
    let top = of(&found, "Top metal");
    assert_eq!(rated(top), Some(Rating::UNCHECKED));
    assert_eq!(
        top.result,
        "`drop: drop_budget` isn't evaluated after layout"
    );
}

/// No resistor, no resistor's line; no port of supply or ground, no top
/// metal's.
#[test]
fn a_block_without_what_they_are_of_has_no_lines() {
    let reports = reports(Held::default());
    assert_eq!(
        checks(&lines_of(
            &circuit(&[], &["vdd", "vss"]),
            &reports,
            &plain(),
            true
        )),
        ["Top metal"]
    );
    assert_eq!(
        checks(&lines_of(
            &circuit(&[("drawn", "drawn_res")], &[]),
            &reports,
            &plain(),
            true
        )),
        ["Resistor size"]
    );
}

/// sky130A's answers of the table's set, with `extra` spec-held guidelines.
fn sky130a(extra: Vec<SpecHeldGuideline>) -> ProcessInputs {
    let rlocation = std::env::var("SKY130A_ANSWERS").expect("set");
    let path: PathBuf = runfiles::Runfiles::create()
        .expect("the test's runfiles")
        .rlocation(&rlocation)
        .expect("in the runfiles");
    let filled = signoff_answers_rust_proto::ledare::SignoffAnswers::decode_from_slice(
        &std::fs::read(path).expect("read"),
    )
    .expect("decoded");
    let mut answers = filled.answers.as_option().cloned().expect("a catalogue");
    answers.spec_held_guidelines.extend(extra);
    let mut found = ProcessInputs {
        pdk: "sky130A".to_string(),
        answers_bytes: answers.encode_to_vec(),
        answers,
        ..Default::default()
    };
    let r = &mut found.reports;
    r.drc = Some(Default::default());
    r.lvs = Some(lvs_report_rust_proto::ledare::LvsReport {
        netlists_match: true,
        properties_match: true,
        ..Default::default()
    });
    r.signoff = Some(Default::default());
    r.matching = Some(Default::default());
    r.symmetry = Some(Default::default());
    r.electromigration = Some(Default::default());
    r.voltages = Some(Default::default());
    r.resistor_currents = Some(Default::default());
    r.preferred_resistor_currents = Some(Default::default());
    r.high_voltage_wells = Some(Default::default());
    r.poly_currents = Some(Default::default());
    r.narrow_poly = Some(Default::default());
    r.hot_carriers = Some(Default::default());
    r.diode_bias = Some(Default::default());
    found
}

/// In the Guidelines part of the table's lines, last, and counted in its
/// heading by their ratings; the circuit's report needed. The heading is
/// of the ported guideline lines alone, as the rest of the part is ported
/// by other families' MRs.
#[test]
fn the_guidelines_heading_counts_them() {
    let mut on = sky130a(guidelines());
    on.descriptor.simulation = MessageField::some(Simulation {
        mismatch_cells: vec![MismatchCell {
            cell: "sky130_fd_pr__res_high_po_0p35".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    });
    on.reports.circuit = Some(circuit(
        &[("poly_high", "sky130_fd_pr__res_high_po_0p35")],
        &["vdd", "vss"],
    ));
    (on.reports.spec, on.reports.postlayout) = reports(Held {
        drop: None,
        ..Held::default()
    });
    let block = Block {
        layout: true,
        spec: true,
        ..Default::default()
    };
    let found = slots(&block, &on).expect("slots");
    let every: Vec<Line> = found
        .iter()
        .filter(|slot| slot.basis == Basis::GUIDELINE)
        .filter_map(Slot::listed)
        .cloned()
        .collect();
    // The other guideline lines are other families', MR 5's among them,
    // whose ratings these reports don't decide; the last two are these.
    let guidelines = &every[every.len() - 2..];
    assert_eq!(
        guidelines
            .iter()
            .map(|l| (l.check.as_str(), rated(l)))
            .collect::<Vec<_>>(),
        [
            ("Top metal", Some(Rating::UNCHECKED)),
            ("Resistor size", Some(Rating::OK))
        ]
    );
    assert_eq!(found.last().map(|s| s.family), Some(Family::SPEC_HELD));
    assert_eq!(
        heading("sky130A", "guidelines", &summary(guidelines).0),
        "## sky130A guidelines: 1 OK, 1 Unchecked"
    );
    on.reports.circuit = None;
    assert_eq!(
        slots(&block, &on).unwrap_err(),
        "no report of circuit".to_string()
    );
}

/// table.py's refusals, in Python's words: a guideline that nothing holds,
/// a module that the circuit lacks, a top of no module or of two, modules
/// nested past the walk's depth, and the spec's listing after layout read
/// where its line reads it.
#[test]
fn its_refusals() {
    let reports = reports(Held::default());
    let nothing = vec![held("Nothing", "A manual, 3", Holds::HOLDS_UNSPECIFIED)];
    assert_eq!(
        spec_held_lines(
            &nothing,
            &estimated(),
            &descriptor(),
            &reports.0,
            &reports.1,
            &plain(),
            true
        )
        .unwrap_err(),
        "Nothing: a guideline that nothing holds"
    );
    let mut lacking = estimated();
    lacking.modules.remove(0);
    let size = vec![guidelines().remove(1)];
    let top = vec![guidelines().remove(0)];
    let run = |guidelines: &[SpecHeldGuideline], circuit: &Package, listed: &Listed| {
        spec_held_lines(
            guidelines,
            circuit,
            &descriptor(),
            &reports.0,
            &reports.1,
            listed,
            true,
        )
    };
    assert_eq!(run(&size, &lacking, &plain()).unwrap_err(), "'child_0123'");
    let mut twice = estimated();
    twice.modules.push(twice.modules[1].clone());
    assert_eq!(
        run(&top, &twice, &plain()).unwrap_err(),
        "too many values to unpack (expected 1)"
    );
    let mut none = estimated();
    none.top = "other".to_string();
    assert_eq!(
        run(&top, &none, &plain()).unwrap_err(),
        "not enough values to unpack (expected 1, got 0)"
    );
    // A module that places itself.
    let mut cycle = estimated();
    if let Some(Body::Netlist(netlist)) = &mut cycle.modules[0].body {
        netlist.instances.push(Instance {
            name: "X2".to_string(),
            module: "child_0123".to_string(),
            ..Default::default()
        });
    }
    assert_eq!(
        run(&size, &cycle, &plain()).unwrap_err(),
        "maximum recursion depth exceeded"
    );
    let bad = listed(&["postlayout|drop||why"], &[], &[]);
    assert!(
        run(&top, &estimated(), &bad)
            .unwrap_err()
            .starts_with("postlayout item 'drop' isn't a test and an expectation")
    );
}

/// The walk of the resistors keeps each class's last cell as Python's walk
/// does, where a module placed twice is found once.
#[test]
fn the_last_cell_of_a_class() {
    let mut package = circuit(&[("poly", "first")], &["vdd", "vss"]);
    let mut second = package.modules[0].clone();
    second.name = "second".to_string();
    if let Some(Body::Netlist(netlist)) = &mut second.body
        && let Some(DeviceKind::PdkResistor(resistor)) = &mut netlist.devices[0].kind
    {
        resistor.cell = "second".to_string();
    }
    package.modules.push(second);
    if let Some(Body::Netlist(netlist)) = &mut package.modules[1].body {
        for module in ["second", "child_0123"] {
            netlist.instances.push(Instance {
                module: module.to_string(),
                ..Default::default()
            });
        }
    }
    let classes = resistors(&package).unwrap();
    assert_eq!(
        classes.into_iter().collect::<Vec<_>>(),
        [("poly".to_string(), "first".to_string())]
    );
}

/// The gate holds the lines to their structure.
#[test]
fn the_gate_holds_their_structure() {
    let found = lines_of(&estimated(), &reports(Held::default()), &plain(), true);
    let lines: Vec<Slot> = found.into_iter().map(|(_, l)| Slot::line(l)).collect();
    let processes = vec![crate::table::process_table("sky130A", &lines)];
    let introduction = crate::render::introduction(&processes);
    let table = signoff_table_rust_proto::ledare::signoff::table::SignoffTable {
        target: "//t:t".to_string(),
        block: "//t".to_string(),
        processes,
        introduction,
        ..Default::default()
    };
    assert_eq!(crate::gate::consistent(&table), Vec::<String>::new());
    let mut broken = table.clone();
    let part = broken.processes[0]
        .parts
        .iter_mut()
        .find(|p| p.basis.as_known() == Some(Basis::GUIDELINE))
        .expect("guidelines");
    part.lines[0].key = "OTHER".to_string();
    part.lines[1].items[0].state = "later".to_string();
    let found = crate::gate::consistent(&broken);
    for problem in [
        "isn't the guideline's that it holds",
        "isn't an item of a stage",
    ] {
        assert!(
            found.iter().any(|p| p.contains(problem)),
            "{problem}: {found:?}"
        );
    }
}

/// A module of `resistors`, each a class and cell, placing `places`.
fn module(name: &str, resistors: &[(&str, &str)], places: &[&str]) -> Module {
    Module {
        name: name.to_string(),
        body: Some(Body::Netlist(Box::new(CircuitNetlist {
            devices: resistors
                .iter()
                .map(|(class, cell)| Device {
                    name: "R".to_string(),
                    kind: Some(DeviceKind::PdkResistor(Box::new(PdkResistor {
                        device_class: class.to_string(),
                        cell: cell.to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                })
                .collect(),
            instances: places
                .iter()
                .map(|placed| Instance {
                    name: "X".to_string(),
                    module: placed.to_string(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The review's circuit: `m0` holds a resistor, each `m<i>` places
/// `m<i-1>`, and the top places `m0`, `m1`, ... `m<last>` in that order, so
/// that each module is walked first shallow and found again deeper: a
/// module found again counts its walk's nesting where it is placed again,
/// as Python's walk, which walks it again, nests, and refuses where it
/// would nest past the walk's depth (Python refuses, of `m1099`).
#[test]
fn a_cached_module_counts_its_nesting() {
    let chain = |last: usize| {
        let mut modules = vec![module("m0", &[("drawn", "drawn_res")], &[])];
        for i in 1..=last {
            modules.push(module(&format!("m{i}"), &[], &[&format!("m{}", i - 1)]));
        }
        let names: Vec<String> = (0..=last).map(|i| format!("m{i}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        modules.push(module("top", &[], &names));
        Package {
            modules,
            top: "top".to_string(),
            ..Default::default()
        }
    };
    assert_eq!(
        resistors(&chain(1099)).unwrap_err(),
        "maximum recursion depth exceeded"
    );
    let reports = reports(Held::default());
    let size = vec![guidelines().remove(1)];
    assert_eq!(
        spec_held_lines(
            &size,
            &chain(1099),
            &descriptor(),
            &reports.0,
            &reports.1,
            &plain(),
            true
        )
        .unwrap_err(),
        "maximum recursion depth exceeded"
    );
    // The top at 0, `m<last>` at 1 and `m0` at `last + 1`: within the
    // walk's depth up to 299 levels below the top, and past it at 300.
    assert_eq!(
        resistors(&chain(298))
            .unwrap()
            .into_iter()
            .collect::<Vec<_>>(),
        [("drawn".to_string(), "drawn_res".to_string())]
    );
    assert!(resistors(&chain(299)).is_err());
}

/// Two classes held by the same limits are one sentence, of a module that
/// two blocks place, as table.py groups them by the limits that hold them.
#[test]
fn classes_held_alike_across_a_shared_hierarchy() {
    let circuit = Package {
        modules: vec![
            module(
                "shared",
                &[("estimated", "estimated_res"), ("drawn", "drawn_res")],
                &[],
            ),
            module("left", &[], &["shared"]),
            module("right", &[("drawn", "drawn_res")], &["shared"]),
            Module {
                ports: vec![Port {
                    name: "vdd".to_string(),
                    role: port::Role::SUPPLY.into(),
                    ..Default::default()
                }],
                ..module("top", &[], &["left", "right"])
            },
        ],
        top: "top".to_string(),
        ..Default::default()
    };
    let found = lines_of(&circuit, &reports(Held::default()), &plain(), true);
    let size = of(&found, "Resistor size");
    assert_eq!(rated(size), Some(Rating::OK));
    assert_eq!(
        size.result,
        "Held by `spread: ratio_3sigma`, a spread of Monte Carlo samples that vary `drawn` and \
         `estimated`"
    );
}

/// A mismatch that the block gives its own figure for: the line rests on
/// the block's own, in place of Ledare's estimate.
#[test]
fn a_mismatch_that_the_block_overrides() {
    let (mut before, mut after) = reports(Held::default());
    for report in before.iter_mut().chain(after.iter_mut()) {
        report.chosen[0].own_percent_um = 2.5;
    }
    let found = lines_of(&estimated(), &(before, after), &plain(), true);
    let size = of(&found, "Resistor size");
    assert_eq!(rated(size), Some(Rating::OK));
    assert_eq!(
        size.resting,
        "with the block's own resistor mismatch, in place of Ledare's estimate"
    );
}

/// A shortfall after layout that the block lists with a bound: accepted
/// with its reason, the line Not followed all the same.
#[test]
fn a_bounded_listing() {
    let found = lines_of(
        &estimated(),
        &reports(Held {
            spread: 0.03,
            ..Held::default()
        }),
        &listed(
            &["postlayout|spread: ratio_3sigma|1.5|a wide spread"],
            &[],
            &[],
        ),
        true,
    );
    let size = of(&found, "Resistor size");
    assert_eq!(rated(size), Some(Rating::NOT_FOLLOWED));
    assert_eq!(
        size.result,
        "`spread: ratio_3sigma` falls short before layout. `spread: ratio_3sigma` falls short \
         after layout, which its exceptions file accepts: a wide spread"
    );
    // The items' contract (review of C1, finding 3): the shortfall after
    // layout accepted by the exceptions file's entry, with its listed bound,
    // its sentence the entry's acceptance, words unchanged; the one before by
    // nothing; and a mutation of either, its words left alone, refused by
    // the whole gate.
    let after = &size.items[1];
    assert_eq!(after.at_most, Some(1.5));
    let acceptance = size
        .sentences
        .iter()
        .find_map(|s| match &s.of {
            Some(signoff_table_rust_proto::ledare::signoff::table::sentence::Of::Acceptance(a)) => {
                Some((s.words.as_str(), a))
            }
            _ => None,
        })
        .expect("the entry's acceptance");
    assert_eq!(
        (
            acceptance.0,
            acceptance.1.statement.as_str(),
            acceptance.1.why.as_str(),
            acceptance.1.items[0].item.as_str(),
            acceptance.1.items[0].at_most
        ),
        (
            "`spread: ratio_3sigma` falls short after layout, which its exceptions file accepts: \
             a wide spread",
            KNOWN_VIOLATION,
            "a wide spread",
            "spread: ratio_3sigma",
            Some(1.5)
        )
    );
    assert_eq!(crate::gate::consistent_line(size), Vec::<String>::new());
    let accepted: Vec<(&str, bool, &str, &str)> = size
        .items
        .iter()
        .map(|i| {
            (
                i.state.as_str(),
                i.over,
                i.accepted_by.as_str(),
                i.accepted.as_str(),
            )
        })
        .collect();
    assert_eq!(
        accepted,
        [
            (BEFORE, true, "", ""),
            (AFTER, true, KNOWN_VIOLATION, "a wide spread")
        ]
    );
    fails_each(
        size,
        &[
            (
                "unaccepted",
                "carries what accepts it, but nothing accepts it",
                &|l| l.items[1].accepted_by.clear(),
            ),
            (
                "accepted before layout",
                "not after layout by an entry",
                &|l| l.items[0].accepted_by = KNOWN_VIOLATION.into(),
            ),
            ("its bound lost", "no acceptance of it names it so", &|l| {
                l.items[1].at_most = None
            }),
            (
                "its acceptance a note",
                "isn't an acceptance of the shortfall",
                &|l| {
                    let at = l
                        .sentences
                        .iter()
                        .position(|s| s.words.contains("which its exceptions file accepts"))
                        .expect("the shortfall");
                    l.sentences[at].of = crate::words::note("").of;
                },
            ),
        ],
    );
}

/// What the gate finds of one line.
fn gate_of(line: &Line) -> Vec<String> {
    let processes = vec![crate::table::process_table(
        "sky130A",
        &[Slot::line(line.clone())],
    )];
    let introduction = crate::render::introduction(&processes);
    let table = signoff_table_rust_proto::ledare::signoff::table::SignoffTable {
        target: "//t:t".to_string(),
        block: "//t".to_string(),
        processes,
        introduction,
        ..Default::default()
    };
    crate::gate::consistent(&table)
}

/// A change of a line, its words left alone.
type Change = dyn Fn(&mut Line);

/// Each change of `line`'s structure, its words left alone, fails the gate
/// with `problem`; the line itself passes.
fn fails_each(line: &Line, changes: &[(&str, &str, &Change)]) {
    assert_eq!(gate_of(line), Vec::<String>::new(), "{}", line.result);
    for (what, problem, change) in changes {
        let mut changed = line.clone();
        change(&mut changed);
        let found = gate_of(&changed);
        assert!(
            found.iter().any(|p| p.contains(problem)),
            "{what}: {problem}: {found:?}"
        );
    }
}

fn by_of(line: &mut Line) -> &mut signoff_table_rust_proto::ledare::signoff::table::CheckedBy {
    line.checked_by.get_or_insert_default()
}

/// The review's mutations of the structure, words untouched: what checked
/// it, what follows its rating, a decline, what its checks leave out and
/// its items, each of which the gate refuses.
#[test]
fn the_gate_holds_each_field() {
    use signoff_table_rust_proto::ledare::signoff::table::{
        Place, Resting, estimate_note, left_out::Whose, resting, sentence::Of,
    };
    const SOURCE: &str = "its source isn't one guideline's";
    const CLAUSE: &str = "isn't a resistor's mismatch";
    const ALONE: &str = "once, alone";
    let held = lines_of(&estimated(), &reports(Held::default()), &plain(), true);
    let unused: Vec<(&str, &str, &Change)> = vec![
        ("quantity", ALONE, &|l| l.items[0].quantity = "x".into()),
        ("held", ALONE, &|l| l.items[0].held = true),
        ("value", ALONE, &|l| l.items[0].value = 1.0),
        ("limit", ALONE, &|l| l.items[0].limit = 1.0),
        ("ratio", ALONE, &|l| l.items[0].ratio = 1.0),
        ("unit", ALONE, &|l| l.items[0].unit = "V".into()),
        ("least", ALONE, &|l| l.items[0].least = true),
        ("condition", ALONE, &|l| l.items[0].condition = "tt".into()),
        ("time_s", ALONE, &|l| l.items[0].time_s = Some(0.0)),
        ("at_most", ALONE, &|l| l.items[0].at_most = Some(1.0)),
        ("estimate", ALONE, &|l| l.items[0].estimate = "e".into()),
        ("unchecked", ALONE, &|l| l.items[0].unchecked = "u".into()),
        ("detail", ALONE, &|l| l.items[0].detail = "d".into()),
        ("places", ALONE, &|l| {
            l.items[0].places.push(Place::default())
        }),
    ];
    let mut changes: Vec<(&str, &str, &Change)> = vec![
        ("source's words", SOURCE, &|l| {
            by_of(l).sources[0].words = "Another manual".into()
        }),
        ("purposes cleared", SOURCE, &|l| by_of(l).purposes.clear()),
        ("a purpose's words", SOURCE, &|l| {
            by_of(l).purposes[0].words = "yield".into()
        }),
        ("a purpose's reading", SOURCE, &|l| {
            by_of(l).purposes[0].package_reading = true
        }),
        ("a measured", SOURCE, &|l| by_of(l).measured = "x".into()),
        ("a mismatch made a netlist", CLAUSE, &|l| {
            l.rests_on[0].kind = resting::Kind::NETLIST.into()
        }),
        ("a clause's holds", CLAUSE, &|l| {
            l.rests_on[0].holds = "the width".into()
        }),
        ("clauses removed", "has no clause", &|l| l.rests_on.clear()),
        ("items removed", "isn't of its items' limits", &|l| {
            l.items.clear()
        }),
        (
            "an item renamed",
            "is an item of no limit that holds it",
            &|l| l.items[0].item = "spread: other".into(),
        ),
        ("an item's stage, valid", ALONE, &|l| {
            l.items[1].state = BEFORE.into()
        }),
        ("an item over", "which its words don't say", &|l| {
            l.items[0].over = true
        }),
        ("an item accepted", "doesn't fall short", &|l| {
            l.items[0].accepted = "why".into()
        }),
    ];
    changes.extend(unused);
    fails_each(of(&held, "Resistor size"), &changes);

    let declined = lines_of(
        &estimated(),
        &reports(Held {
            declined: true,
            ..Held::default()
        }),
        &listed(&[], &[], &[("estimated_resistor_mismatch", "why")]),
        true,
    );
    fn note_of(l: &mut Line) -> &mut EstimateNote {
        l.sentences
            .iter_mut()
            .find_map(|s| match &mut s.of {
                Some(Of::Estimate(note)) => Some(note.as_mut()),
                _ => None,
            })
            .expect("a decline")
    }
    const DECLINE: &str = "isn't a decline of the estimate that it names";
    fails_each(
        of(&declined, "Resistor size"),
        &[
            ("the estimate renamed", DECLINE, &|l| {
                note_of(l).estimate = "estimated_other".into()
            }),
            ("given, not declined", DECLINE, &|l| {
                note_of(l).kind = estimate_note::Kind::GIVEN.into()
            }),
            ("the clause's estimate", DECLINE, &|l| {
                l.rests_on[0].estimate = "estimated_other".into()
            }),
        ],
    );

    let short = lines_of(
        &estimated(),
        &reports(Held {
            spread: 0.03,
            drop: Some(0.2),
            ..Held::default()
        }),
        &listed(&["postlayout|drop: drop_budget||a long feed"], &[], &[]),
        true,
    );
    fails_each(
        of(&short, "Top metal"),
        &[
            ("its reason", "which its words don't say", &|l| {
                l.items[0].accepted = "another".into()
            }),
            ("not over", "is no item's shortfall", &|l| {
                l.items[0].over = false;
                l.items[0].accepted.clear();
            }),
            ("a clause", CLAUSE, &|l| {
                l.rests_on.push(Resting {
                    words: "with x".into(),
                    kind: resting::Kind::MISMATCH.into(),
                    ..Default::default()
                })
            }),
        ],
    );

    let left = lines_of(
        &estimated(),
        &reports(Held::default()),
        &listed(&[], &["monte_carlo|slow"], &[]),
        true,
    );
    fn left_of(l: &mut Line) -> &mut signoff_table_rust_proto::ledare::signoff::table::LeftOut {
        l.sentences
            .iter_mut()
            .find_map(|s| match &mut s.of {
                Some(Of::LeftOut(left)) => Some(left.as_mut()),
                _ => None,
            })
            .expect("what is left out")
    }
    const LEFT: &str = "isn't its kinds' and why";
    fails_each(
        of(&left, "Resistor size"),
        &[
            ("its kind", LEFT, &|l| {
                left_of(l).what = vec!["gradients".into()]
            }),
            ("its reason", LEFT, &|l| left_of(l).why = "OTHER".into()),
            ("whose", LEFT, &|l| left_of(l).whose = Whose::REPORT.into()),
        ],
    );
    // A block without a spec has no item, and the gate holds it so.
    let none = lines_of(&estimated(), &reports(Held::default()), &plain(), false);
    for (_, line) in &none {
        assert!(line.items.is_empty());
        assert_eq!(gate_of(line), Vec::<String>::new());
    }
}

/// A shortfall that the exceptions file accepts at a bound of NaN, of 0, of
/// -0 or of infinity (review of C1's fixes, finding 3): the bound on the
/// item and on the acceptance the same double to the bit, which the whole
/// gate holds, as table.py renders each.
#[test]
fn a_bound_of_every_double() {
    for bound in ["nan", "0", "-0", "inf"] {
        let found = lines_of(
            &estimated(),
            &reports(Held {
                spread: 0.03,
                ..Held::default()
            }),
            &listed(
                &[format!("postlayout|spread: ratio_3sigma|{bound}|a wide spread").as_str()],
                &[],
                &[],
            ),
            true,
        );
        let size = of(&found, "Resistor size");
        let at_most = size.items[1].at_most.expect("a bound");
        assert_eq!(
            at_most.to_bits(),
            bound.parse::<f64>().expect("a double").to_bits(),
            "{bound}"
        );
        assert_eq!(
            crate::gate::consistent_line(size),
            Vec::<String>::new(),
            "{bound}"
        );
    }
}

/// The spec-held items' contract on names that begin one another, an
/// entry of an empty reason, and an expectation listed twice under names
/// that read alike (the re-check of C1's fixes): each composed line passes
/// the whole gate.
#[test]
fn the_contract_on_edge_inputs() {
    for known in [
        vec!["postlayout|spread: ratio_3sigma|1.5|"],
        vec![
            "postlayout|spread: ratio_3sigma||a",
            "postlayout|spread: ratio_3sigma1||b",
        ],
    ] {
        let found = lines_of(
            &estimated(),
            &reports(Held {
                spread: 0.03,
                ..Held::default()
            }),
            &listed(&known, &[], &[]),
            true,
        );
        for (_, line) in &found {
            assert_eq!(
                crate::gate::consistent_line(line),
                Vec::<String>::new(),
                "{}",
                line.result
            );
        }
    }
}

/// The items' contract on names and reasons that a sentence's words could
/// be read wrongly of (`gate::HOSTILE`, the third re-check of C1): a measurement labelled so and one labelled with a name that begins with it, falling short; entries of them of such reasons.
/// Each composed line passes the whole gate.
#[test]
fn the_contract_on_hostile_names() {
    let holds = |line: &Line, what: &str| {
        assert_eq!(
            crate::gate::consistent_line(line),
            Vec::<String>::new(),
            "{what}: {}",
            line.result
        );
    };
    for name in crate::gate::HOSTILE {
        for why in crate::gate::HOSTILE {
            let entries = [
                format!("postlayout|spread: {name}||{why}"),
                format!("postlayout|spread: {name}1||{name}"),
            ];
            for known in [Vec::new(), entries.iter().map(String::as_str).collect()] {
                let found = lines_of(
                    &estimated(),
                    &reports(Held {
                        spread: 0.03,
                        label: name,
                        ..Held::default()
                    }),
                    &listed(&known, &[], &[]),
                    true,
                );
                for (_, line) in &found {
                    holds(line, &format!("{name:?} {why:?}"));
                }
            }
        }
    }
}
