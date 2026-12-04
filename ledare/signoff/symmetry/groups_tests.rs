// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The groups' comparison and the calibration's lookups held to what
//! mirror.py, mirror_rules.py, intents.py and symmetry_readings.py give of
//! the same inputs, the bytes and words by Python's own (scratch's
//! keys_16h3b.py).

use buffa::Message as _;
use circuit_rust_proto::ledare::{
    Connection, Instance, Intent, Module, Netlist as Circuit, PdkCapacitor, PdkResistor, Polarity,
    Port, SymmetryPair, intent, match_group,
};
use symmetry_readings_rust_proto::ledare::SymmetryReadings;
use symmetry_readings_rust_proto::ledare::symmetry_readings::{
    Card as Message, Item, Netlist, Terminals, item,
};

use super::*;
use crate::calibration::{self, NO_SPEC, UNMEASURED};
use crate::cards::cards;

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn unit() -> Mosfet {
    Mosfet {
        cell: "nfet_03v3".into(),
        device_class: "nmos".into(),
        polarity: Polarity::NMOS.into(),
        finger_width_nm: 1500,
        length_nm: 500,
        fingers: 1,
        multiplier: 1,
        ..Default::default()
    }
}

#[test]
fn a_unit_s_key_is_python_s_deterministic_serialization() {
    assert_eq!(
        unit().encode_to_vec(),
        unhex("2a096e6665745f3033763332046e6d6f73380140dc0b48f40350015801")
    );
    let member = Device {
        name: "R1".into(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: "x".into(),
            b: "y".into(),
            body: "vss".into(),
            cell: "ppolyf_u".into(),
            device_class: "r".into(),
            width_nm: 1000,
            length_nm: 20000,
            multiplier: 4,
            ..Default::default()
        }))),
        ..Default::default()
    };
    assert_eq!(
        unit_of(&member).encode_to_vec(),
        unhex("0a04756e69745a16220870706f6c79665f752a017230e80738a09c014001")
    );
    let capacitor = Device {
        name: "C1".into(),
        kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
            a: "x".into(),
            b: "y".into(),
            cell: "cap_mim_2f0_m4m5_noshield".into(),
            device_class: "c".into(),
            width_nm: 5000,
            length_nm: 5000,
            multiplier: 3,
            ..Default::default()
        }))),
        ..Default::default()
    };
    assert_eq!(
        unit_of(&capacitor).encode_to_vec(),
        unhex(
            "0a04756e697462261a196361705f6d696d5f3266305f6d346d355f6e6f736869656c6422016328882730\
             88273801"
        )
    );
}

#[test]
fn a_unit_s_spread_is_looked_up_as_python_s_dict_looked_it_up() {
    let key = unit().encode_to_vec();
    let operating = OperatingPoint::new(
        Default::default(),
        Default::default(),
        vec![
            (key.clone(), 0.0, 1.0),
            (key.clone(), f64::NAN, 2.0),
            (key, 2e-5, 3.0),
        ],
    );
    // -0.0 equals 0.0, as Python's tuples compared them.
    assert_eq!(operating.unit_sigma(&unit(), -0.0), Ok(1.0));
    assert_eq!(operating.unit_sigma(&unit(), 2e-5), Ok(3.0));
    // NaN equals nothing, and a missing key is Python's KeyError, its
    // words the key's repr.
    assert_eq!(
        operating.unit_sigma(&unit(), f64::NAN).unwrap_err().class,
        "KeyError"
    );
    assert_eq!(
        operating.unit_sigma(&unit(), 1.5e-05).unwrap_err(),
        Raised::new(
            "KeyError",
            "(b'*\\tnfet_03v32\\x04nmos8\\x01@\\xdc\\x0bH\\xf4\\x03P\\x01X\\x01', 1.5e-05)"
        )
    );
    // A passive unit that the calibration lacks.
    let units = calibration::Units::new(Vec::new());
    assert_eq!(
        units.of(&Device {
            name: "unit".into(),
            ..Default::default()
        }),
        Err(Raised::new(
            "ValueError",
            "the calibration has no units of unit"
        ))
    );
}

