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

use circuit_rust_proto::ledare::{
    Connection, Device, DifferentialPair, Instance, Intent, MirroredPair, Module, Mosfet, Netlist,
    Package, Polarity, Port, SymmetryPair, device, intent, module, port,
};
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
             no differential pair at its inputs, two input ports on the gates of a source-coupled \
             pair that its symmetric, mirrored or differential_pair intents pair with each other: \
             remove it from the spec's class statement"
        )
    );
    assert_eq!(
        problem("steered", &inverter(), "//t:inv").as_deref(),
        Some(
            "//t:inv's spec marks high_inn's 'inn', high_inp's 'inp' steered, but no \
             differential pair of its schematic has such an input (its pairs of inputs: none): a \
             steered hook names an input port on the gates of a source-coupled pair that the \
             schematic's symmetric, mirrored or differential_pair intents pair with another input \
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

fn diff_intent(a: &str, b: &str) -> Intent {
    Intent {
        kind: Some(intent::Kind::DifferentialPair(Box::new(DifferentialPair {
            a: a.to_string(),
            b: b.to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn mosfet_device(
    name: &str,
    [d, g, s, b]: [&str; 4],
    polarity: Polarity,
    finger_width_nm: i64,
) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.to_string(),
            g: g.to_string(),
            s: s.to_string(),
            b: b.to_string(),
            cell: if polarity == Polarity::NMOS {
                "nfet_03v3".to_string()
            } else {
                "pfet_03v3".to_string()
            },
            device_class: "core".to_string(),
            polarity: polarity.into(),
            finger_width_nm,
            length_nm: 500,
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn make_port(name: &str, direction: port::Direction, role: port::Role) -> Port {
    Port {
        name: name.to_string(),
        direction: direction.into(),
        role: role.into(),
        ..Default::default()
    }
}

/// Returns a copy of `pair()` with M2 wider than M1 (intentional mismatch),
/// symmetric/mirrored intents removed, and `differential_pair(part("M1"), part("M2"))`
/// declared instead.
fn mismatched_pair() -> Package {
    let mut mismatched = pair();
    let top = mismatched.top.clone();
    let module = mismatched
        .modules
        .iter_mut()
        .find(|m| m.name == top)
        .unwrap();
    let Some(module::Body::Netlist(netlist)) = &mut module.body else {
        panic!("netlist expected");
    };
    let m2 = netlist.devices.iter_mut().find(|d| d.name == "M2").unwrap();
    let Some(device::Kind::Mosfet(mosfet)) = &mut m2.kind else {
        panic!("M2 is a MOSFET");
    };
    mosfet.finger_width_nm += 170;
    netlist.intents.retain(|i| {
        !matches!(
            i.kind,
            Some(intent::Kind::Symmetry(_) | intent::Kind::Mirrored(_))
        )
    });
    netlist.intents.push(diff_intent("M1", "M2"));
    mismatched
}

/// An intentionally mismatched input pair declared with `differential_pair`
/// (and no `symmetric`/`mirrored`) is recognized at the block's inputs, held
/// to the same steering rules as a matched pair, and reports accurate splits
/// including when a MOSFET's drain and source terminals are swapped.
#[test]
fn mismatched_differential_pair_is_recognized_and_steered() {
    let mut mismatched = mismatched_pair();
    assert_eq!(
        pairs(differential_inputs(&mismatched).unwrap()),
        one("inn", "inp", "M2", "M1")
    );
    for spec in ["steered", "slewing", "balanced"] {
        assert_eq!(problem(spec, &mismatched, "//t:pair"), None, "{spec}");
    }
    assert!(
        problem("one_way", &mismatched, "//t:pair")
            .unwrap_or_default()
            .contains("holds inn above inp"),
    );
    assert!(
        problem("biased", &mismatched, "//t:pair")
            .unwrap_or_default()
            .contains("holds inn above inp, inp above inn,"),
    );
    assert!(
        problem("wrong", &mismatched, "//t:pair")
            .unwrap_or_default()
            .contains("marks held_high's 'tail' steered"),
    );

    // Swap M1's d and s: its opposite terminal becomes "s", and steered_splits reads it.
    let top = mismatched.top.clone();
    let module = mismatched
        .modules
        .iter_mut()
        .find(|m| m.name == top)
        .unwrap();
    let Some(module::Body::Netlist(netlist)) = &mut module.body else {
        panic!("netlist expected");
    };
    let m1 = netlist.devices.iter_mut().find(|d| d.name == "M1").unwrap();
    let Some(device::Kind::Mosfet(mosfet)) = &mut m1.kind else {
        panic!("M1 is a MOSFET");
    };
    std::mem::swap(&mut mosfet.d, &mut mosfet.s);

    assert_eq!(
        pairs(differential_inputs(&mismatched).unwrap()),
        vec![(
            "inn".to_string(),
            "inp".to_string(),
            vec![("M2".to_string(), "d".to_string())],
            vec![("M1".to_string(), "s".to_string())],
        )]
    );
    let m1_swapped: Dict<String, f64> = [("d", -90e-6), ("g", 0.0), ("s", 90e-6), ("b", 0.0)]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
    let m2_normal: Dict<String, f64> = [("d", 10e-6), ("g", 0.0), ("s", -10e-6), ("b", 0.0)]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
    let currents: Dict<At, Measured> = [(
        at("high_inp", "tt"),
        Measured::Held(
            [
                ("M1".to_string(), m1_swapped),
                ("M2".to_string(), m2_normal),
            ]
            .into_iter()
            .collect(),
        ),
    )]
    .into_iter()
    .collect();
    let found = steered_splits(&declared("steered"), &mismatched, &currents).unwrap();
    assert_eq!(found.len(), 1);
    assert!((found[0].input_share - 0.9).abs() < 1e-9, "{:?}", found[0]);
    assert!((found[0].amperes - 100e-6).abs() < 1e-12, "{:?}", found[0]);
}

/// Declaring `differential_pair` alongside `symmetric` on a matched pair does
/// not duplicate devices or double-count currents in `steered_splits`.
#[test]
fn overlapping_symmetric_and_differential_pair_deduplicates_devices() {
    let mut overlap = pair();
    let top = overlap.top.clone();
    let module = overlap.modules.iter_mut().find(|m| m.name == top).unwrap();
    let Some(module::Body::Netlist(netlist)) = &mut module.body else {
        panic!("netlist expected");
    };
    netlist.intents.push(diff_intent("M1", "M2"));

    assert_eq!(
        pairs(differential_inputs(&overlap).unwrap()),
        one("inn", "inp", "M2", "M1")
    );
    let currents: Dict<At, Measured> = [(at("high_inp", "tt"), split("", 95e-6, 5e-6))]
        .into_iter()
        .collect();
    let found = steered_splits(&declared("steered"), &overlap, &currents).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].input_devices, vec!["M1"]);
    assert_eq!(found[0].image_devices, vec!["M2"]);
    assert!((found[0].amperes - 100e-6).abs() < 1e-12, "{:?}", found[0]);
}

/// Complementary pairs on the same `(inp, inn)` merge into one input pair and
/// sum currents across both pairs, while an internal `differential_pair` not
/// on `INPUT` ports is ignored.
#[test]
fn complementary_pairs_merge_and_internal_differential_pair_is_ignored() {
    let pkg = Package {
        top: "rail_to_rail".to_string(),
        modules: vec![Module {
            name: "rail_to_rail".to_string(),
            kind: module::Kind::MANUFACTURABLE.into(),
            ports: vec![
                make_port("inp", port::Direction::INPUT, port::Role::SIGNAL),
                make_port("inn", port::Direction::INPUT, port::Role::SIGNAL),
                make_port("outp", port::Direction::OUTPUT, port::Role::SIGNAL),
                make_port("outn", port::Direction::OUTPUT, port::Role::SIGNAL),
                make_port("vdd", port::Direction::INOUT, port::Role::SUPPLY),
                make_port("vss", port::Direction::INOUT, port::Role::GROUND),
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec![
                    "inp", "inn", "outp", "outn", "vdd", "vss", "tn", "tp", "ti", "n1", "n2",
                ]
                .into_iter()
                .map(str::to_string)
                .collect(),
                devices: vec![
                    mosfet_device("MN1", ["outn", "inp", "tn", "vss"], Polarity::NMOS, 1200),
                    mosfet_device("MN2", ["outp", "inn", "tn", "vss"], Polarity::NMOS, 1000),
                    mosfet_device("MP1", ["outn", "inp", "tp", "vdd"], Polarity::PMOS, 2400),
                    mosfet_device("MP2", ["outp", "inn", "tp", "vdd"], Polarity::PMOS, 2000),
                    // Internal second-stage pair (gates on internal nets n1/n2, not INPUT ports).
                    mosfet_device("MI1", ["outn", "n1", "ti", "vss"], Polarity::NMOS, 1100),
                    mosfet_device("MI2", ["outp", "n2", "ti", "vss"], Polarity::NMOS, 1000),
                ],
                intents: vec![
                    diff_intent("MN1", "MN2"),
                    diff_intent("MP1", "MP2"),
                    diff_intent("MI1", "MI2"),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    assert_eq!(
        pairs(differential_inputs(&pkg).unwrap()),
        vec![(
            "inn".to_string(),
            "inp".to_string(),
            vec![
                ("MN2".to_string(), "d".to_string()),
                ("MP2".to_string(), "d".to_string()),
            ],
            vec![
                ("MN1".to_string(), "d".to_string()),
                ("MP1".to_string(), "d".to_string()),
            ],
        )]
    );
    let dev = |a: f64| -> Dict<String, f64> {
        [("d", a), ("g", 0.0), ("s", -a), ("b", 0.0)]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect()
    };
    let currents: Dict<At, Measured> = [(
        at("high_inp", "tt"),
        Measured::Held(
            [
                ("MN1".to_string(), dev(80e-6)),
                ("MN2".to_string(), dev(20e-6)),
                ("MP1".to_string(), dev(10e-6)),
                ("MP2".to_string(), dev(90e-6)),
            ]
            .into_iter()
            .collect(),
        ),
    )]
    .into_iter()
    .collect();
    let found = steered_splits(&declared("steered"), &pkg, &currents).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].input_devices, vec!["MN1", "MP1"]);
    assert_eq!(found[0].image_devices, vec!["MN2", "MP2"]);
    assert!((found[0].amperes - 200e-6).abs() < 1e-12, "{:?}", found[0]);
    assert!((found[0].input_share - 0.45).abs() < 1e-9, "{:?}", found[0]);
}

/// An explicit `differential_pair` in a mismatched child lifts through a
/// wrapper whose inputs wire straight to the child's pair (including inverted
/// polarity), but not when intermediate nets/switches stand in between or when
/// the child's inputs are shorted together.
#[test]
fn explicit_differential_pair_lifts_only_through_direct_input_wiring() {
    let child = Module {
        name: "child_pair".to_string(),
        kind: module::Kind::MANUFACTURABLE.into(),
        ports: vec![
            make_port("inp", port::Direction::INPUT, port::Role::SIGNAL),
            make_port("inn", port::Direction::INPUT, port::Role::SIGNAL),
            make_port("outp", port::Direction::OUTPUT, port::Role::SIGNAL),
            make_port("outn", port::Direction::OUTPUT, port::Role::SIGNAL),
            make_port("vss", port::Direction::INOUT, port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["inp", "inn", "outp", "outn", "t", "vss"]
                .into_iter()
                .map(str::to_string)
                .collect(),
            devices: vec![
                mosfet_device("M1", ["outn", "inp", "t", "vss"], Polarity::NMOS, 1170),
                mosfet_device("M2", ["outp", "inn", "t", "vss"], Polarity::NMOS, 1000),
            ],
            intents: vec![diff_intent("M1", "M2")],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let wrap = |name: &str, inp_net: &str, inn_net: &str| Package {
        top: name.to_string(),
        modules: vec![
            child.clone(),
            Module {
                name: name.to_string(),
                kind: module::Kind::MANUFACTURABLE.into(),
                ports: vec![
                    make_port("inp", port::Direction::INPUT, port::Role::SIGNAL),
                    make_port("inn", port::Direction::INPUT, port::Role::SIGNAL),
                    make_port("outp", port::Direction::OUTPUT, port::Role::SIGNAL),
                    make_port("outn", port::Direction::OUTPUT, port::Role::SIGNAL),
                    make_port("vss", port::Direction::INOUT, port::Role::GROUND),
                ],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["inp", "inn", "gp", "gn", "outp", "outn", "vss"]
                        .into_iter()
                        .map(str::to_string)
                        .collect(),
                    instances: vec![Instance {
                        name: "X1".to_string(),
                        module: "child_pair".to_string(),
                        connections: vec![
                            ("inp", inp_net),
                            ("inn", inn_net),
                            ("outp", "outp"),
                            ("outn", "outn"),
                            ("vss", "vss"),
                        ]
                        .into_iter()
                        .map(|(port, net)| Connection {
                            port: port.to_string(),
                            net: net.to_string(),
                            ..Default::default()
                        })
                        .collect(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    // Direct wiring without parent symmetry lifts XX1.M2 / XX1.M1.
    let direct = wrap("direct", "inp", "inn");
    assert_eq!(
        pairs(differential_inputs(&direct).unwrap()),
        one("inn", "inp", "XX1.M2", "XX1.M1")
    );
    assert_eq!(problem("steered", &direct, "//t:direct"), None);
    let placed: Dict<At, Measured> = [(at("high_inp", "tt"), split("XX1.", 98e-6, 2e-6))]
        .into_iter()
        .collect();
    let splits = steered_splits(&declared("steered"), &direct, &placed).unwrap();
    assert_eq!(splits.len(), 1);
    assert_eq!(splits[0].input_devices, vec!["XX1.M1"]);
    assert_eq!(splits[0].image_devices, vec!["XX1.M2"]);

    // Swapped wiring reverses which child MOSFET belongs to inn vs inp.
    let swapped = wrap("swapped", "inn", "inp");
    assert_eq!(
        pairs(differential_inputs(&swapped).unwrap()),
        one("inn", "inp", "XX1.M1", "XX1.M2")
    );

    // Internal nets (as after input switches) or shorted inputs do not lift.
    let gated = wrap("gated", "gp", "gn");
    assert!(differential_inputs(&gated).unwrap().is_empty());
    let shorted = wrap("shorted", "inp", "inp");
    assert!(differential_inputs(&shorted).unwrap().is_empty());
}

/// Pairing one input with more than one counterpart (either across explicit
/// `differential_pair`s or conflicting with `symmetric`) fails cleanly via
/// `SymmetryError` in `differential_inputs` and `steering_problem`, while
/// `steered_splits` returns empty without panicking. Disjoint pairs both stay.
#[test]
fn ambiguous_counterparts_are_refused_and_disjoint_pairs_both_appear() {
    let make_multi = |intents: Vec<Intent>| Package {
        top: "multi".to_string(),
        modules: vec![Module {
            name: "multi".to_string(),
            kind: module::Kind::MANUFACTURABLE.into(),
            ports: vec![
                make_port("a1", port::Direction::INPUT, port::Role::SIGNAL),
                make_port("b1", port::Direction::INPUT, port::Role::SIGNAL),
                make_port("a2", port::Direction::INPUT, port::Role::SIGNAL),
                make_port("b2", port::Direction::INPUT, port::Role::SIGNAL),
                make_port("out1", port::Direction::OUTPUT, port::Role::SIGNAL),
                make_port("out2", port::Direction::OUTPUT, port::Role::SIGNAL),
                make_port("vss", port::Direction::INOUT, port::Role::GROUND),
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["a1", "b1", "a2", "b2", "out1", "out2", "t1", "t2", "vss"]
                    .into_iter()
                    .map(str::to_string)
                    .collect(),
                devices: vec![
                    mosfet_device("M1", ["out1", "a1", "t1", "vss"], Polarity::NMOS, 1100),
                    mosfet_device("M2", ["out2", "b1", "t1", "vss"], Polarity::NMOS, 1000),
                    mosfet_device("M3", ["out1", "a2", "t2", "vss"], Polarity::NMOS, 1100),
                    mosfet_device("M4", ["out2", "b2", "t2", "vss"], Polarity::NMOS, 1000),
                    // Pairs a1 with b2 on t2 to create an ambiguity when paired with M1/M2.
                    mosfet_device("M5", ["out1", "a1", "t2", "vss"], Polarity::NMOS, 1000),
                ],
                intents,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    // Disjoint pairs both appear in sorted order.
    let disjoint = make_multi(vec![diff_intent("M3", "M4"), diff_intent("M1", "M2")]);
    assert_eq!(
        pairs(differential_inputs(&disjoint).unwrap()),
        vec![
            (
                "a1".to_string(),
                "b1".to_string(),
                vec![("M1".to_string(), "d".to_string())],
                vec![("M2".to_string(), "d".to_string())],
            ),
            (
                "a2".to_string(),
                "b2".to_string(),
                vec![("M3".to_string(), "d".to_string())],
                vec![("M4".to_string(), "d".to_string())],
            ),
        ]
    );

    // Ambiguous explicit pairs: a1 paired with both b1 and b2.
    let ambiguous = make_multi(vec![diff_intent("M1", "M2"), diff_intent("M5", "M4")]);
    assert!(differential_inputs(&ambiguous).is_err());
    let message = problem("steered", &ambiguous, "//t:multi").unwrap_or_default();
    assert!(
        message.contains(
            "//t:multi's schematic's pairs can't say which inputs are a pair: \
             multi: input 'a1' is paired with more than one input ('b1', 'b2')"
        ),
        "{message}"
    );
    assert!(
        steered_splits(&declared("steered"), &ambiguous, &Dict::new())
            .unwrap()
            .is_empty()
    );

    // Mirrored (inn, inp) conflicting with an explicit differential_pair (inp, aux):
    // MA1 (g=inp) and MB1 (g=inn) are mirrored so symmetry::partial keeps inp <-> inn,
    // while MA1 and MA2 (g=aux) share t_aux as an explicit differential_pair.
    let mut conflict = circuit("one_sided");
    let top = conflict.top.clone();
    let module = conflict.modules.iter_mut().find(|m| m.name == top).unwrap();
    module
        .ports
        .push(make_port("aux", port::Direction::INPUT, port::Role::SIGNAL));
    let Some(module::Body::Netlist(netlist)) = &mut module.body else {
        panic!("netlist expected");
    };
    for net in ["aux", "t_aux", "t_bux", "aux_d1", "aux_d2", "bux_d1"] {
        netlist.nets.push(net.to_string());
    }
    netlist.devices.push(mosfet_device(
        "MA1",
        ["aux_d1", "inp", "t_aux", "vss"],
        Polarity::NMOS,
        1000,
    ));
    netlist.devices.push(mosfet_device(
        "MB1",
        ["bux_d1", "inn", "t_bux", "vss"],
        Polarity::NMOS,
        1000,
    ));
    netlist.devices.push(mosfet_device(
        "MA2",
        ["aux_d2", "aux", "t_aux", "vss"],
        Polarity::NMOS,
        1100,
    ));
    netlist.intents.push(Intent {
        kind: Some(intent::Kind::Mirrored(Box::new(MirroredPair {
            a: "MA1".to_string(),
            b: "MB1".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    netlist.intents.push(diff_intent("MA1", "MA2"));
    assert!(differential_inputs(&conflict).is_err());
    let message = problem("steered", &conflict, "//t:pair").unwrap_or_default();
    assert!(
        message.contains("input 'inp' is paired with more than one input ('aux', 'inn')"),
        "{message}"
    );
    assert!(
        steered_splits(&declared("steered"), &conflict, &Dict::new())
            .unwrap()
            .is_empty()
    );
}

/// Overlapping `symmetric(M1, M2)` (sharing M1's source) and
/// `differential_pair(M1, M3)` (sharing M1's drain) on the same `(inp, inn)`
/// assigns M1 both `d` and `s` as drain terminals; `differential_inputs`
/// refuses the conflict cleanly rather than counting M1 twice in
/// `steered_splits`.
#[test]
fn conflicting_drain_terminals_on_one_mosfet_are_refused() {
    let pkg = Package {
        top: "dual_end".to_string(),
        modules: vec![Module {
            name: "dual_end".to_string(),
            kind: module::Kind::MANUFACTURABLE.into(),
            ports: vec![
                make_port("inp", port::Direction::INPUT, port::Role::SIGNAL),
                make_port("inn", port::Direction::INPUT, port::Role::SIGNAL),
                make_port("outp", port::Direction::OUTPUT, port::Role::SIGNAL),
                make_port("outn", port::Direction::OUTPUT, port::Role::SIGNAL),
                make_port("vss", port::Direction::INOUT, port::Role::GROUND),
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["inp", "inn", "outp", "outn", "t", "n_a", "n_b", "vss"]
                    .into_iter()
                    .map(str::to_string)
                    .collect(),
                devices: vec![
                    // M1 and M2 are symmetric, sharing source `t`; their drains are `n_a` / `n_b`.
                    mosfet_device("M1", ["n_a", "inp", "t", "vss"], Polarity::NMOS, 1000),
                    mosfet_device("M2", ["n_b", "inn", "t", "vss"], Polarity::NMOS, 1000),
                    // M3 and M4 are symmetric too so full symmetry holds: M3 shares `n_a` with M1's drain!
                    mosfet_device("M3", ["outp", "inn", "n_a", "vss"], Polarity::NMOS, 1000),
                    mosfet_device("M4", ["outn", "inp", "n_b", "vss"], Polarity::NMOS, 1000),
                ],
                intents: vec![
                    Intent {
                        kind: Some(intent::Kind::Symmetry(Box::new(SymmetryPair {
                            a: "M1".to_string(),
                            b: "M2".to_string(),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                    Intent {
                        kind: Some(intent::Kind::Symmetry(Box::new(SymmetryPair {
                            a: "M3".to_string(),
                            b: "M4".to_string(),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                    // Pairs M1 (sharing its drain `n_a`) with M3 (on `inn`), giving M1 terminal "s".
                    diff_intent("M1", "M3"),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    assert!(differential_inputs(&pkg).is_err());
    let message = problem("steered", &pkg, "//t:dual_end").unwrap_or_default();
    assert!(
        message.contains(
            "dual_end: device 'M1' has conflicting drain terminals ('d', 's') in its \
             differential pairs"
        ),
        "{message}"
    );
    assert!(
        steered_splits(&declared("steered"), &pkg, &Dict::new())
            .unwrap()
            .is_empty()
    );
}

/// When a child exposes its shared tail and drains as ports, a wrapper that
/// ties the tail to a rail or gate, shorts the drains together, or shorts a
/// drain to the tail invalidates the lifted differential pair — including
/// across multiple hierarchy levels — while keeping a genuine tail/drain
/// wiring intact. Also exercises a deep acyclic hierarchy without stack
/// overflow.
#[test]
fn wrapper_topology_changes_invalidate_lifted_pair_and_deep_hierarchy_succeeds() {
    let child = Module {
        name: "exposed_pair".to_string(),
        kind: module::Kind::MANUFACTURABLE.into(),
        ports: vec![
            make_port("inp", port::Direction::INPUT, port::Role::SIGNAL),
            make_port("inn", port::Direction::INPUT, port::Role::SIGNAL),
            make_port("tail", port::Direction::INOUT, port::Role::SIGNAL),
            make_port("outp", port::Direction::OUTPUT, port::Role::SIGNAL),
            make_port("outn", port::Direction::OUTPUT, port::Role::SIGNAL),
            make_port("vss", port::Direction::INOUT, port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["inp", "inn", "tail", "outp", "outn", "vss"]
                .into_iter()
                .map(str::to_string)
                .collect(),
            devices: vec![
                mosfet_device("M1", ["outn", "inp", "tail", "vss"], Polarity::NMOS, 1170),
                mosfet_device("M2", ["outp", "inn", "tail", "vss"], Polarity::NMOS, 1000),
            ],
            intents: vec![diff_intent("M1", "M2")],
            ..Default::default()
        }))),
        ..Default::default()
    };

    let wrap = |name: &str, tail_net: &str, outp_net: &str, outn_net: &str| Package {
        top: name.to_string(),
        modules: vec![
            child.clone(),
            Module {
                name: name.to_string(),
                kind: module::Kind::MANUFACTURABLE.into(),
                ports: vec![
                    make_port("inp", port::Direction::INPUT, port::Role::SIGNAL),
                    make_port("inn", port::Direction::INPUT, port::Role::SIGNAL),
                    make_port("outp", port::Direction::OUTPUT, port::Role::SIGNAL),
                    make_port("outn", port::Direction::OUTPUT, port::Role::SIGNAL),
                    make_port("vss", port::Direction::INOUT, port::Role::GROUND),
                ],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["inp", "inn", "t_int", "n_short", "outp", "outn", "vss"]
                        .into_iter()
                        .map(str::to_string)
                        .collect(),
                    instances: vec![Instance {
                        name: "X1".to_string(),
                        module: "exposed_pair".to_string(),
                        connections: vec![
                            ("inp", "inp"),
                            ("inn", "inn"),
                            ("tail", tail_net),
                            ("outp", outp_net),
                            ("outn", outn_net),
                            ("vss", "vss"),
                        ]
                        .into_iter()
                        .map(|(port, net)| Connection {
                            port: port.to_string(),
                            net: net.to_string(),
                            ..Default::default()
                        })
                        .collect(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    // Valid wrapper with an internal tail net and distinct drains still lifts.
    assert_eq!(
        pairs(differential_inputs(&wrap("valid_tail", "t_int", "outp", "outn")).unwrap()),
        one("inn", "inp", "XX1.M2", "XX1.M1")
    );
    // Tail tied to ground rail, tail tied to a gate, drains shorted (on port or internal net),
    // or a drain shorted to the tail all drop the lifted pair.
    for (label, pkg) in [
        ("tail_to_ground", wrap("tail_gnd", "vss", "outp", "outn")),
        ("tail_to_gate", wrap("tail_gate", "inp", "outp", "outn")),
        (
            "drains_shorted_port",
            wrap("d_port", "t_int", "outp", "outp"),
        ),
        (
            "drains_shorted_int",
            wrap("d_int", "t_int", "n_short", "n_short"),
        ),
        ("drain_to_tail", wrap("d_tail", "t_int", "outp", "t_int")),
    ] {
        assert!(
            differential_inputs(&pkg).unwrap().is_empty(),
            "{label} should not lift"
        );
    }

    // Two-level exposure: mid re-exposes tail as a signal port, grandparent ties it to vss.
    let mid = Module {
        name: "mid".to_string(),
        kind: module::Kind::MANUFACTURABLE.into(),
        ports: vec![
            make_port("inp", port::Direction::INPUT, port::Role::SIGNAL),
            make_port("inn", port::Direction::INPUT, port::Role::SIGNAL),
            make_port("t_mid", port::Direction::INOUT, port::Role::SIGNAL),
            make_port("outp", port::Direction::OUTPUT, port::Role::SIGNAL),
            make_port("outn", port::Direction::OUTPUT, port::Role::SIGNAL),
            make_port("vss", port::Direction::INOUT, port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["inp", "inn", "t_mid", "outp", "outn", "vss"]
                .into_iter()
                .map(str::to_string)
                .collect(),
            instances: vec![Instance {
                name: "X1".to_string(),
                module: "exposed_pair".to_string(),
                connections: vec![
                    ("inp", "inp"),
                    ("inn", "inn"),
                    ("tail", "t_mid"),
                    ("outp", "outp"),
                    ("outn", "outn"),
                    ("vss", "vss"),
                ]
                .into_iter()
                .map(|(port, net)| Connection {
                    port: port.to_string(),
                    net: net.to_string(),
                    ..Default::default()
                })
                .collect(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let grandparent = Package {
        top: "grandparent".to_string(),
        modules: vec![
            child.clone(),
            mid,
            Module {
                name: "grandparent".to_string(),
                kind: module::Kind::MANUFACTURABLE.into(),
                ports: vec![
                    make_port("inp", port::Direction::INPUT, port::Role::SIGNAL),
                    make_port("inn", port::Direction::INPUT, port::Role::SIGNAL),
                    make_port("outp", port::Direction::OUTPUT, port::Role::SIGNAL),
                    make_port("outn", port::Direction::OUTPUT, port::Role::SIGNAL),
                    make_port("vss", port::Direction::INOUT, port::Role::GROUND),
                ],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["inp", "inn", "outp", "outn", "vss"]
                        .into_iter()
                        .map(str::to_string)
                        .collect(),
                    instances: vec![Instance {
                        name: "X0".to_string(),
                        module: "mid".to_string(),
                        connections: vec![
                            ("inp", "inp"),
                            ("inn", "inn"),
                            ("t_mid", "vss"),
                            ("outp", "outp"),
                            ("outn", "outn"),
                            ("vss", "vss"),
                        ]
                        .into_iter()
                        .map(|(port, net)| Connection {
                            port: port.to_string(),
                            net: net.to_string(),
                            ..Default::default()
                        })
                        .collect(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    assert!(differential_inputs(&grandparent).unwrap().is_empty());

    // Deep acyclic hierarchy (256 wrapper levels) lifts iteratively without stack overflow.
    let depth = 256usize;
    let mut modules = vec![child];
    for level in 0..depth {
        let prev = if level == 0 {
            "exposed_pair".to_string()
        } else {
            format!("wrap_{}", level - 1)
        };
        let tail_net = if level + 1 == depth { "t_int" } else { "tail" };
        let mut ports = vec![
            make_port("inp", port::Direction::INPUT, port::Role::SIGNAL),
            make_port("inn", port::Direction::INPUT, port::Role::SIGNAL),
            make_port("outp", port::Direction::OUTPUT, port::Role::SIGNAL),
            make_port("outn", port::Direction::OUTPUT, port::Role::SIGNAL),
            make_port("vss", port::Direction::INOUT, port::Role::GROUND),
        ];
        if level + 1 < depth {
            ports.push(make_port(
                "tail",
                port::Direction::INOUT,
                port::Role::SIGNAL,
            ));
        }
        modules.push(Module {
            name: format!("wrap_{level}"),
            kind: module::Kind::MANUFACTURABLE.into(),
            ports,
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["inp", "inn", tail_net, "outp", "outn", "vss"]
                    .into_iter()
                    .map(str::to_string)
                    .collect(),
                instances: vec![Instance {
                    name: "X".to_string(),
                    module: prev,
                    connections: vec![
                        ("inp", "inp"),
                        ("inn", "inn"),
                        ("tail", tail_net),
                        ("outp", "outp"),
                        ("outn", "outn"),
                        ("vss", "vss"),
                    ]
                    .into_iter()
                    .map(|(port, net)| Connection {
                        port: port.to_string(),
                        net: net.to_string(),
                        ..Default::default()
                    })
                    .collect(),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    let deep = Package {
        top: format!("wrap_{}", depth - 1),
        modules,
        ..Default::default()
    };
    let lifted = differential_inputs(&deep).unwrap();
    assert_eq!(lifted.len(), 1);
    assert_eq!(
        (lifted[0].input.as_str(), lifted[0].image.as_str()),
        ("inn", "inp")
    );
    let prefix = "XX.".repeat(depth);
    assert_eq!(
        lifted[0].on_input,
        vec![(format!("{prefix}M2"), "d".to_string())]
    );
    assert_eq!(
        lifted[0].on_image,
        vec![(format!("{prefix}M1"), "d".to_string())]
    );
}

/// A matched child declaring both `symmetric(part("M1"), part("M2"))` and
/// `differential_pair(part("M1"), part("M2"))` is also dropped when an enclosing wrapper
/// grounds its exposed tail or shorts its drains — `coupled` does not
/// resurrect it, and a sibling valid explicit pair on those inputs succeeds
/// without spurious conflict.
#[test]
fn wrapper_topology_invalidation_applies_to_overlapping_symmetric_child() {
    let child = Module {
        name: "matched_exposed".to_string(),
        kind: module::Kind::MANUFACTURABLE.into(),
        ports: vec![
            make_port("inp", port::Direction::INPUT, port::Role::SIGNAL),
            make_port("inn", port::Direction::INPUT, port::Role::SIGNAL),
            make_port("tail", port::Direction::INOUT, port::Role::SIGNAL),
            make_port("outp", port::Direction::OUTPUT, port::Role::SIGNAL),
            make_port("outn", port::Direction::OUTPUT, port::Role::SIGNAL),
            make_port("vss", port::Direction::INOUT, port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["inp", "inn", "tail", "outp", "outn", "vss"]
                .into_iter()
                .map(str::to_string)
                .collect(),
            devices: vec![
                mosfet_device("M1", ["outn", "inp", "tail", "vss"], Polarity::NMOS, 1000),
                mosfet_device("M2", ["outp", "inn", "tail", "vss"], Polarity::NMOS, 1000),
            ],
            intents: vec![
                Intent {
                    kind: Some(intent::Kind::Symmetry(Box::new(SymmetryPair {
                        a: "M1".to_string(),
                        b: "M2".to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                diff_intent("M1", "M2"),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };

    let wrap = |name: &str, tail_net: &str, outp_net: &str, outn_net: &str| Package {
        top: name.to_string(),
        modules: vec![
            child.clone(),
            Module {
                name: name.to_string(),
                kind: module::Kind::MANUFACTURABLE.into(),
                ports: vec![
                    make_port("inp", port::Direction::INPUT, port::Role::SIGNAL),
                    make_port("inn", port::Direction::INPUT, port::Role::SIGNAL),
                    make_port("outp", port::Direction::OUTPUT, port::Role::SIGNAL),
                    make_port("outn", port::Direction::OUTPUT, port::Role::SIGNAL),
                    make_port("vss", port::Direction::INOUT, port::Role::GROUND),
                ],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["inp", "inn", "t_int", "outp", "outn", "vss"]
                        .into_iter()
                        .map(str::to_string)
                        .collect(),
                    instances: vec![Instance {
                        name: "X1".to_string(),
                        module: "matched_exposed".to_string(),
                        connections: vec![
                            ("inp", "inp"),
                            ("inn", "inn"),
                            ("tail", tail_net),
                            ("outp", outp_net),
                            ("outn", outn_net),
                            ("vss", "vss"),
                        ]
                        .into_iter()
                        .map(|(port, net)| Connection {
                            port: port.to_string(),
                            net: net.to_string(),
                            ..Default::default()
                        })
                        .collect(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    // Valid tail wiring still reports XX1.M2 / XX1.M1 once (deduplicated).
    assert_eq!(
        pairs(differential_inputs(&wrap("valid_sym", "t_int", "outp", "outn")).unwrap()),
        one("inn", "inp", "XX1.M2", "XX1.M1")
    );
    // Grounding the child's tail or shorting its drains drops it from both `coupled` and `explicit_pairs`.
    for (label, pkg) in [
        ("grounded_tail", wrap("sym_gnd", "vss", "outp", "outn")),
        ("shorted_drains", wrap("sym_short", "t_int", "outp", "outp")),
        ("drain_to_tail", wrap("sym_dtail", "t_int", "outp", "t_int")),
    ] {
        assert!(
            differential_inputs(&pkg).unwrap().is_empty(),
            "{label} should not report the invalidated child pair"
        );
    }

    // With mirrored MA1/MB1 on separate tails so symmetry::partial maps
    // inp <-> inn at the parent (actively exercising `coupled`), grounding X1's
    // tail, shorting its drains, or shorting a drain to its tail all drop X1
    // from `coupled` as well as `explicit_pairs`, leaving only the valid
    // explicit pair MA1/MA2 on (inp, aux) with no spurious SymmetryError.
    for (label, tail_net, outp_net, outn_net) in [
        ("grounded_tail", "vss", "outp", "outn"),
        ("shorted_drains", "t_int", "outp", "outp"),
        ("drain_to_tail", "t_int", "outp", "t_int"),
    ] {
        let mut with_other = wrap(
            &format!("sym_{label}_with_aux"),
            tail_net,
            outp_net,
            outn_net,
        );
        let top = with_other.top.clone();
        let module = with_other
            .modules
            .iter_mut()
            .find(|m| m.name == top)
            .unwrap();
        module
            .ports
            .push(make_port("aux", port::Direction::INPUT, port::Role::SIGNAL));
        let Some(module::Body::Netlist(netlist)) = &mut module.body else {
            panic!("netlist expected");
        };
        for net in ["aux", "t_aux", "t_bux", "da1", "da2", "db1"] {
            netlist.nets.push(net.to_string());
        }
        netlist.devices.push(mosfet_device(
            "MA1",
            ["da1", "inp", "t_aux", "vss"],
            Polarity::NMOS,
            1000,
        ));
        netlist.devices.push(mosfet_device(
            "MB1",
            ["db1", "inn", "t_bux", "vss"],
            Polarity::NMOS,
            1000,
        ));
        netlist.devices.push(mosfet_device(
            "MA2",
            ["da2", "aux", "t_aux", "vss"],
            Polarity::NMOS,
            1100,
        ));
        netlist.intents.push(Intent {
            kind: Some(intent::Kind::Mirrored(Box::new(MirroredPair {
                a: "MA1".to_string(),
                b: "MB1".to_string(),
                ..Default::default()
            }))),
            ..Default::default()
        });
        netlist.intents.push(diff_intent("MA1", "MA2"));
        assert_eq!(
            pairs(differential_inputs(&with_other).unwrap()),
            one("aux", "inp", "MA2", "MA1"),
            "{label}"
        );
    }
}
