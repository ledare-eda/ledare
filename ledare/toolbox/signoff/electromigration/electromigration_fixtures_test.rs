// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The steering of the electromigration check's fixtures
//! (electromigration_fixtures.py): the differential pairs at a block's
//! inputs, what is wrong with what its spec says of its steered states,
//! and how each steered DC state's pair splits its current, of the crate's
//! `differential_inputs`, `steering_problem` and `steered_splits`
//! (check.rs), which the check's program reports as `steering` and
//! `steered`, held to what check_test.py held them to through
//! electromigration's extension before its functions went
//! (proposals/done/layout_in_rust.md, step 16j).

use circuit_rust_proto::ledare::{Package, device, module};
use readings_rust_proto::ledare::PoolReadings;
use signoff_electromigration::{
    DifferentialInput, Measured, differential_inputs, steered_splits, steering_problem,
};
use signoff_readings::{At, Dict};

const PACKAGE: &str = "ledare/toolbox/signoff/electromigration";

/// The circuit of the fixture `case`, on gf180mcuD.
fn circuit(case: &str) -> Package {
    signoff_fixtures::circuit(PACKAGE, &format!("{case}_gf180mcuD"))
}

/// What the spec of the fixture `case` declares and refuses, as the
/// check's readings give it.
fn declared(case: &str) -> PoolReadings {
    signoff_fixtures::readings(PACKAGE, &format!("{case}_gf180mcuD"))
}

/// The differential pair, M1 on inp and M2 on inn, of the declared
/// readings' fixtures.
fn pair() -> Package {
    circuit("steered")
}

/// The inverter, whose inputs are no pair.
fn inverter() -> Package {
    circuit("inverter")
}

type Pair = (String, String, Vec<(String, String)>, Vec<(String, String)>);

fn pairs(found: Vec<DifferentialInput>) -> Vec<Pair> {
    found
        .into_iter()
        .map(|p| (p.input, p.image, p.on_input, p.on_image))
        .collect()
}

fn one(input: &str, image: &str, on_input: &str, on_image: &str) -> Vec<Pair> {
    vec![(
        input.to_string(),
        image.to_string(),
        vec![(on_input.to_string(), "d".to_string())],
        vec![(on_image.to_string(), "d".to_string())],
    )]
}

/// What `steering_problem` finds of the spec of the fixture `spec`, given
/// the circuit `package` of the target `target`.
fn problem(spec: &str, package: &Package, target: &str) -> Option<String> {
    steering_problem(&declared(spec), package, target).unwrap()
}

/// Two inputs, mirror images, on the gates of a source-coupled pair, which
/// symmetric or mirrored pairs make mirror images (check_test.py's
/// `test_the_pairs_are_the_schematics`).
#[test]
fn the_pairs_are_the_schematic_s() {
    for package in [pair(), circuit("one_sided")] {
        assert_eq!(
            pairs(differential_inputs(&package).unwrap()),
            one("inn", "inp", "M2", "M1")
        );
    }
    assert!(differential_inputs(&inverter()).unwrap().is_empty());
}

/// A block on its parent's axis lends the parent its pair, named by the
/// flat netlist; mirrored inputs that reach only capacitors' plates, or
/// switches whose sources are on ground, as a clock's, or a replica whose
/// drains are joined, aren't a pair (`test_a_pair_on_a_placed_blocks_axis`).
#[test]
fn a_pair_on_a_placed_block_s_axis() {
    assert_eq!(
        pairs(differential_inputs(&circuit("placed_pair")).unwrap()),
        one("inn", "inp", "XX1.M2", "XX1.M1")
    );
}

/// A schematic whose symmetric pairs are no symmetry says so, rather than
/// which inputs are a pair (`test_pairs_that_are_no_symmetry`): M2 10 nm
/// wider a finger than M1.
#[test]
fn pairs_that_are_no_symmetry() {
    let mut broken = pair();
    let top = broken.top.clone();
    let module = broken.modules.iter_mut().find(|m| m.name == top).unwrap();
    let Some(module::Body::Netlist(netlist)) = &mut module.body else {
        panic!("the pair's top module has a netlist");
    };
    let m2 = netlist.devices.iter_mut().find(|d| d.name == "M2").unwrap();
    let Some(device::Kind::Mosfet(mosfet)) = &mut m2.kind else {
        panic!("M2 is a MOSFET");
    };
    mosfet.finger_width_nm += 10;
    let found = problem("steered", &broken, "//t:pair").unwrap_or_default();
    assert!(
        found.contains("//t:pair's schematic's pairs can't say which inputs are a pair: "),
        "{found}"
    );
}

/// Each input held high, in a DC state or an activity, or a reason why
/// none is; one way alone, or none, refused
/// (`test_each_input_held_high_or_a_reason`).
#[test]
fn each_input_held_high_or_a_reason() {
    for spec in ["steered", "slewing", "balanced"] {
        assert_eq!(problem(spec, &pair(), "//t:pair"), None, "{spec}");
    }
    assert_eq!(
        problem("one_way", &pair(), "//t:pair").as_deref(),
        Some(
            "//t:pair's schematic has a differential pair at its inputs (inn and inp), but its \
             spec declares no DC state or activity that holds inn above inp, as wear follows the \
             most current that each side carries: mark the hook that does, \
             @operating_point(steered=...) or @activity(steered=...) with the input that it \
             holds high, or say why its use holds no input apart, no_steering=\"why\" in its \
             class statement (decisions/specs.md, \"A block with a differential pair at its \
             inputs declares its steered states, ...\")"
        )
    );
    let biased = problem("biased", &pair(), "//t:pair").unwrap_or_default();
    assert!(
        biased.contains("holds inn above inp, inp above inn,"),
        "{biased}"
    );
}