#[test]
fn the_calibration_is_read_as_symmetry_readings_py_reads_it() {
    assert_eq!(calibration::drops_unchecked(false, None), NO_SPEC);
    assert_eq!(calibration::drops_unchecked(true, None), UNMEASURED);
    assert_eq!(
        calibration::drops_unchecked(true, Some("no DC state")),
        "the block's spec refuses DC states: no DC state"
    );
    let mut readings = SymmetryReadings {
        spec: true,
        calibrated: true,
        has_operating_point: true,
        currents: vec![Terminals {
            device: "M1".into(),
            terminals: vec!["d".into(), "s".into()],
            values: vec![1e-3],
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        calibration::calibrated(&readings).unwrap_err(),
        Raised::new("ValueError", "zip() argument 2 is shorter than argument 1")
    );
    readings.currents[0].values.push(-1e-3);
    let found = calibration::calibrated(&readings).unwrap();
    assert_eq!(found.operating.unwrap().currents["M1"]["s"], -1e-3);
    assert!(found.units.is_some());
    readings.has_operating_point = false;
    assert!(
        calibration::calibrated(&readings)
            .unwrap()
            .operating
            .is_none()
    );
    readings.calibrated = false;
    let found = calibration::calibrated(&readings).unwrap();
    assert!(found.operating.is_none() && found.units.is_none());
    assert_eq!(found.without, UNMEASURED);
}

#[test]
fn names_and_grades_are_python_s() {
    let members: Vec<String> = ["M10", "M9", "Ma2", "M007", "M7", "Mb"]
        .iter()
        .map(|m| m.to_string())
        .collect();
    assert_eq!(group_name(&members), "M007/M7/M9/M10/Ma2/Mb");
    // Its members in that order, as the report gives them
    // (`GroupParasitics.members`).
    assert_eq!(in_order(&members), ["M007", "M7", "M9", "M10", "Ma2", "Mb"]);
    // Long ASCII digit runs have no 4300-digit cap, and non-ASCII digits and
    // superscripts are plain text rather than numbers.
    let long = |name: &str, digits: usize, digit: char| -> String {
        format!("{name}{}", digit.to_string().repeat(digits))
    };
    let zeros = long("M", 4301, '0');
    let ones = long("M", 4301, '1');
    assert_eq!(
        group_name(&[ones.clone(), "M2".into(), zeros.clone()]),
        format!("{zeros}/M2/{ones}")
    );
    assert_eq!(
        group_name(&["M2".into(), "M1\u{b2}2".into()]),
        "M1\u{b2}2/M2"
    );
    assert_eq!(
        group_name(&["M\u{663}".into(), "M2".into(), "M\u{b9}\u{b2}".into()]),
        "M2/M\u{b9}\u{b2}/M\u{663}"
    );
    assert_eq!(group_name(&["M\u{663}".into(), "M9".into()]), "M9/M\u{663}");
    for (properties, grade) in [
        (vec![], "custom"),
        (vec![1, 2, 3, 16, 18], "minimal"),
        (
            vec![1, 2, 3, 16, 18, 4, 5, 6, 7, 8, 14, 15],
            "moderate without same wiring",
        ),
        (
            vec![1, 16],
            "minimal without gate direction, distance and same contact positions",
        ),
        ((1..=18).collect(), "precise"),
        (vec![9], "custom"),
    ] {
        assert_eq!(geometric_grade(&properties), grade, "{properties:?}");
    }
}

fn mosfet_device(name: &str, d: &str, g: &str, s: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.into(),
            g: g.into(),
            s: s.into(),
            b: "vss".into(),
            cell: "nfet".into(),
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn intent(kind: intent::Kind) -> Intent {
    Intent {
        kind: Some(kind),
        ..Default::default()
    }
}

/// A differential pair, M1 and M2 each other's mirror image and a matched
/// group asking for both electrical rules, with an instance X1 of a leaf;
/// and `groups`' members, each a matched group too.
pub(crate) fn pair(groups: &[&[&str]]) -> Package {
    let nets = ["inp", "inn", "outp", "outn", "tail", "vss"];
    let electrical = vec![
        match_group::Electrical::WIRING_DROP_MATCH.into(),
        match_group::Electrical::EQUAL_COUPLING_PER_UNIT.into(),
    ];
    let mut intents = vec![
        intent(intent::Kind::Symmetry(Box::new(SymmetryPair {
            a: "M1".into(),
            b: "M2".into(),
            ..Default::default()
        }))),
        intent(intent::Kind::MirrorParasitics(Box::new(
            circuit_rust_proto::ledare::MirrorParasitics {
                capacitance: true,
                resistance: true,
                ..Default::default()
            },
        ))),
    ];
    for members in groups {
        intents.push(intent(intent::Kind::Match(Box::new(MatchGroup {
            members: members.iter().map(|m| m.to_string()).collect(),
            electrical: electrical.clone(),
            ..Default::default()
        }))));
    }
    Package {
        top: "top".into(),
        modules: vec![
            Module {
                name: "top".into(),
                ports: nets
                    .iter()
                    .map(|n| Port {
                        name: n.to_string(),
                        ..Default::default()
                    })
                    .collect(),
                body: Some(Body::Netlist(Box::new(Circuit {
                    nets: nets.iter().map(|n| n.to_string()).collect(),
                    devices: vec![
                        mosfet_device("M1", "outp", "inp", "tail"),
                        mosfet_device("M2", "outn", "inn", "tail"),
                    ],
                    instances: vec![Instance {
                        name: "X1".into(),
                        module: "leaf".into(),
                        ..Default::default()
                    }],
                    intents,
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Module {
                name: "leaf".into(),
                body: Some(Body::Netlist(Box::default())),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

pub(crate) fn extracted() -> Netlist {
    Netlist {
        body: [
            "XM1 outp.n1 inp tail.n1 vss nfet w=1",
            "XM2 outn.n1 inn tail.n2 vss nfet w=1",
            "C1 outp tail 1f",
            "C2 outn tail 1f",
            "R3 tail tail.n1 5",
            "R4 tail tail.n2 9",
        ]
        .iter()
        .map(|line| Item {
            item: Some(item::Item::Card(Box::new(Message {
                words: line.split(' ').map(String::from).collect(),
                ..Default::default()
            }))),
            ..Default::default()
        })
        .collect(),
        ..Default::default()
    }
}

#[test]
fn a_pair_s_group_is_compared_as_mirror_py_compares_it() {
    let read = extracted();
    let uncalibrated = Calibrated {
        without: NO_SPEC.to_string(),
        ..Default::default()
    };
    let found = compare_groups(
        &cards(&read),
        &pair(&[&["M2", "M1"], &["X1"]]),
        &HashMap::new(),
        &uncalibrated,
    )
    .unwrap();
    assert_eq!(found.len(), 2);
    // The pair's group: its drops unchecked without an operating point,
    // for the reason given; its coupling on the tail, each drain's, left to
    // the pairs, which compare the drains' capacitances to it.
    assert_eq!(
        (found[0].group.as_str(), found[0].level.as_str()),
        ("M1/M2", "custom")
    );
    assert_eq!(found[0].rules.len(), 2);
    assert_eq!(found[0].rules[0], RuleComparison::unchecked(DROPS, NO_SPEC));
    assert_eq!(found[0].rules[1].rule, COUPLING);
    assert_eq!(found[0].rules[1].covered, 1);
    assert!(found[0].rules[1].comparisons.is_empty());
    // A group of an instance isn't compared yet.
    assert_eq!(
        found[1].not_checked,
        "groups of instances aren't compared yet"
    );
    // At an operating point, the drops on the tail: M2's source further
    // along it, 9 ohms against 5, with a milliampere through each, and the
    // limit a tenth of the units' spread.
    let currents: calibration::ByTerminal = [
        (
            "M2".to_string(),
            [("s".to_string(), -1e-3), ("d".to_string(), 1e-3)].into(),
        ),
        (
            "M1".to_string(),
            [("s".to_string(), -1e-3), ("d".to_string(), 1e-3)].into(),
        ),
    ]
    .into();
    let sigma_key = Mosfet {
        cell: "nfet".into(),
        fingers: 1,
        multiplier: 1,
        ..Default::default()
    }
    .encode_to_vec();
    let calibrated = Calibrated {
        operating: Some(OperatingPoint::new(
            currents,
            Default::default(),
            vec![(sigma_key, 1e-3, 2e-3)],
        )),
        without: UNMEASURED.to_string(),
        ..Default::default()
    };
    let found = compare_groups(
        &cards(&read),
        &pair(&[&["M1", "M2"]]),
        &HashMap::new(),
        &calibrated,
    )
    .unwrap();
    let drops = &found[0].rules[0];
    assert_eq!((drops.finger_current, drops.unit_sigma), (1e-3, 2e-3));
    assert_eq!(drops.comparisons.len(), 1);
    let c = &drops.comparisons[0];
    assert_eq!(
        (c.net.as_str(), c.member.as_str(), c.other.as_str(), c.unit),
        ("tail", "M1", "M2", "V")
    );
    // 1 mA out of the tail at each source, the tail's pin its reference:
    // M1's 5 mV below it, M2's 9 mV.
    assert!(
        (c.value - 5e-3).abs() < 1e-12 && (c.other_value - 9e-3).abs() < 1e-12,
        "{c:?}"
    );
    assert!((c.limit - 0.1 * 2e-3).abs() < 1e-15);
    assert!(c.short());
    assert_eq!(drops.worst(), Some(c));
    // The members' current is all that its spread is looked up by: another
    // current has none, Python's KeyError.
    let mut off = calibrated.clone();
    if let Some(operating) = &mut off.operating {
        operating
            .currents
            .get_mut("M1")
            .unwrap()
            .insert("d".into(), 3e-3);
    }
    let refused = compare_groups(
        &cards(&read),
        &pair(&[&["M1", "M2"]]),
        &HashMap::new(),
        &off,
    )
    .unwrap_err();
    assert_eq!(refused.class, "KeyError");
}

#[test]
fn sums_and_square_roots_are_python_s() {
    // Python 3.12's `sum`, compensated, not left to right, which gives
    // 1e-05 of the first.
    assert_eq!(builtin_sum([1e-6; 10]), 9.999999999999999e-06);
    assert_eq!(builtin_sum([0.1, 0.2, 0.3]), 0.6);
    assert_eq!(builtin_sum([1e100, 1.0, -1e100]), 1.0);
    assert_eq!(builtin_sum([1e308, 1e308, -1e308]), f64::INFINITY);
    assert_eq!(builtin_sum([-0.0]).to_bits(), 0.0f64.to_bits());
    assert_eq!(builtin_sum([]), 0.0);
    // `math.sqrt`: a negative refused, -0.0 and NaN as they are.
    for x in [-0.25, f64::NEG_INFINITY] {
        assert_eq!(sqrt(x), Err(Raised::new("ValueError", "math domain error")));
    }
    assert_eq!(sqrt(-0.0).unwrap().to_bits(), (-0.0f64).to_bits());
    assert!(sqrt(f64::NAN).unwrap().is_nan());
}

#[test]
fn a_member_s_mean_on_a_net_is_numpy_s() {
    // Sixteen terminals, whose pairwise sum in eight lanes keeps what a sum
    // left to right rounds away.
    let on_net: Vec<OnNet> = (0..16)
        .map(|k| OnNet {
            name: "M1".to_string(),
            label: "s",
            members: vec![("M1".to_string(), "s")],
            node: format!("n{k}"),
        })
        .collect();
    let at: HashMap<String, f64> = (0..16)
        .map(|k| (format!("n{k}"), if k == 0 { 1.0 } else { 1e-16 }))
        .collect();
    let found = mean_of(&on_net, &at, "tail", "M1", "s").unwrap();
    assert_eq!(found, (1.0 + 7.0 * f64::EPSILON) / 16.0);
    assert_ne!(found, 1.0 / 16.0);
}

/// A matched group of `members`, each a MOSFET of its name, fingers and
/// multiplier, its drain its own, its gate on g and its source on the tail,
/// asking for the same drops; and its extracted netlist, a card each.
pub(crate) fn group(members: &[(&str, i32, i32)]) -> (Package, Netlist) {
    let mut devices = Vec::new();
    let mut nets = vec!["g".to_string(), "tail".to_string(), "vss".to_string()];
    for &(name, fingers, multiplier) in members {
        let mut device = mosfet_device(name, &format!("d{name}"), "g", "tail");
        if let Some(device::Kind::Mosfet(m)) = &mut device.kind {
            m.fingers = fingers;
            m.multiplier = multiplier;
        }
        devices.push(device);
        nets.push(format!("d{name}"));
    }
    let package = Package {
        top: "top".into(),
        modules: vec![Module {
            name: "top".into(),
            ports: ["g", "tail", "vss"]
                .iter()
                .map(|n| Port {
                    name: n.to_string(),
                    ..Default::default()
                })
                .collect(),
            body: Some(Body::Netlist(Box::new(Circuit {
                nets,
                devices,
                intents: vec![intent(intent::Kind::Match(Box::new(MatchGroup {
                    members: members.iter().map(|m| m.0.to_string()).collect(),
                    electrical: vec![match_group::Electrical::WIRING_DROP_MATCH.into()],
                    ..Default::default()
                })))],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let netlist = Netlist {
        body: members
            .iter()
            .map(|&(name, _, _)| Item {
                item: Some(item::Item::Card(Box::new(Message {
                    words: format!("X{name} d{name} g tail vss nfet w=1")
                        .split(' ')
                        .map(String::from)
                        .collect(),
                    ..Default::default()
                }))),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    (package, netlist)
}

/// A calibration of each member's drain current, `amperes`, and of the unit's
/// spread at the current per finger `per_finger`, where given.
fn calibrated_at(members: &[&str], amperes: f64, per_finger: Option<f64>) -> Calibrated {
    let currents: calibration::ByTerminal = members
        .iter()
        .map(|m| (m.to_string(), [("d".to_string(), amperes)].into()))
        .collect();
    let key = Mosfet {
        cell: "nfet".into(),
        fingers: 1,
        multiplier: 1,
        ..Default::default()
    }
    .encode_to_vec();
    Calibrated {
        operating: Some(OperatingPoint::new(
            currents,
            Default::default(),
            per_finger.map(|at| (key, at, 2e-3)).into_iter().collect(),
        )),
        without: UNMEASURED.to_string(),
        ..Default::default()
    }
}

/// The drops of `members`, as `group` and `calibrated_at` give them.
fn drops_of(
    members: &[(&str, i32, i32)],
    amperes: f64,
    per_finger: Option<f64>,
) -> Result<RuleComparison, Raised> {
    let (package, netlist) = group(members);
    let names: Vec<&str> = members.iter().map(|m| m.0).collect();
    let found = compare_groups(
        &cards(&netlist),
        &package,
        &HashMap::new(),
        &calibrated_at(&names, amperes, per_finger),
    )?;
    Ok(found[0].rules[0].clone())
}

#[test]
fn a_group_s_current_per_finger_is_python_s() {
    // Ten members of a microampere: Python's sum, 9.999999999999999e-06,
    // gives 1e-06 a finger, which the calibration was keyed by; a sum left
    // to right gave 1.0000000000000002e-06, which it lacks.
    let names: Vec<String> = (0..10).map(|k| format!("M{k}")).collect();
    let members: Vec<(&str, i32, i32)> = names.iter().map(|n| (n.as_str(), 1, 1)).collect();
    let drops = drops_of(&members, 1e-6, Some(1e-6)).unwrap();
    assert_eq!(drops.finger_current, 1e-6);
    assert_eq!(drops.comparisons.len(), 2 * 45, "on g and the tail");
    // Fingers and multipliers of 2^31 - 1: their total passes 64 bits, as
    // Python's ints sum it, and converts to the nearest float.
    let most = i32::MAX;
    let total = 3 * i128::from(most) * i128::from(most);
    let per_finger = 3e14 / total as f64;
    let wide = [("M1", most, most), ("M2", most, most), ("M3", most, most)];
    let drops = drops_of(&wide, 1e14, Some(per_finger)).unwrap();
    assert_eq!(drops.finger_current, per_finger);
    // Off: below a nanoampere a finger, refused before the spread is looked
    // up, which the calibration lacks.
    let drops = drops_of(&[("M1", 1, 1), ("M2", 1, 1)], 1e-12, None).unwrap();
    assert!(drops.not_checked.ends_with("they are off"), "{drops:?}");
    // A negative multiplier's units: Python's math.sqrt refuses the spread.
    assert_eq!(
        drops_of(&[("M1", 1, -1), ("M2", 1, 2)], 1e-5, Some(2e-5)).unwrap_err(),
        Raised::new("ValueError", "math domain error")
    );
}

/// A comparison `apart` apart, of a limit `limit`, between "a" and "b".
fn apart(apart: f64, limit: f64) -> MemberComparison {
    MemberComparison {
        net: "n".into(),
        member: "a".into(),
        value: apart,
        other: "b".into(),
        other_value: 0.0,
        limit,
        unit: "V",
    }
}

#[test]
fn the_worst_is_the_first_of_those_tied_with_the_most() {
    let rule = |comparisons: Vec<MemberComparison>| RuleComparison {
        comparisons,
        ..RuleComparison::of(DROPS)
    };
    // Within TIES of the most, by a solver's last bits: the first.
    let first = apart(0.32584, 1.0);
    let tied = rule(vec![first.clone(), apart(0.32584 * (1.0 + 1e-9), 1.0)]);
    assert_eq!(tied.worst(), Some(&first));
    // Apart by more: the most.
    let most = apart(0.33, 1.0);
    let apart_rule = rule(vec![first.clone(), most.clone()]);
    assert_eq!(apart_rule.worst(), Some(&most));
    // Tied, but of another verdict: the most's, over its limit.
    let over = apart(1.0 + 1e-9, 1.0);
    let within = apart(1.0, 1.0);
    assert!(over.short() && !within.short());
    assert_eq!(rule(vec![within, over.clone()]).worst(), Some(&over));
    // Of a NaN, which ties with nothing, Python's `max`: the first.
    let nan = MemberComparison {
        member: "nan".into(),
        ..apart(f64::NAN, 1.0)
    };
    assert_eq!(
        rule(vec![nan, first]).worst().map(|c| c.member.as_str()),
        Some("nan")
    );
    assert_eq!(rule(Vec::new()).worst(), None);
}

/// A passive's share of its drop, of potentials and a drop that finite
/// readings overflowed to infinities, is x86's NaN on every CPU, where
/// arm64's has the sign bit clear (commit 6873e8e68); of a NaN potential, that
/// NaN; and else the quotient.
#[test]
fn a_share_of_infinities_is_x86s_nan() {
    let inf = f64::INFINITY;
    assert_eq!(share(inf, inf, 1.0).to_bits(), signoff_numpy::X86_INVALID);
    assert_eq!(share(inf, 0.0, inf).to_bits(), signoff_numpy::X86_INVALID);
    let nan = f64::from_bits(0x7ff8_0000_0000_0123);
    assert_eq!(share(nan, inf, inf).to_bits(), 0x7ff8_0000_0000_0123);
    assert_eq!(share(3.0, 1.0, 4.0), 0.5);
}

fn netlist_of(lines: &[&str]) -> Netlist {
    Netlist {
        body: lines
            .iter()
            .map(|line| Item {
                item: Some(item::Item::Card(Box::new(Message {
                    words: line.split(' ').map(String::from).collect(),
                    ..Default::default()
                }))),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

fn resistor_device(name: &str, a: &str, b: &str, body: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: a.into(),
            b: b.into(),
            body: body.into(),
            cell: "rcell".into(),
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn capacitor_device(name: &str, a: &str, b: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
            a: a.into(),
            b: b.into(),
            cell: "ccell".into(),
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// Builds a package with matched pair M1/M2 sharing `tail` (optionally a port)
/// plus extra top-level devices, instances, and modules, and returns its drops
/// comparison on `tail` for the given extracted netlist and currents.
fn tail_drops(
    tail_is_port: bool,
    extra_devices: Vec<Device>,
    instances: Vec<Instance>,
    extra_modules: Vec<Module>,
    lines: &[&str],
    extra_currents: &[(&str, &[(&str, f64)])],
) -> MemberComparison {
    let nets = ["inp", "inn", "outp", "outn", "tail", "vss"];
    let ports: Vec<Port> = nets
        .iter()
        .filter(|&&n| tail_is_port || n != "tail")
        .map(|n| Port {
            name: n.to_string(),
            ..Default::default()
        })
        .collect();
    let mut devices = vec![
        mosfet_device("M1", "outp", "inp", "tail"),
        mosfet_device("M2", "outn", "inn", "tail"),
    ];
    devices.extend(extra_devices);
    let mut modules = vec![Module {
        name: "top".into(),
        ports,
        body: Some(Body::Netlist(Box::new(Circuit {
            nets: nets.iter().map(|n| n.to_string()).collect(),
            devices,
            instances,
            intents: vec![intent(intent::Kind::Match(Box::new(MatchGroup {
                members: vec!["M1".into(), "M2".into()],
                electrical: vec![match_group::Electrical::WIRING_DROP_MATCH.into()],
                ..Default::default()
            })))],
            ..Default::default()
        }))),
        ..Default::default()
    }];
    modules.extend(extra_modules);
    let package = Package {
        top: "top".into(),
        modules,
        ..Default::default()
    };
    let mut currents: calibration::ByTerminal = [
        (
            "M1".to_string(),
            [("d".to_string(), 1e-3), ("s".to_string(), -1e-3)].into(),
        ),
        (
            "M2".to_string(),
            [("d".to_string(), 1e-3), ("s".to_string(), -1e-3)].into(),
        ),
    ]
    .into();
    for &(device, terminals) in extra_currents {
        currents.insert(
            device.to_string(),
            terminals.iter().map(|&(t, v)| (t.to_string(), v)).collect(),
        );
    }
    let sigma_key = Mosfet {
        cell: "nfet".into(),
        fingers: 1,
        multiplier: 1,
        ..Default::default()
    }
    .encode_to_vec();
    let calibrated = Calibrated {
        operating: Some(OperatingPoint::new(
            currents,
            Default::default(),
            vec![(sigma_key, 1e-3, 2e-3)],
        )),
        without: UNMEASURED.to_string(),
        ..Default::default()
    };
    let read = netlist_of(lines);
    let found = compare_groups(&cards(&read), &package, &HashMap::new(), &calibrated).unwrap();
    found[0].rules[0].comparisons[0].clone()
}

#[test]
fn swapped_end_parallel_resistors_add_currents_on_pinned_and_unpinned_nets() {
    // Pinned net with equal swapped-end parallel resistors: R1 (a=tail, b=vss)
    // and R2 (a=vss, b=tail) each sink 1 mA from tail, matching M1 and M2's
    // 1 mA each; split across two extracted copies in opposite pin orders.
    let equal = tail_drops(
        true,
        vec![
            resistor_device("R1", "tail", "vss", "vss"),
            resistor_device("R2", "vss", "tail", "vss"),
        ],
        Vec::new(),
        Vec::new(),
        &[
            "XM1 outp inp tail.m1 vss nfet w=1",
            "XM2 outn inn tail.m2 vss nfet w=1",
            "XR1 tail.m1 vss vss rcell",
            "XR2 vss tail.m2 vss rcell",
            "R_m1 tail tail.m1 5",
            "R_m2 tail tail.m2 10",
        ],
        &[
            ("R1", &[("a", 1e-3), ("b", -1e-3)]),
            ("R2", &[("a", -1e-3), ("b", 1e-3)]),
        ],
    );
    // Each branch injects +1 mA (MOSFET) - 1 mA (half of 2 mA) = 0 A.
    assert!(
        equal.value.abs() < 1e-12 && equal.other_value.abs() < 1e-12,
        "{equal:?}"
    );

    // Unequal swapped-end parallel resistors (3 mA + 1 mA = 4 mA total, 2 mA
    // per copy -> net -1 mA on each branch, -5 mV on M1 and -10 mV on M2).
    let unequal = tail_drops(
        true,
        vec![
            resistor_device("R1", "tail", "vss", "vss"),
            resistor_device("R2", "vss", "tail", "vss"),
        ],
        Vec::new(),
        Vec::new(),
        &[
            "XM1 outp inp tail.m1 vss nfet w=1",
            "XM2 outn inn tail.m2 vss nfet w=1",
            "XR1 tail.m1 vss vss rcell",
            "XR2 vss tail.m2 vss rcell",
            "R_m1 tail tail.m1 5",
            "R_m2 tail tail.m2 10",
        ],
        &[
            ("R1", &[("a", 3e-3), ("b", -3e-3)]),
            ("R2", &[("a", -1e-3), ("b", 1e-3)]),
        ],
    );
    assert!(
        (unequal.value - (-5e-3)).abs() < 1e-12 && (unequal.other_value - (-10e-3)).abs() < 1e-12,
        "{unequal:?}"
    );

    // Unpinned internal net: M1 (+1 mA) and M2 (+1 mA) feed tail.r1 through
    // 5 ohm and 9 ohm branches, while R1+R2 sinks 2 mA at tail.r1 so KCL holds.
    // With reference at tail.m1 (0 V), V(tail.r1) = -5 mV and V(tail.m2) = +4 mV.
    let unpinned = tail_drops(
        false,
        vec![
            resistor_device("R1", "tail", "vss", "vss"),
            resistor_device("R2", "vss", "tail", "vss"),
        ],
        Vec::new(),
        Vec::new(),
        &[
            "XM1 outp inp tail.m1 vss nfet w=1",
            "XM2 outn inn tail.m2 vss nfet w=1",
            "XR1 tail.r1 vss vss rcell",
            "XR2 vss tail.r1 vss rcell",
            "R_a tail.m1 tail.r1 5",
            "R_b tail.m2 tail.r1 9",
        ],
        &[
            ("R1", &[("a", 1e-3), ("b", -1e-3)]),
            ("R2", &[("a", -1e-3), ("b", 1e-3)]),
        ],
    );
    assert!(
        unpinned.value.abs() < 1e-12 && (unpinned.other_value - 4e-3).abs() < 1e-12,
        "{unpinned:?}"
    );
}

#[test]
fn swapped_ds_parallel_mosfets_including_diode_connected_add_currents() {
    let mut m3 = mosfet_device("M3", "tail", "tail", "vss");
    let mut m4 = mosfet_device("M4", "vss", "tail", "tail");
    for d in [&mut m3, &mut m4] {
        if let Some(device::Kind::Mosfet(m)) = &mut d.kind {
            m.cell = "nfet_bias".into();
        }
    }
    let found = tail_drops(
        true,
        vec![m3, m4],
        Vec::new(),
        Vec::new(),
        &[
            "XM1 outp inp tail.m1 vss nfet w=1",
            "XM2 outn inn tail.m2 vss nfet w=1",
            "XM34 tail.r1 tail.g1 vss vss nfet_bias w=1",
            "R_1 tail tail.m1 10",
            "R_2 tail.m1 tail.r1 1",
            "R_3 tail tail.m2 10",
            "R_4 tail tail.g1 1",
        ],
        &[
            ("M3", &[("d", 1e-3), ("g", 0.0), ("s", -1e-3)]),
            ("M4", &[("d", -1e-3), ("g", 0.0), ("s", 1e-3)]),
        ],
    );
    // M3.d (+1 mA) and M4.s (+1 mA) draw 2 mA through R_1 alongside M1.s (-1 mA),
    // leaving -1 mA through R_1 -> -10 mV at tail.m1 vs +10 mV at tail.m2.
    assert!(
        (found.value - (-10e-3)).abs() < 1e-12 && (found.other_value - 10e-3).abs() < 1e-12,
        "{found:?}"
    );
}

#[test]
fn cross_instance_swapped_parallel_resistors_add_currents() {
    let child = Module {
        name: "leg".into(),
        ports: vec![
            Port {
                name: "p".into(),
                ..Default::default()
            },
            Port {
                name: "q".into(),
                ..Default::default()
            },
            Port {
                name: "sub".into(),
                ..Default::default()
            },
        ],
        body: Some(Body::Netlist(Box::new(Circuit {
            nets: vec!["p".into(), "q".into(), "sub".into()],
            devices: vec![resistor_device("R1", "p", "q", "sub")],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let inst = |name: &str, p: &str, q: &str| Instance {
        name: name.into(),
        module: "leg".into(),
        connections: vec![
            Connection {
                port: "p".into(),
                net: p.into(),
                ..Default::default()
            },
            Connection {
                port: "q".into(),
                net: q.into(),
                ..Default::default()
            },
            Connection {
                port: "sub".into(),
                net: "vss".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let found = tail_drops(
        true,
        Vec::new(),
        vec![inst("X1", "tail", "vss"), inst("X2", "vss", "tail")],
        vec![child],
        &[
            "XM1 outp inp tail.m1 vss nfet w=1",
            "XM2 outn inn tail.m2 vss nfet w=1",
            "XR tail.m1 vss vss rcell",
            "R_1 tail tail.m1 10",
            "R_2 tail tail.m2 10",
        ],
        &[
            ("XX1.R1", &[("a", 1e-3), ("b", -1e-3)]),
            ("XX2.R1", &[("a", -1e-3), ("b", 1e-3)]),
        ],
    );
    // XX1.R1.a (+1 mA) + XX2.R1.b (+1 mA) = 2 mA drawn at tail.m1 alongside
    // M1.s (-1 mA) -> -10 mV at tail.m1 vs +10 mV at tail.m2.
    assert!(
        (found.value - (-10e-3)).abs() < 1e-12 && (found.other_value - 10e-3).abs() < 1e-12,
        "{found:?}"
    );
}

#[test]
fn back_to_back_parallel_capacitors_with_dc_leakage_add_currents() {
    let found = tail_drops(
        true,
        vec![
            capacitor_device("C1", "tail", "vss"),
            capacitor_device("C2", "vss", "tail"),
        ],
        Vec::new(),
        Vec::new(),
        &[
            "XM1 outp inp tail.m1 vss nfet w=1",
            "XM2 outn inn tail.m2 vss nfet w=1",
            "XC tail.m1 vss ccell",
            "R_1 tail tail.m1 10",
            "R_2 tail tail.m2 10",
        ],
        &[
            ("C1", &[("a", 1e-3), ("b", -1e-3)]),
            ("C2", &[("a", -1e-3), ("b", 1e-3)]),
        ],
    );
    // C1.a (+1 mA) + C2.b (+1 mA) = 2 mA leakage drawn at tail.m1 alongside
    // M1.s (-1 mA) -> -10 mV at tail.m1 vs +10 mV at tail.m2.
    assert!(
        (found.value - (-10e-3)).abs() < 1e-12 && (found.other_value - 10e-3).abs() < 1e-12,
        "{found:?}"
    );
}
