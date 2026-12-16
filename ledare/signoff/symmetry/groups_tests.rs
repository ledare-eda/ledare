// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The groups' comparison and the calibration's lookups held to what
//! mirror.py, mirror_rules.py, intents.py and symmetry_readings.py give of
//! the same inputs, the bytes and words by Python's own (scratch's
//! keys_16h3b.py).

use buffa::{Message as _, MessageField};
use circuit_rust_proto::ledare::{
    Connection, Instance, Intent, Module, Netlist as Circuit, PdkCapacitor, PdkDiode, PdkResistor,
    Polarity, Port, SymmetryPair, intent, match_group,
};
use pdk_rust_proto::ledare::{
    CapacitorClass, DeviceClass, DiodeClass, DiodeSpice, MosfetCell, ResistorClass, SpiceGeometry,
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
    assert_eq!(group_name(&members), "M007+M7+M9+M10+Ma2+Mb");
    // Its members in that order, as the report gives them
    // (`GroupParasitics.members`).
    assert_eq!(in_order(&members), ["M007", "M7", "M9", "M10", "Ma2", "Mb"]);
    // Names that number alike in the order of their bytes, whatever the
    // order that they come in.
    let tied: Vec<String> = ["M7", "M007"].iter().map(|m| m.to_string()).collect();
    assert_eq!(group_name(&tied), "M007+M7");
    // Long ASCII digit runs have no 4300-digit cap, and non-ASCII digits and
    // superscripts are plain text rather than numbers.
    let long = |name: &str, digits: usize, digit: char| -> String {
        format!("{name}{}", digit.to_string().repeat(digits))
    };
    let zeros = long("M", 4301, '0');
    let ones = long("M", 4301, '1');
    assert_eq!(
        group_name(&[ones.clone(), "M2".into(), zeros.clone()]),
        format!("{zeros}+M2+{ones}")
    );
    assert_eq!(
        group_name(&["M2".into(), "M1\u{b2}2".into()]),
        "M1\u{b2}2+M2"
    );
    assert_eq!(
        group_name(&["M\u{663}".into(), "M2".into(), "M\u{b9}\u{b2}".into()]),
        "M2+M\u{b9}\u{b2}+M\u{663}"
    );
    assert_eq!(group_name(&["M\u{663}".into(), "M9".into()]), "M9+M\u{663}");
    for (properties, grade) in [
        (vec![], "custom"),
        (vec![1, 2, 3, 16, 18], "minimal"),
        (
            vec![1, 2, 3, 16, 18, 4, 5, 6, 7, 8, 14, 15],
            "moderate without equal wiring",
        ),
        (
            vec![1, 16],
            "minimal without gate direction, proximity and same contact positions",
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
        &Pdk::default(),
        &Sizes::new(),
        &uncalibrated,
    )
    .unwrap();
    assert_eq!(found.len(), 2);
    // The pair's group: its drops unchecked without an operating point,
    // for the reason given; its coupling on the tail, each drain's, left to
    // the pairs, which compare the drains' capacitances to it.
    assert_eq!(
        (found[0].group.as_str(), found[0].level.as_str()),
        ("M1+M2", "custom")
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
        &Pdk::default(),
        &Sizes::new(),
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
        &Pdk::default(),
        &Sizes::new(),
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
            allocation: Ok(TerminalAllocation {
                members: vec![("M1".to_string(), "s")],
                copies: 1,
            }),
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
        &Pdk::default(),
        &Sizes::new(),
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

/// The width and the length of the synthetic `rcell` and `ccell` passives,
/// which their schematic devices and their extracted cards share
/// (`synthetic_sizes`).
const SYNTHETIC_NM: i64 = 1000;

/// The sizes that the extraction's typed result gives the synthetic passives
/// of `read`, each `rcell` and `ccell` card's: `SYNTHETIC_NM` by
/// `SYNTHETIC_NM`.
fn synthetic_sizes(read: &Netlist) -> Sizes {
    (cards(read).iter())
        .filter_map(|card| {
            let words = net_names::Card::words(card);
            let cell = words.iter().rev().find(|word| !word.contains('='))?;
            matches!(cell.as_str(), "rcell" | "ccell")
                .then(|| (words[0].clone(), (SYNTHETIC_NM, SYNTHETIC_NM)))
        })
        .collect()
}

fn resistor_device(name: &str, a: &str, b: &str, body: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: a.into(),
            b: b.into(),
            body: body.into(),
            cell: "rcell".into(),
            width_nm: SYNTHETIC_NM,
            length_nm: SYNTHETIC_NM,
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
            width_nm: SYNTHETIC_NM,
            length_nm: SYNTHETIC_NM,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The group of `members`, of the capacitors `devices` in the top module,
/// which asks for the same coupling, compared against `lines`, the extracted
/// netlist, without an operating point.
fn capacitor_group(devices: Vec<Device>, members: &[&str], lines: &[&str]) -> GroupComparison {
    let package = Package {
        top: "top".into(),
        modules: vec![Module {
            name: "top".into(),
            body: Some(Body::Netlist(Box::new(Circuit {
                nets: ["top", "b6", "b7", "b8"].map(String::from).to_vec(),
                devices,
                intents: vec![intent(intent::Kind::Match(Box::new(MatchGroup {
                    members: members.iter().map(|m| m.to_string()).collect(),
                    electrical: vec![match_group::Electrical::EQUAL_COUPLING_PER_UNIT.into()],
                    ..Default::default()
                })))],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let read = netlist_of(lines);
    let uncalibrated = Calibrated {
        without: NO_SPEC.to_string(),
        ..Default::default()
    };
    let mut found = compare_groups(
        &cards(&read),
        &package,
        &Pdk::default(),
        &synthetic_sizes(&read),
        &uncalibrated,
    )
    .unwrap();
    assert_eq!(found.len(), 1);
    found.remove(0)
}

/// A group of capacitors whose extracted cards can't be told apart is left
/// uncompared, with why and no rule, which the symmetry test then requires
/// the block to list alone: a bit split into two members in parallel on its
/// nets, C7_0 and C7_2 beside C6; and a pair one of whose members is in
/// parallel with a capacitor outside the group, C1 with C3.
#[test]
fn capacitors_in_parallel_leave_their_group_uncompared() {
    let split = capacitor_group(
        vec![
            capacitor_device("C6", "top", "b6"),
            capacitor_device("C7_0", "top", "b7"),
            capacitor_device("C7_2", "top", "b7"),
        ],
        &["C7_2", "C6", "C7_0"],
        &["XC6 top b6 ccell", "XC7a top b7 ccell", "XC7b top b7 ccell"],
    );
    assert_eq!(
        (
            split.group.as_str(),
            split.members.clone(),
            split.not_checked.as_str()
        ),
        (
            "C6+C7_0+C7_2",
            vec!["C6".to_string(), "C7_0".into(), "C7_2".into()],
            "C7_0 and C7_2 are in parallel, on the same nets, which the extracted netlist can't \
             tell apart"
        )
    );
    assert!(split.rules.is_empty());
    let outside = capacitor_group(
        vec![
            capacitor_device("C1", "top", "b6"),
            capacitor_device("C2", "top", "b7"),
            capacitor_device("C3", "top", "b6"),
        ],
        &["C1", "C2"],
        &["XC1 top b6 ccell", "XC2 top b7 ccell", "XC3 top b6 ccell"],
    );
    assert_eq!(
        (outside.group.as_str(), outside.not_checked.as_str()),
        (
            "C1+C2",
            "C1 and C3 are in parallel, on the same nets, which the extracted netlist can't \
             tell apart"
        )
    );
    assert!(outside.rules.is_empty());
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
    let found = compare_groups(
        &cards(&read),
        &package,
        &Pdk::default(),
        &synthetic_sizes(&read),
        &calibrated,
    )
    .unwrap();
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
            "XR1 tail.m1 vss vss rcell",
            "XR2 tail.m1 vss vss rcell",
            "R_1 tail tail.m1 10",
            "R_2 tail tail.m2 10",
        ],
        &[
            ("XX1.R1", &[("a", 1e-3), ("b", -1e-3)]),
            ("XX2.R1", &[("a", -1e-3), ("b", 1e-3)]),
        ],
    );
    // XX1.R1.a (+1 mA) + XX2.R1.b (+1 mA) = 2 mA drawn at tail.m1, each card
    // of the two, which their sizes can't tell apart, a half of it,
    // alongside M1.s (-1 mA) -> -10 mV at tail.m1 vs +10 mV at tail.m2.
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
            "XC1 tail.m1 vss ccell",
            "XC2 vss tail.m1 ccell",
            "R_1 tail tail.m1 10",
            "R_2 tail tail.m2 10",
        ],
        &[
            ("C1", &[("a", 1e-3), ("b", -1e-3)]),
            ("C2", &[("a", -1e-3), ("b", 1e-3)]),
        ],
    );
    // C1.a (+1 mA) on XC1 + C2.b (+1 mA) on XC2, each card by its plates'
    // order, = 2 mA leakage drawn at tail.m1 alongside M1.s (-1 mA) -> -10
    // mV at tail.m1 vs +10 mV at tail.m2.
    assert!(
        (found.value - (-10e-3)).abs() < 1e-12 && (found.other_value - 10e-3).abs() < 1e-12,
        "{found:?}"
    );
}

/// A test PDK: its descriptor and its netlists' unit of length, in metres,
/// which the extracted cards state the passives' sizes in; it derefs to the
/// descriptor.
struct TestPdk {
    descriptor: Pdk,
    length_unit_m: f64,
}

/// The sizes that the extraction's typed result gives the passives of
/// `read`, the readings' netlist, on `pdk`, by their cards' names: each PDK
/// resistor's and capacitor's width and length parameters, as its class
/// names them (a fixed width its class's), in `pdk`'s unit of length, in
/// whole nanometres, rounded half to even, as the extraction measures them
/// (ledare/toolbox/extraction/sizes.rs, which these tests stand in for).
fn sizes_of(pdk: &TestPdk, read: &Netlist) -> Sizes {
    let mut geometry: HashMap<&str, (String, String, i64)> = HashMap::new();
    for r in &pdk.resistor_classes {
        let spice = r.spice.as_option().cloned().unwrap_or_default();
        geometry.insert(
            &r.cell,
            (
                spice.width.to_lowercase(),
                spice.length.to_lowercase(),
                r.fixed_width_nm,
            ),
        );
    }
    for c in &pdk.capacitor_classes {
        let spice = c.spice.as_option().cloned().unwrap_or_default();
        let found = (spice.width.to_lowercase(), spice.length.to_lowercase(), 0);
        geometry.insert(&c.cell, found.clone());
        geometry.insert(&c.extracted_cell, found);
    }
    let nm = |value: &str| -> Option<i64> {
        let read = net_names::number(value, 0).ok()? * pdk.length_unit_m * 1e9;
        let rounded = read.round_ties_even();
        (rounded >= 1.0).then_some(rounded as i64)
    };
    let mut found = Sizes::new();
    for card in cards(read) {
        let words = net_names::Card::words(&card);
        let parameters: HashMap<String, &str> = (words.iter())
            .filter_map(|word| word.split_once('='))
            .map(|(name, value)| (name.to_lowercase(), value))
            .collect();
        let Some(cell) = words.iter().rev().find(|word| !word.contains('=')) else {
            continue;
        };
        let Some((width, length, fixed)) = geometry.get(cell.as_str()) else {
            continue;
        };
        let width_nm = if width.is_empty() {
            (*fixed > 0).then_some(*fixed)
        } else {
            parameters.get(width).and_then(|value| nm(value))
        };
        let length_nm = parameters.get(length).and_then(|value| nm(value));
        if let (Some(width_nm), Some(length_nm)) = (width_nm, length_nm) {
            found.insert(words[0].clone(), (width_nm, length_nm));
        }
    }
    found
}

impl std::ops::Deref for TestPdk {
    type Target = Pdk;

    fn deref(&self) -> &Pdk {
        &self.descriptor
    }
}

impl std::ops::DerefMut for TestPdk {
    fn deref_mut(&mut self) -> &mut Pdk {
        &mut self.descriptor
    }
}

fn gf180_pdk() -> TestPdk {
    TestPdk {
        length_unit_m: 1.0,
        descriptor: Pdk {
            name: "gf180mcuD".into(),
            device_classes: vec![DeviceClass {
                name: "core".into(),
                nmos: MessageField::some(MosfetCell {
                    cell: "nfet_03v3".into(),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            resistor_classes: vec![ResistorClass {
                name: "poly_high".into(),
                cell: "ppolyf_u_1k".into(),
                spice: MessageField::some(SpiceGeometry {
                    width: "r_width".into(),
                    length: "r_length".into(),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            capacitor_classes: vec![CapacitorClass {
                name: "mim".into(),
                // Matches pdks/gf180mcuD/gf180mcuD.txtpb: schematic cell is
                // `cap_mim_2f0fF` and Magic extracts `cap_mim_2f0_m4m5_noshield`.
                cell: "cap_mim_2f0fF".into(),
                extracted_cell: "cap_mim_2f0_m4m5_noshield".into(),
                spice: MessageField::some(SpiceGeometry {
                    width: "c_width".into(),
                    length: "c_length".into(),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            diode_classes: vec![DiodeClass {
                name: "ndiode".into(),
                cell: "diode_nd2ps_03v3".into(),
                spice: MessageField::some(DiodeSpice {
                    area: "area".into(),
                    perimeter: "pj".into(),
                    extracted_area_factor: 1,
                    extracted_perimeter_factor: 1,
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        },
    }
}

fn sky130_pdk() -> TestPdk {
    TestPdk {
        length_unit_m: 1e-6,
        descriptor: Pdk {
            name: "sky130A".into(),
            device_classes: vec![DeviceClass {
                name: "core".into(),
                nmos: MessageField::some(MosfetCell {
                    cell: "sky130_fd_pr__nfet_01v8".into(),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            resistor_classes: vec![ResistorClass {
                name: "poly_high".into(),
                cell: "sky130_fd_pr__res_high_po_0p35".into(),
                fixed_width_nm: 350,
                spice: MessageField::some(SpiceGeometry {
                    width: String::new(),
                    length: "l".into(),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        },
    }
}

fn sized_mosfet(
    name: &str,
    d: &str,
    g: &str,
    s: &str,
    cell: &str,
    width_nm: i64,
    length_nm: i64,
) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.into(),
            g: g.into(),
            s: s.into(),
            b: "vss".into(),
            cell: cell.into(),
            finger_width_nm: width_nm,
            length_nm,
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn sized_resistor(
    name: &str,
    [a, b, body]: [&str; 3],
    cell: &str,
    width_nm: i64,
    length_nm: i64,
    multiplier: i32,
) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: a.into(),
            b: b.into(),
            body: body.into(),
            cell: cell.into(),
            width_nm,
            length_nm,
            multiplier,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn sized_capacitor(
    name: &str,
    a: &str,
    b: &str,
    cell: &str,
    width_nm: i64,
    length_nm: i64,
    multiplier: i32,
) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
            a: a.into(),
            b: b.into(),
            cell: cell.into(),
            width_nm,
            length_nm,
            multiplier,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn sized_diode(name: &str, a: &str, c: &str, cell: &str, width_nm: i64, length_nm: i64) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkDiode(Box::new(PdkDiode {
            a: a.into(),
            c: c.into(),
            cell: cell.into(),
            width_nm,
            length_nm,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// Runs `compare_groups` on a matched MOSFET pair `M1`/`M2` sharing `tail`
/// with `pdk`, `extra_devices`, extracted `lines`, pair bias `pair_i`, and
/// `extra_currents`, returning the `tail` drop comparison or error; the
/// cards' sizes as the extraction measures them (`sizes_of`).
fn pdk_tail_drops(
    pdk: &TestPdk,
    tail_is_port: bool,
    extra_devices: Vec<Device>,
    lines: &[&str],
    pair_i: f64,
    extra_currents: &[(&str, &[(&str, f64)])],
) -> Result<MemberComparison, Raised> {
    let measured = sizes_of(pdk, &netlist_of(lines));
    sized_tail_drops(
        pdk,
        tail_is_port,
        extra_devices,
        lines,
        pair_i,
        extra_currents,
        &measured,
    )
}

/// `pdk_tail_drops`, of the cards' sizes `sizes`, as a typed result gives
/// them.
fn sized_tail_drops(
    pdk: &TestPdk,
    tail_is_port: bool,
    extra_devices: Vec<Device>,
    lines: &[&str],
    pair_i: f64,
    extra_currents: &[(&str, &[(&str, f64)])],
    sizes: &Sizes,
) -> Result<MemberComparison, Raised> {
    let nmos_cell = pdk.device_classes[0].nmos.cell.as_str();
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
        sized_mosfet("M1", "outp", "inp", "tail", nmos_cell, 2000, 1000),
        sized_mosfet("M2", "outn", "inn", "tail", nmos_cell, 2000, 1000),
    ];
    devices.extend(extra_devices);
    let package = Package {
        top: "top".into(),
        modules: vec![Module {
            name: "top".into(),
            ports,
            body: Some(Body::Netlist(Box::new(Circuit {
                nets: nets.iter().map(|n| n.to_string()).collect(),
                devices,
                intents: vec![intent(intent::Kind::Match(Box::new(MatchGroup {
                    members: vec!["M1".into(), "M2".into()],
                    electrical: vec![match_group::Electrical::WIRING_DROP_MATCH.into()],
                    ..Default::default()
                })))],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut currents: calibration::ByTerminal = [
        (
            "M1".to_string(),
            [("d".to_string(), pair_i), ("s".to_string(), -pair_i)].into(),
        ),
        (
            "M2".to_string(),
            [("d".to_string(), pair_i), ("s".to_string(), -pair_i)].into(),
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
        cell: nmos_cell.into(),
        finger_width_nm: 2000,
        length_nm: 1000,
        fingers: 1,
        multiplier: 1,
        ..Default::default()
    }
    .encode_to_vec();
    let calibrated = Calibrated {
        operating: Some(OperatingPoint::new(
            currents,
            Default::default(),
            vec![(sigma_key, pair_i, 2e-3)],
        )),
        without: UNMEASURED.to_string(),
        ..Default::default()
    };
    let read = netlist_of(lines);
    let found = compare_groups(&cards(&read), &package, pdk, sizes, &calibrated)?;
    Ok(found[0].rules[0].comparisons[0].clone())
}

#[test]
fn parallel_resistors_of_different_sizes_take_their_own_currents() {
    let gf = gf180_pdk();
    // R1 (1u x 10u, a=tail, b=vss) carries 1 mA; R2 (2u x 10u, swapped ends
    // a=vss, b=tail) carries 2 mA. With M1/M2 sourcing 1 mA each into tail
    // over 10 ohm branches:
    //   tail.m1: +1 mA (M1.s) - 1 mA (R1.a) =  0 mA ->   0 mV
    //   tail.m2: +1 mA (M2.s) - 2 mA (R2.b) = -1 mA -> -10 mV
    // Equal shares would give -5 mV at both nodes and hide the 10 mV mismatch.
    let gf_swapped = pdk_tail_drops(
        &gf,
        true,
        vec![
            sized_resistor("R1", ["tail", "vss", "vss"], "ppolyf_u_1k", 1000, 10000, 1),
            sized_resistor("R2", ["vss", "tail", "vss"], "ppolyf_u_1k", 2000, 10000, 1),
        ],
        &[
            "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
            "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
            "XR1 tail.m1 vss vss ppolyf_u_1k r_width=1u r_length=10u",
            "XR2 vss tail.m2 vss ppolyf_u_1k r_width=2u r_length=10u",
            "R_m1 tail tail.m1 10",
            "R_m2 tail tail.m2 10",
        ],
        1e-3,
        &[
            ("R1", &[("a", 1e-3), ("b", -1e-3)]),
            ("R2", &[("a", -2e-3), ("b", 2e-3)]),
        ],
    )
    .unwrap();
    assert!(
        gf_swapped.value.abs() < 1e-12 && (gf_swapped.other_value - (-10e-3)).abs() < 1e-12,
        "{gf_swapped:?}"
    );

    // Multi-unit R1 (2 x 1u x 10u, 2 mA total -> 1 mA/card at tail.m1) in
    // parallel with larger R2 (1 x 4u x 10u, 4 mA at tail.m2):
    //   tail.m1: +1 mA - 2*(2 mA/2) = -1 mA -> -10 mV
    //   tail.m2: +1 mA - 4 mA       = -3 mA -> -30 mV
    let gf_multi = pdk_tail_drops(
        &gf,
        true,
        vec![
            sized_resistor("R1", ["tail", "vss", "vss"], "ppolyf_u_1k", 1000, 10000, 2),
            sized_resistor("R2", ["tail", "vss", "vss"], "ppolyf_u_1k", 4000, 10000, 1),
        ],
        &[
            "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
            "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
            "XR1a tail.m1 vss vss ppolyf_u_1k r_width=1u r_length=10u",
            "XR1b tail.m1 vss vss ppolyf_u_1k r_width=1u r_length=10u",
            "XR2 tail.m2 vss vss ppolyf_u_1k r_width=4u r_length=10u",
            "R_m1 tail tail.m1 10",
            "R_m2 tail tail.m2 10",
        ],
        1e-3,
        &[
            ("R1", &[("a", 2e-3), ("b", -2e-3)]),
            ("R2", &[("a", 4e-3), ("b", -4e-3)]),
        ],
    )
    .unwrap();
    assert!(
        (gf_multi.value - (-10e-3)).abs() < 1e-12
            && (gf_multi.other_value - (-30e-3)).abs() < 1e-12,
        "{gf_multi:?}"
    );

    // SKY130 fixed-width poly_high resistors (width fixed at 350 nm, no w=
    // parameter on extracted cards, length_unit_m = 1e-6):
    // R1 (l=10 um, 2 mA) at tail.m1 and R2 (l=20 um, 1 mA) at tail.m2:
    //   tail.m1: +1 mA - 2 mA = -1 mA -> -10 mV
    //   tail.m2: +1 mA - 1 mA =  0 mA ->   0 mV
    let sky = sky130_pdk();
    let sky_fixed = pdk_tail_drops(
        &sky,
        true,
        vec![
            sized_resistor(
                "R1",
                ["tail", "vss", "vss"],
                "sky130_fd_pr__res_high_po_0p35",
                350,
                10000,
                1,
            ),
            sized_resistor(
                "R2",
                ["tail", "vss", "vss"],
                "sky130_fd_pr__res_high_po_0p35",
                350,
                20000,
                1,
            ),
        ],
        &[
            "XM1 outp inp tail.m1 vss sky130_fd_pr__nfet_01v8 w=2 l=1",
            "XM2 outn inn tail.m2 vss sky130_fd_pr__nfet_01v8 w=2 l=1",
            "XR1 tail.m1 vss vss sky130_fd_pr__res_high_po_0p35 l=10",
            "XR2 tail.m2 vss vss sky130_fd_pr__res_high_po_0p35 l=20",
            "R_m1 tail tail.m1 10",
            "R_m2 tail tail.m2 10",
        ],
        1e-3,
        &[
            ("R1", &[("a", 2e-3), ("b", -2e-3)]),
            ("R2", &[("a", 1e-3), ("b", -1e-3)]),
        ],
    )
    .unwrap();
    assert!(
        (sky_fixed.value - (-10e-3)).abs() < 1e-12 && sky_fixed.other_value.abs() < 1e-12,
        "{sky_fixed:?}"
    );

    // Unpinned internal net: M1 (+1 mA) and R1 (-0.5 mA) at tail.m1 (ref 0 V),
    // M2 (+1 mA) and R2 (-1.5 mA) at tail.m2, bridged by 10 ohm -> 0.5 mA flows
    // from tail.m1 to tail.m2, so V(tail.m2) = -5 mV.
    let unpinned = pdk_tail_drops(
        &gf,
        false,
        vec![
            sized_resistor("R1", ["tail", "vss", "vss"], "ppolyf_u_1k", 1000, 10000, 1),
            sized_resistor("R2", ["tail", "vss", "vss"], "ppolyf_u_1k", 3000, 10000, 1),
        ],
        &[
            "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
            "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
            "XR1 tail.m1 vss vss ppolyf_u_1k r_width=1u r_length=10u",
            "XR2 tail.m2 vss vss ppolyf_u_1k r_width=3u r_length=10u",
            "R_bridge tail.m1 tail.m2 10",
        ],
        1e-3,
        &[
            ("R1", &[("a", 0.5e-3), ("b", -0.5e-3)]),
            ("R2", &[("a", 1.5e-3), ("b", -1.5e-3)]),
        ],
    )
    .unwrap();
    assert!(
        unpinned.value.abs() < 1e-12 && (unpinned.other_value - (-5e-3)).abs() < 1e-12,
        "{unpinned:?}"
    );
}

#[test]
fn parallel_gf180_mim_capacitors_of_different_sizes_take_their_own_leak_currents() {
    let gf = gf180_pdk();
    // gf180mcuD MIM capacitors carry area-proportional DC leakage through r_leak:
    // C1 (5u x 5u = 25 um^2) leaks 1 nA; C2 (10u x 10u = 100 um^2) leaks 4 nA.
    // On 1 kOhm branches from pinned tail, with M1/M2 sourcing 1 uA each:
    //   tail.m1: 1 kOhm * (1 uA - 1 nA) = 999 uV
    //   tail.m2: 1 kOhm * (1 uA - 4 nA) = 996 uV
    // Equal shares would credit 2.5 nA to each card (997.5 uV at both nodes).
    let same_order = pdk_tail_drops(
        &gf,
        true,
        vec![
            sized_capacitor("C1", "tail", "vss", "cap_mim_2f0fF", 5000, 5000, 1),
            sized_capacitor("C2", "tail", "vss", "cap_mim_2f0fF", 10000, 10000, 1),
        ],
        &[
            "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
            "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
            "XC1 tail.m1 vss cap_mim_2f0_m4m5_noshield c_width=5u c_length=5u",
            "XC2 tail.m2 vss cap_mim_2f0_m4m5_noshield c_width=10u c_length=10u",
            "R_m1 tail tail.m1 1000",
            "R_m2 tail tail.m2 1000",
        ],
        1e-6,
        &[
            ("C1", &[("a", 1e-9), ("b", -1e-9)]),
            ("C2", &[("a", 4e-9), ("b", -4e-9)]),
        ],
    )
    .unwrap();
    assert!(
        (same_order.value - 999e-6).abs() < 1e-12
            && (same_order.other_value - 996e-6).abs() < 1e-12,
        "{same_order:?}"
    );

    // Back-to-back MIM capacitors of different sizes (C1 a=tail, b=vss; C2
    // a=vss, b=tail): each card matches its own plate order and size.
    let back_to_back = pdk_tail_drops(
        &gf,
        true,
        vec![
            sized_capacitor("C1", "tail", "vss", "cap_mim_2f0fF", 5000, 5000, 1),
            sized_capacitor("C2", "vss", "tail", "cap_mim_2f0fF", 10000, 10000, 1),
        ],
        &[
            "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
            "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
            "XC1 tail.m1 vss cap_mim_2f0_m4m5_noshield c_width=5u c_length=5u",
            "XC2 vss tail.m2 cap_mim_2f0_m4m5_noshield c_width=10u c_length=10u",
            "R_m1 tail tail.m1 1000",
            "R_m2 tail tail.m2 1000",
        ],
        1e-6,
        &[
            ("C1", &[("a", 1e-9), ("b", -1e-9)]),
            ("C2", &[("a", -4e-9), ("b", 4e-9)]),
        ],
    )
    .unwrap();
    assert!(
        (back_to_back.value - 999e-6).abs() < 1e-12
            && (back_to_back.other_value - 996e-6).abs() < 1e-12,
        "{back_to_back:?}"
    );

    // Back-to-back MIM capacitors of the same size are still distinguished by
    // their ordered plates (top vs bottom): XC1 gets C1.a (1 nA), XC2 gets C2.b (3 nA).
    let same_size_flipped = pdk_tail_drops(
        &gf,
        true,
        vec![
            sized_capacitor("C1", "tail", "vss", "cap_mim_2f0fF", 5000, 5000, 1),
            sized_capacitor("C2", "vss", "tail", "cap_mim_2f0fF", 5000, 5000, 1),
        ],
        &[
            "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
            "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
            "XC1 tail.m1 vss cap_mim_2f0_m4m5_noshield c_width=5u c_length=5u",
            "XC2 vss tail.m2 cap_mim_2f0_m4m5_noshield c_width=5u c_length=5u",
            "R_m1 tail tail.m1 1000",
            "R_m2 tail tail.m2 1000",
        ],
        1e-6,
        &[
            ("C1", &[("a", 1e-9), ("b", -1e-9)]),
            ("C2", &[("a", -3e-9), ("b", 3e-9)]),
        ],
    )
    .unwrap();
    assert!(
        (same_size_flipped.value - 999e-6).abs() < 1e-12
            && (same_size_flipped.other_value - 997e-6).abs() < 1e-12,
        "{same_size_flipped:?}"
    );
}

#[test]
fn single_member_unequal_passive_cards_are_refused() {
    let gf = gf180_pdk();
    let expect_refused = |res: Result<MemberComparison, Raised>| {
        let err = res.expect_err("unequal cards of one passive must be refused");
        assert_eq!(err.class, MIRROR_ERROR, "{err:?}");
        assert!(
            err.words.contains(
                "model-based current splitting across unequal cards of one device isn't supported"
            ),
            "{err:?}"
        );
    };

    // One resistor R1 extracted with two differing card sizes (1u x 10u and 3u x 10u).
    expect_refused(pdk_tail_drops(
        &gf,
        true,
        vec![sized_resistor(
            "R1",
            ["tail", "vss", "vss"],
            "ppolyf_u_1k",
            1000,
            10000,
            2,
        )],
        &[
            "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
            "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
            "XR1a tail.m1 vss vss ppolyf_u_1k r_width=1u r_length=10u",
            "XR1b tail.m2 vss vss ppolyf_u_1k r_width=3u r_length=10u",
            "R_m1 tail tail.m1 10",
            "R_m2 tail tail.m2 10",
        ],
        1e-3,
        &[("R1", &[("a", 4e-3), ("b", -4e-3)])],
    ));

    // One MIM capacitor C1 extracted with two differing card sizes (5u x 5u and 10u x 10u).
    expect_refused(pdk_tail_drops(
        &gf,
        true,
        vec![sized_capacitor(
            "C1",
            "tail",
            "vss",
            "cap_mim_2f0fF",
            5000,
            5000,
            2,
        )],
        &[
            "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
            "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
            "XC1a tail.m1 vss cap_mim_2f0_m4m5_noshield c_width=5u c_length=5u",
            "XC1b tail.m2 vss cap_mim_2f0_m4m5_noshield c_width=10u c_length=10u",
            "R_m1 tail tail.m1 1000",
            "R_m2 tail tail.m2 1000",
        ],
        1e-6,
        &[("C1", &[("a", 5e-9), ("b", -5e-9)])],
    ));
}

#[test]
fn mosfets_and_diodes_keep_prior_allocation() {
    let gf = gf180_pdk();
    // Parallel MOSFETs of different sizes keep the prior equal-share allocation
    // unchanged (total 4 mA / 2 cards = 2 mA each -> net -1 mA -> -10 mV each).
    let mos = pdk_tail_drops(
        &gf,
        true,
        vec![
            sized_mosfet("M3", "tail", "tail", "vss", "nfet_03v3", 2000, 1000),
            sized_mosfet("M4", "tail", "tail", "vss", "nfet_03v3", 6000, 1000),
        ],
        &[
            "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
            "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
            "XM3 tail.m1 tail.m1 vss vss nfet_03v3 w=2u l=1u",
            "XM4 tail.m2 tail.m2 vss vss nfet_03v3 w=6u l=1u",
            "R_m1 tail tail.m1 10",
            "R_m2 tail tail.m2 10",
        ],
        1e-3,
        &[
            ("M3", &[("d", 1e-3), ("g", 0.0), ("s", -1e-3)]),
            ("M4", &[("d", 3e-3), ("g", 0.0), ("s", -3e-3)]),
        ],
    )
    .unwrap();
    assert!(
        (mos.value - (-10e-3)).abs() < 1e-12 && (mos.other_value - (-10e-3)).abs() < 1e-12,
        "{mos:?}"
    );

    // Parallel diodes of different sizes also keep the prior equal-share
    // allocation unchanged (total 4 mA / 2 cards = 2 mA each -> -10 mV each).
    let dio = pdk_tail_drops(
        &gf,
        true,
        vec![
            sized_diode("D1", "tail", "vss", "diode_nd2ps_03v3", 1000, 1000),
            sized_diode("D2", "tail", "vss", "diode_nd2ps_03v3", 3000, 1000),
        ],
        &[
            "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
            "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
            "D1 tail.m1 vss diode_nd2ps_03v3 area=1p pj=4u",
            "D2 tail.m2 vss diode_nd2ps_03v3 area=3p pj=8u",
            "R_m1 tail tail.m1 10",
            "R_m2 tail tail.m2 10",
        ],
        1e-3,
        &[
            ("D1", &[("a", 1e-3), ("c", -1e-3)]),
            ("D2", &[("a", 3e-3), ("c", -3e-3)]),
        ],
    )
    .unwrap();
    assert!(
        (dio.value - (-10e-3)).abs() < 1e-12 && (dio.other_value - (-10e-3)).abs() < 1e-12,
        "{dio:?}"
    );
}

#[test]
fn cards_of_one_size_keep_exact_equal_shares() {
    let gf = gf180_pdk();
    // 0.01 A over 3 cards: `0.01 / 3.0` and `0.01 * (1.0 / 3.0)` differ by 1 ULP,
    // so asserting bit equality against a direct `0.01 / 3.0` reference over a
    // 1-ohm branch catches any reciprocal-multiply rewrite.
    let direct_per_card = 0.01_f64 / 3.0;
    let reciprocal_per_card = 0.01_f64 * (1.0_f64 / 3.0);
    assert_ne!(direct_per_card.to_bits(), reciprocal_per_card.to_bits());
    let expect_m2 = 1e-3_f64 - direct_per_card;
    assert_ne!(
        expect_m2.to_bits(),
        (1e-3_f64 - reciprocal_per_card).to_bits()
    );

    let parallel_three = pdk_tail_drops(
        &gf,
        true,
        vec![
            sized_resistor("R1", ["tail", "vss", "vss"], "ppolyf_u_1k", 1000, 10000, 1),
            sized_resistor("R2", ["tail", "vss", "vss"], "ppolyf_u_1k", 1000, 10000, 1),
            sized_resistor("R3", ["tail", "vss", "vss"], "ppolyf_u_1k", 1000, 10000, 1),
        ],
        &[
            "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
            "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
            "XR1 tail.m1 vss vss ppolyf_u_1k r_width=1u r_length=10u",
            "XR2 tail.m1 vss vss ppolyf_u_1k r_width=1u r_length=10u",
            "XR3 tail.m2 vss vss ppolyf_u_1k r_width=1u r_length=10u",
            "R_m1 tail tail.m1 1",
            "R_m2 tail tail.m2 1",
        ],
        1e-3,
        &[
            ("R1", &[("a", 0.003), ("b", -0.003)]),
            ("R2", &[("a", 0.003), ("b", -0.003)]),
            ("R3", &[("a", 0.004), ("b", -0.004)]),
        ],
    )
    .unwrap();
    let single_three = pdk_tail_drops(
        &gf,
        true,
        vec![sized_resistor(
            "R1",
            ["tail", "vss", "vss"],
            "ppolyf_u_1k",
            1000,
            10000,
            3,
        )],
        &[
            "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
            "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
            "XR1 tail.m1 vss vss ppolyf_u_1k r_width=1u r_length=10u",
            "XR2 tail.m1 vss vss ppolyf_u_1k r_width=1u r_length=10u",
            "XR3 tail.m2 vss vss ppolyf_u_1k r_width=1u r_length=10u",
            "R_m1 tail tail.m1 1",
            "R_m2 tail tail.m2 1",
        ],
        1e-3,
        &[("R1", &[("a", 0.01), ("b", -0.01)])],
    )
    .unwrap();
    assert_eq!(parallel_three.other_value.to_bits(), expect_m2.to_bits());
    assert_eq!(single_three.other_value.to_bits(), expect_m2.to_bits());
    assert_eq!(parallel_three.value.to_bits(), single_three.value.to_bits());
}

#[test]
fn unattributable_cards_are_refused_loudly() {
    let gf = gf180_pdk();
    let expect_mirror = |res: Result<MemberComparison, Raised>, needle: &str| {
        let err = res.expect_err(needle);
        assert_eq!(err.class, MIRROR_ERROR, "{err:?}");
        assert!(
            err.words.contains(needle),
            "expected {:?} in {:?}",
            needle,
            err.words
        );
    };

    // 1. Unsized-card boundary:
    //    - A singleton passive card needs no dimensions.
    //    - Multiple unsized cards of one schematic passive need no dimensions.
    //    - Parallel passives (same size or different sizes) require dimensions.
    let unsized_singleton = pdk_tail_drops(
        &gf,
        true,
        vec![sized_resistor(
            "R1",
            ["tail", "vss", "vss"],
            "ppolyf_u_1k",
            1000,
            10000,
            1,
        )],
        &[
            "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
            "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
            "XR1 tail.m1 vss vss ppolyf_u_1k",
            "R_m1 tail tail.m1 10",
            "R_m2 tail tail.m2 10",
        ],
        1e-3,
        &[("R1", &[("a", 1e-3), ("b", -1e-3)])],
    )
    .unwrap();
    assert!(
        unsized_singleton.value.abs() < 1e-12
            && (unsized_singleton.other_value - 10e-3).abs() < 1e-12,
        "{unsized_singleton:?}"
    );
    let unsized_single_member = pdk_tail_drops(
        &gf,
        true,
        vec![sized_resistor(
            "R1",
            ["tail", "vss", "vss"],
            "ppolyf_u_1k",
            1000,
            10000,
            2,
        )],
        &[
            "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
            "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
            "XR1a tail.m1 vss vss ppolyf_u_1k",
            "XR1b tail.m2 vss vss ppolyf_u_1k",
            "R_m1 tail tail.m1 10",
            "R_m2 tail tail.m2 10",
        ],
        1e-3,
        &[("R1", &[("a", 2e-3), ("b", -2e-3)])],
    )
    .unwrap();
    assert!(
        unsized_single_member.value.abs() < 1e-12
            && unsized_single_member.other_value.abs() < 1e-12,
        "{unsized_single_member:?}"
    );
    expect_mirror(
        pdk_tail_drops(
            &gf,
            true,
            vec![
                sized_resistor("R1", ["tail", "vss", "vss"], "ppolyf_u_1k", 1000, 10000, 1),
                sized_resistor("R2", ["tail", "vss", "vss"], "ppolyf_u_1k", 1000, 10000, 1),
            ],
            &[
                "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
                "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
                "XR1 tail.m1 vss vss ppolyf_u_1k",
                "XR2 tail.m2 vss vss ppolyf_u_1k",
                "R_m1 tail tail.m1 10",
                "R_m2 tail tail.m2 10",
            ],
            1e-3,
            &[
                ("R1", &[("a", 1e-3), ("b", -1e-3)]),
                ("R2", &[("a", 1e-3), ("b", -1e-3)]),
            ],
        ),
        "extracted card XR1 (ppolyf_u_1k) has no size in the extraction's typed result",
    );
    expect_mirror(
        pdk_tail_drops(
            &gf,
            true,
            vec![
                sized_resistor("R1", ["tail", "vss", "vss"], "ppolyf_u_1k", 1000, 10000, 1),
                sized_resistor("R2", ["tail", "vss", "vss"], "ppolyf_u_1k", 2000, 10000, 1),
            ],
            &[
                "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
                "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
                "XR1 tail.m1 vss vss ppolyf_u_1k",
                "XR2 tail.m2 vss vss ppolyf_u_1k",
                "R_m1 tail tail.m1 10",
                "R_m2 tail tail.m2 10",
            ],
            1e-3,
            &[
                ("R1", &[("a", 1e-3), ("b", -1e-3)]),
                ("R2", &[("a", 2e-3), ("b", -2e-3)]),
            ],
        ),
        "extracted card XR1 (ppolyf_u_1k) has no size in the extraction's typed result",
    );

    // 2. A card that the extraction gave no size, of a zero or a partial size
    // parameter, beside one that it sized, on a multi-card or parallel
    // passive.
    expect_mirror(
        pdk_tail_drops(
            &gf,
            true,
            vec![
                sized_resistor("R1", ["tail", "vss", "vss"], "ppolyf_u_1k", 1000, 10000, 1),
                sized_resistor("R2", ["tail", "vss", "vss"], "ppolyf_u_1k", 2000, 10000, 1),
            ],
            &[
                "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
                "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
                "XR1 tail.m1 vss vss ppolyf_u_1k r_width=0u r_length=10u",
                "XR2 tail.m2 vss vss ppolyf_u_1k r_width=2u r_length=10u",
                "R_m1 tail tail.m1 10",
                "R_m2 tail tail.m2 10",
            ],
            1e-3,
            &[
                ("R1", &[("a", 1e-3), ("b", -1e-3)]),
                ("R2", &[("a", 2e-3), ("b", -2e-3)]),
            ],
        ),
        "some extracted cards have sizes and others do not (XR1 has no size)",
    );
    expect_mirror(
        pdk_tail_drops(
            &gf,
            true,
            vec![sized_resistor(
                "R1",
                ["tail", "vss", "vss"],
                "ppolyf_u_1k",
                1000,
                10000,
                2,
            )],
            &[
                "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
                "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
                "XR1a tail.m1 vss vss ppolyf_u_1k r_width=1u",
                "XR1b tail.m2 vss vss ppolyf_u_1k r_width=1u r_length=10u",
                "R_m1 tail tail.m1 10",
                "R_m2 tail tail.m2 10",
            ],
            1e-3,
            &[("R1", &[("a", 2e-3), ("b", -2e-3)])],
        ),
        "some extracted cards have sizes and others do not (XR1a has no size)",
    );

    // 3. A cell of no PDK class, which the extraction sizes none of, for
    // parallel passives.
    expect_mirror(
        pdk_tail_drops(
            &gf,
            true,
            vec![
                sized_resistor("R1", ["tail", "vss", "vss"], "mystery_res", 1000, 10000, 1),
                sized_resistor("R2", ["tail", "vss", "vss"], "mystery_res", 2000, 10000, 1),
            ],
            &[
                "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
                "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
                "XR1 tail.m1 vss vss mystery_res r_width=1u r_length=10u",
                "XR2 tail.m2 vss vss mystery_res r_width=2u r_length=10u",
                "R_m1 tail tail.m1 10",
                "R_m2 tail tail.m2 10",
            ],
            1e-3,
            &[
                ("R1", &[("a", 1e-3), ("b", -1e-3)]),
                ("R2", &[("a", 2e-3), ("b", -2e-3)]),
            ],
        ),
        "extracted card XR1 (mystery_res) has no size in the extraction's typed result",
    );

    // 4. Extracted card size matches no schematic member.
    expect_mirror(
        pdk_tail_drops(
            &gf,
            true,
            vec![
                sized_resistor("R1", ["tail", "vss", "vss"], "ppolyf_u_1k", 1000, 10000, 1),
                sized_resistor("R2", ["tail", "vss", "vss"], "ppolyf_u_1k", 2000, 10000, 1),
            ],
            &[
                "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
                "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
                "XR1 tail.m1 vss vss ppolyf_u_1k r_width=1u r_length=10u",
                "XR2 tail.m2 vss vss ppolyf_u_1k r_width=3u r_length=10u",
                "R_m1 tail tail.m1 10",
                "R_m2 tail tail.m2 10",
            ],
            1e-3,
            &[
                ("R1", &[("a", 1e-3), ("b", -1e-3)]),
                ("R2", &[("a", 2e-3), ("b", -2e-3)]),
            ],
        ),
        "matches no schematic member",
    );

    // 5. Sub-pool card count mismatch against schematic multipliers:
    //    - Too few cards: R1 has multiplier 2, only 1 extracted card.
    expect_mirror(
        pdk_tail_drops(
            &gf,
            true,
            vec![
                sized_resistor("R1", ["tail", "vss", "vss"], "ppolyf_u_1k", 1000, 10000, 2),
                sized_resistor("R2", ["tail", "vss", "vss"], "ppolyf_u_1k", 2000, 10000, 1),
            ],
            &[
                "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
                "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
                "XR1 tail.m1 vss vss ppolyf_u_1k r_width=1u r_length=10u",
                "XR2 tail.m2 vss vss ppolyf_u_1k r_width=2u r_length=10u",
                "R_m1 tail tail.m1 10",
                "R_m2 tail tail.m2 10",
            ],
            1e-3,
            &[
                ("R1", &[("a", 2e-3), ("b", -2e-3)]),
                ("R2", &[("a", 2e-3), ("b", -2e-3)]),
            ],
        ),
        "R1 (1 by 10 um) has 2 units in the schematic, but 1 in the extracted netlist",
    );
    //    - Too many cards: R1 has multiplier 1, 2 extracted cards.
    expect_mirror(
        pdk_tail_drops(
            &gf,
            true,
            vec![
                sized_resistor("R1", ["tail", "vss", "vss"], "ppolyf_u_1k", 1000, 10000, 1),
                sized_resistor("R2", ["tail", "vss", "vss"], "ppolyf_u_1k", 2000, 10000, 1),
            ],
            &[
                "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
                "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
                "XR1a tail.m1 vss vss ppolyf_u_1k r_width=1u r_length=10u",
                "XR1b tail.m1 vss vss ppolyf_u_1k r_width=1u r_length=10u",
                "XR2 tail.m2 vss vss ppolyf_u_1k r_width=2u r_length=10u",
                "R_m1 tail tail.m1 10",
                "R_m2 tail tail.m2 10",
            ],
            1e-3,
            &[
                ("R1", &[("a", 1e-3), ("b", -1e-3)]),
                ("R2", &[("a", 2e-3), ("b", -2e-3)]),
            ],
        ),
        "R1 (1 by 10 um) has 1 unit in the schematic, but 2 in the extracted netlist",
    );
    //    - Zero cards for one parallel member (R2).
    expect_mirror(
        pdk_tail_drops(
            &gf,
            true,
            vec![
                sized_resistor("R1", ["tail", "vss", "vss"], "ppolyf_u_1k", 1000, 10000, 1),
                sized_resistor("R2", ["tail", "vss", "vss"], "ppolyf_u_1k", 2000, 10000, 1),
            ],
            &[
                "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
                "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
                "XR1 tail.m1 vss vss ppolyf_u_1k r_width=1u r_length=10u",
                "R_m1 tail tail.m1 10",
                "R_m2 tail tail.m2 10",
            ],
            1e-3,
            &[
                ("R1", &[("a", 1e-3), ("b", -1e-3)]),
                ("R2", &[("a", 2e-3), ("b", -2e-3)]),
            ],
        ),
        "R2 (2 by 10 um) has 1 unit in the schematic, but 0 in the extracted netlist",
    );
    //    - Combined multiplier mismatch across same-size parallel members (1 + 2 = 3 vs 2).
    expect_mirror(
        pdk_tail_drops(
            &gf,
            true,
            vec![
                sized_resistor("R1", ["tail", "vss", "vss"], "ppolyf_u_1k", 1000, 10000, 1),
                sized_resistor("R2", ["tail", "vss", "vss"], "ppolyf_u_1k", 1000, 10000, 2),
            ],
            &[
                "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
                "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
                "XR1 tail.m1 vss vss ppolyf_u_1k r_width=1u r_length=10u",
                "XR2 tail.m2 vss vss ppolyf_u_1k r_width=1u r_length=10u",
                "R_m1 tail tail.m1 10",
                "R_m2 tail tail.m2 10",
            ],
            1e-3,
            &[
                ("R1", &[("a", 1e-3), ("b", -1e-3)]),
                ("R2", &[("a", 2e-3), ("b", -2e-3)]),
            ],
        ),
        "R1, R2 (1 by 10 um) have 3 units in the schematic, but 2 in the extracted netlist",
    );

    // 6. Mixed sized and unsized cards in one group.
    expect_mirror(
        pdk_tail_drops(
            &gf,
            true,
            vec![sized_resistor(
                "R1",
                ["tail", "vss", "vss"],
                "ppolyf_u_1k",
                1000,
                10000,
                2,
            )],
            &[
                "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
                "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
                "XR1a tail.m1 vss vss ppolyf_u_1k r_width=1u r_length=10u",
                "XR1b tail.m2 vss vss ppolyf_u_1k",
                "R_m1 tail tail.m1 10",
                "R_m2 tail tail.m2 10",
            ],
            1e-3,
            &[("R1", &[("a", 2e-3), ("b", -2e-3)])],
        ),
        "some extracted cards have sizes and others do not",
    );

    // 7. Parallel MIM capacitors with a card whose plate order matches neither.
    expect_mirror(
        pdk_tail_drops(
            &gf,
            true,
            vec![
                sized_capacitor("C1", "tail", "vss", "cap_mim_2f0fF", 5000, 5000, 1),
                sized_capacitor("C2", "tail", "vss", "cap_mim_2f0fF", 10000, 10000, 1),
            ],
            &[
                "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
                "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
                "XC1 tail.m1 vss cap_mim_2f0_m4m5_noshield c_width=5u c_length=5u",
                "XC2 vss tail.m2 cap_mim_2f0_m4m5_noshield c_width=10u c_length=10u",
                "R_m1 tail tail.m1 1000",
                "R_m2 tail tail.m2 1000",
            ],
            1e-6,
            &[
                ("C1", &[("a", 1e-9), ("b", -1e-9)]),
                ("C2", &[("a", 4e-9), ("b", -4e-9)]),
            ],
        ),
        "matches no schematic member",
    );

    // 8. Deferred refusal: unattributable parallel resistors on an unrelated
    // net (outp..vss) do not break drops solved on `tail`.
    let unrelated = pdk_tail_drops(
        &gf,
        true,
        vec![
            sized_resistor("R1", ["outp", "vss", "vss"], "ppolyf_u_1k", 1000, 10000, 1),
            sized_resistor("R2", ["outp", "vss", "vss"], "ppolyf_u_1k", 2000, 10000, 1),
        ],
        &[
            "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
            "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
            "XR1 outp vss vss ppolyf_u_1k",
            "XR2 outp vss vss ppolyf_u_1k",
            "R_m1 tail tail.m1 5",
            "R_m2 tail tail.m2 9",
        ],
        1e-3,
        &[
            ("R1", &[("a", 1e-3), ("b", -1e-3)]),
            ("R2", &[("a", 2e-3), ("b", -2e-3)]),
        ],
    )
    .unwrap();
    assert!(
        (unrelated.value - 5e-3).abs() < 1e-12 && (unrelated.other_value - 9e-3).abs() < 1e-12,
        "{unrelated:?}"
    );
}

#[test]
fn missing_parallel_passive_group_is_refused_loudly() {
    let gf = gf180_pdk();
    let expect_mirror = |res: Result<MemberComparison, Raised>, needle: &str| {
        let err = res.expect_err("expected MirrorError");
        assert_eq!(err.class, MIRROR_ERROR, "unexpected error: {err:?}");
        assert!(
            err.words.contains(needle),
            "expected {needle:?} in {:?}",
            err.words
        );
    };

    // 1. Parallel resistors on `tail` with both extracted cards missing.
    expect_mirror(
        pdk_tail_drops(
            &gf,
            true,
            vec![
                sized_resistor("R1", ["tail", "vss", "vss"], "ppolyf_u_1k", 1000, 4000, 1),
                sized_resistor("R2", ["tail", "vss", "vss"], "ppolyf_u_1k", 1000, 20000, 1),
            ],
            &[
                "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
                "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
                "R_m1 tail tail.m1 10",
                "R_m2 tail tail.m2 10",
            ],
            1e-3,
            &[
                ("R1", &[("a", 5e-3), ("b", -5e-3)]),
                ("R2", &[("a", 1e-3), ("b", -1e-3)]),
            ],
        ),
        "tail: cannot attribute R1+R2: R1, R2 have 2 units in the schematic, but 0 in the extracted netlist",
    );

    // 2. Parallel MIM capacitors on `tail` (including back-to-back) with both cards missing.
    expect_mirror(
        pdk_tail_drops(
            &gf,
            true,
            vec![
                sized_capacitor("C1", "tail", "vss", "cap_mim_2f0fF", 5000, 5000, 1),
                sized_capacitor("C2", "vss", "tail", "cap_mim_2f0fF", 10000, 10000, 1),
            ],
            &[
                "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
                "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
                "R_m1 tail tail.m1 1000",
                "R_m2 tail tail.m2 1000",
            ],
            1e-6,
            &[
                ("C1", &[("a", 1e-9), ("b", -1e-9)]),
                ("C2", &[("a", -4e-9), ("b", 4e-9)]),
            ],
        ),
        "tail: cannot attribute C1+C2: C1, C2 have 2 units in the schematic, but 0 in the extracted netlist",
    );

    // 3. Deferred refusal: wholly missing parallel resistors on an unsolved net
    // (`outp`, `vss`) do not break drops solved on `tail`.
    let deferred = pdk_tail_drops(
        &gf,
        true,
        vec![
            sized_resistor("R1", ["outp", "vss", "vss"], "ppolyf_u_1k", 1000, 4000, 1),
            sized_resistor("R2", ["outp", "vss", "vss"], "ppolyf_u_1k", 1000, 20000, 1),
        ],
        &[
            "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
            "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
            "R_m1 tail tail.m1 5",
            "R_m2 tail tail.m2 9",
        ],
        1e-3,
        &[
            ("R1", &[("a", 5e-3), ("b", -5e-3)]),
            ("R2", &[("a", 1e-3), ("b", -1e-3)]),
        ],
    )
    .unwrap();
    assert!(
        (deferred.value - 5e-3).abs() < 1e-12 && (deferred.other_value - 9e-3).abs() < 1e-12,
        "{deferred:?}"
    );

    // 4. Parallel MOSFETs on `tail` with both cards missing stay untouched (MOSFETs
    // keep prior behavior unchanged).
    let mosfet_missing = pdk_tail_drops(
        &gf,
        true,
        vec![
            sized_mosfet("M3", "tail", "vdd", "vss", "nfet_03v3", 1000, 500),
            sized_mosfet("M4", "tail", "vdd", "vss", "nfet_03v3", 4000, 500),
        ],
        &[
            "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
            "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
            "R_m1 tail tail.m1 5",
            "R_m2 tail tail.m2 9",
        ],
        1e-3,
        &[
            ("M3", &[("d", 1e-3), ("s", -1e-3)]),
            ("M4", &[("d", 4e-3), ("s", -4e-3)]),
        ],
    )
    .unwrap();
    assert!(
        (mosfet_missing.value - 5e-3).abs() < 1e-12
            && (mosfet_missing.other_value - 9e-3).abs() < 1e-12,
        "{mosfet_missing:?}"
    );
}

#[test]
fn a_size_that_isnt_above_0_is_refused_as_a_missing_one_is() {
    // A typed result of another extraction tool's could give a size of 0,
    // which would tell parallel passives apart no better than none.
    let gf = gf180_pdk();
    let devices = || {
        vec![
            sized_resistor("R1", ["tail", "vss", "vss"], "ppolyf_u_1k", 1000, 10000, 1),
            sized_resistor("R2", ["tail", "vss", "vss"], "ppolyf_u_1k", 1000, 10000, 1),
        ]
    };
    let lines = [
        "XM1 outp inp tail.m1 vss nfet_03v3 w=2u l=1u",
        "XM2 outn inn tail.m2 vss nfet_03v3 w=2u l=1u",
        "XR1 tail.m1 vss vss ppolyf_u_1k r_width=1u r_length=10u",
        "XR2 tail.m2 vss vss ppolyf_u_1k r_width=1u r_length=10u",
        "R_m1 tail tail.m1 10",
        "R_m2 tail tail.m2 10",
    ];
    let currents: &[(&str, &[(&str, f64)])] = &[
        ("R1", &[("a", 1e-3), ("b", -1e-3)]),
        ("R2", &[("a", 1e-3), ("b", -1e-3)]),
    ];
    for (name, size) in [
        ("zero", (0, 0)),
        ("negative width", (-1000, 10000)),
        ("zero length", (1000, 0)),
    ] {
        let given: Sizes = [("XR1".to_string(), size), ("XR2".to_string(), size)].into();
        let refused =
            sized_tail_drops(&gf, true, devices(), &lines, 1e-3, currents, &given).expect_err(name);
        assert_eq!(refused.class, MIRROR_ERROR, "{name}");
        assert!(
            refused
                .words
                .contains("cannot attribute R1+R2: extracted card XR1 (ppolyf_u_1k) has a size of")
                && refused.words.contains("where a size is above 0"),
            "{name}: {}",
            refused.words
        );
    }
    // The same cards of their measured sizes are attributed.
    pdk_tail_drops(&gf, true, devices(), &lines, 1e-3, currents).expect("attributed");
}