/// A block without a pair needs neither, and refuses a reason or a mark
/// (`test_a_block_without_a_pair_needs_neither`, and the steering of
/// `test_the_test_fails_on_it_whatever_was_measured`).
#[test]
fn a_block_without_a_pair_needs_neither() {
    assert_eq!(problem("biased", &inverter(), "//t:inv"), None);
    assert_eq!(
        problem("balanced", &inverter(), "//t:inv").as_deref(),
        Some(
            "//t:inv's spec says no_steering='a follower of a DC level', but its schematic has \
             no differential pair at its inputs, two input ports that its symmetric or mirrored \
             pairs map to each other, on the gates of a source-coupled pair: remove it from the \
             spec's class statement"
        )
    );
    assert_eq!(
        problem("steered", &inverter(), "//t:inv").as_deref(),
        Some(
            "//t:inv's spec marks high_inn's 'inn', high_inp's 'inp' steered, but no \
             differential pair of its schematic has such an input (its pairs of inputs: none): a \
             steered hook names an input port that the schematic's symmetric or mirrored pairs \
             map to another input, both on the gates of a source-coupled pair \
             (decisions/specs.md, \"A block with a differential pair at its inputs declares its \
             steered states, ...\")"
        )
    );
}

/// A mark names an input of a pair (`test_a_mark_names_an_input_of_a_pair`).
#[test]
fn a_mark_names_an_input_of_a_pair() {
    let found = problem("wrong", &pair(), "//t:pair").unwrap_or_default();
    assert!(
        found.contains(
            "marks held_high's 'tail' steered, but no differential pair of its schematic has \
             such an input (its pairs of inputs: inn and inp)"
        ),
        "{found}"
    );
}

/// `through_m1` A through M1's drain, out of its source, and `through_m2`
/// through M2's, each device named `prefix` and its name.
fn split(prefix: &str, through_m1: f64, through_m2: f64) -> Measured {
    let device = |amperes: f64| -> Dict<String, f64> {
        [("d", amperes), ("g", 0.0), ("s", -amperes), ("b", 0.0)]
            .into_iter()
            .map(|(terminal, value)| (terminal.to_string(), value))
            .collect()
    };
    Measured::Held(
        [("M1", through_m1), ("M2", through_m2)]
            .into_iter()
            .map(|(name, amperes)| (format!("{prefix}{name}"), device(amperes)))
            .collect(),
    )
}

fn at(state: &str, condition: &str) -> At {
    At {
        state: state.to_string(),
        condition: condition.to_string(),
    }
}

/// At each steered DC state, the share through the drains of the MOSFETs
/// on the input held high, where it is the most even of the conditions;
/// of a placed block's pair, its devices by the flat netlist
/// (`test_how_the_pair_splits_its_current`).
#[test]
fn how_the_pair_splits_its_current() {
    let currents: Dict<At, Measured> = [
        (at("high_inp", "tt"), split("", 99e-6, 1e-6)),
        (at("high_inp", "ss"), split("", 95e-6, 5e-6)),
        (at("high_inn", "tt"), split("", 0.0, 0.1e-3)),
        (at("balanced", "tt"), split("", 50e-6, 50e-6)),
    ]
    .into_iter()
    .collect();
    let found = steered_splits(&declared("steered"), &pair(), &currents).unwrap();
    let names = |devices: &[String]| devices.to_vec();
    assert_eq!(
        found
            .iter()
            .map(|s| (
                s.state.as_str(),
                s.input.as_str(),
                s.image.as_str(),
                names(&s.input_devices),
                names(&s.image_devices),
            ))
            .collect::<Vec<_>>(),
        vec![
            (
                "high_inn",
                "inn",
                "inp",
                vec!["M2".to_string()],
                vec!["M1".to_string()]
            ),
            (
                "high_inp",
                "inp",
                "inn",
                vec!["M1".to_string()],
                vec!["M2".to_string()]
            ),
        ]
    );
    assert_eq!(
        found
            .iter()
            .map(|s| (s.input_share, s.condition.as_str()))
            .collect::<Vec<_>>(),
        vec![(1.0, "tt"), (0.95, "ss")]
    );
    // To seven places, as `assertAlmostEqual` held it.
    assert!(
        (found[1].amperes - 100e-6).abs() < 5e-8,
        "{}",
        found[1].amperes
    );
    let placed: Dict<At, Measured> = [(at("high_inp", "tt"), split("XX1.", 99e-6, 1e-6))]
        .into_iter()
        .collect();
    let found = steered_splits(&declared("steered"), &circuit("placed_pair"), &placed).unwrap();
    assert_eq!(
        found
            .iter()
            .map(|s| (names(&s.input_devices), names(&s.image_devices)))
            .collect::<Vec<_>>(),
        vec![(vec!["XX1.M1".to_string()], vec!["XX1.M2".to_string()])]
    );
}
