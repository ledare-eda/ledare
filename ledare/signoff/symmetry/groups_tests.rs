// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The groups' comparison and the calibration's lookups held to what
//! mirror.py, mirror_rules.py, intents.py and symmetry_readings.py give of
//! the same inputs, the bytes and words by Python's own (scratch's
//! keys_16h3b.py).

use buffa::{Message as _, MessageField};
use circuit_rust_proto::ledare::{
    Connection, Instance, Intent, MirroredPair, Module, Netlist as Circuit, PdkCapacitor, PdkDiode,
    PdkResistor, Polarity, Port, SymmetryPair, intent, match_group,
};
use pdk_rust_proto::ledare::{
    CapacitorClass, DeviceClass, DiodeClass, DiodeSpice, MosfetCell, ResistorClass, SpiceGeometry,
};
use symmetry_readings_rust_proto::ledare::SymmetryReadings;
use symmetry_readings_rust_proto::ledare::symmetry_readings::{
    Card as Message, Item, Netlist, Terminals, item,
};

use super::*;
use crate::allocation::Sizes;
use crate::calibration::{self, NO_SPEC, UNMEASURED};
use crate::cards::cards;
use extraction_rust_proto::ledare::{Extraction, extraction};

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
fn grades_are_python_s() {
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
        &Evidence::default(),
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
        &Evidence::default(),
        &calibrated,
    )
    .unwrap();
    let drops = &found[0].rules[0];
    assert_eq!((drops.finger_current, drops.unit_sigma), (1e-3, 2e-3));
    assert_eq!(drops.comparisons.len(), 1);
    let c = &drops.comparisons[0];
    assert_eq!(
        (c.net.as_str(), c.member.label(), c.other.label(), c.unit),
        ("tail", "M1".to_string(), "M2".to_string(), "V")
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
        &Evidence::default(),
        &off,
    )
    .unwrap_err();
    assert_eq!(refused.class, "KeyError");
}

/// A report's groups read the flat schematic that its pairs read first, its
/// extracted cards matched once, as the pairs matched them, and compare as
/// of a schematic of their own.
#[test]
fn the_groups_read_the_flat_schematic_that_the_pairs_read() {
    let package = pair(&[&["M1", "M2"]]);
    let netlist = extracted();
    let read = cards(&netlist);
    let schematic = compare::Schematic::of(&package).unwrap();
    let matched = schematic
        .extracted(&read, &HashMap::new())
        .unwrap()
        .as_ptr();
    let calibrated = Calibrated {
        without: NO_SPEC.to_string(),
        ..Default::default()
    };
    let shared = compare_groups_of(
        &read,
        &package,
        &Pdk::default(),
        &Evidence::default(),
        &calibrated,
        Some(&schematic),
    )
    .unwrap();
    let again = schematic.extracted(&read, &HashMap::new()).unwrap();
    assert_eq!(again.as_ptr(), matched);
    let own = compare_groups(
        &read,
        &package,
        &Pdk::default(),
        &Evidence::default(),
        &calibrated,
    )
    .unwrap();
    assert_eq!(shared, own);
    assert_eq!(shared[0].rules.len(), 2);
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
            allocation: TerminalAllocation {
                members: vec![("M1".to_string(), "s")],
                copies: 1,
                owner: Ok(Some(("M1".to_string(), "s"))),
            },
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
        &Evidence::default(),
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
        member: Side::one("a"),
        value: apart,
        other: Side::one("b"),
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
        member: Side::one("nan"),
        ..apart(f64::NAN, 1.0)
    };
    assert_eq!(
        rule(vec![nan, first]).worst().map(|c| c.member.label()),
        Some("nan".to_string())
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

/// `device`, a resistor or a capacitor, of `units` units.
fn of_units(mut device: Device, units: i32) -> Device {
    match &mut device.kind {
        Some(device::Kind::PdkResistor(r)) => r.multiplier = units,
        Some(device::Kind::PdkCapacitor(c)) => c.multiplier = units,
        _ => unreachable!("a resistor or a capacitor"),
    }
    device
}

/// A top module of nets `top`, `b6`, `b7` and `b8` with the passives
/// `devices` and the matched groups `groups`, each its members and the
/// electrical intents that it asks for.
fn passives_package(
    devices: Vec<Device>,
    groups: &[(&[&str], &[match_group::Electrical])],
) -> Package {
    let intents = groups
        .iter()
        .map(|(members, electrical)| {
            intent(intent::Kind::Match(Box::new(MatchGroup {
                members: members.iter().map(|m| m.to_string()).collect(),
                electrical: electrical.iter().map(|e| (*e).into()).collect(),
                ..Default::default()
            })))
        })
        .collect();
    Package {
        top: "top".into(),
        modules: vec![Module {
            name: "top".into(),
            body: Some(Body::Netlist(Box::new(Circuit {
                nets: ["top", "b6", "b7", "b8"].map(String::from).to_vec(),
                devices,
                intents,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The top module's netlist of a package of `passives_package`.
fn top_netlist(package: &mut Package) -> &mut Circuit {
    match &mut package.modules[0].body {
        Some(Body::Netlist(netlist)) => netlist,
        _ => unreachable!("a netlist"),
    }
}

const COUPLING_ALONE: &[match_group::Electrical] =
    &[match_group::Electrical::EQUAL_COUPLING_PER_UNIT];

/// A calibration without an operating point whose units of the synthetic
/// passives, `rcell`'s and `ccell`'s, spread by 1 %, each of 50 fF.
fn units_calibrated() -> Calibrated {
    let unit = PassiveUnit {
        spread: 0.01,
        value: 50e-15,
        resting: String::new(),
    };
    let units = [
        capacitor_device("unit", "", ""),
        resistor_device("unit", "", "", ""),
    ]
    .iter()
    .map(|device| (unit_of(device).encode_to_vec(), unit.clone()))
    .collect();
    Calibrated {
        units: Some(Units::new(units)),
        without: NO_SPEC.to_string(),
        ..Default::default()
    }
}

/// `package`'s groups compared against `lines`, the extracted netlist, at
/// `calibrated`.
fn compared_at(package: &Package, lines: &[&str], calibrated: &Calibrated) -> Vec<GroupComparison> {
    let read = netlist_of(lines);
    compare_groups(
        &cards(&read),
        package,
        &Pdk::default(),
        &Evidence::from(synthetic_sizes(&read)),
        calibrated,
    )
    .unwrap()
}

/// `package`'s one group's coupling against `lines` at `units_calibrated`.
fn coupling_of(package: &Package, lines: &[&str]) -> RuleComparison {
    let mut found = compared_at(package, lines, &units_calibrated());
    assert_eq!(found.len(), 1);
    let group = found.remove(0);
    assert_eq!(group.not_checked, "");
    let mut rules: Vec<RuleComparison> = group
        .rules
        .into_iter()
        .filter(|rule| rule.rule == COUPLING)
        .collect();
    assert_eq!(rules.len(), 1);
    rules.remove(0)
}

/// A DAC's bits on one top plate: C6, of 2 units, on b6, and the next
/// bit's `bit`, each of its units on b7 or on b6 and top the other way
/// round, as `capacitor_device` gives its ends; and the extracted
/// netlist's cards of each unit, and the wiring `coupling` fF between b7
/// and top and between b6 and top.
fn dac(bit: &[(&str, i32, (&str, &str))], coupling: (f64, f64)) -> (Vec<Device>, Vec<String>) {
    let mut devices = vec![of_units(capacitor_device("C6", "top", "b6"), 2)];
    devices.extend(
        bit.iter()
            .map(|(name, units, (a, b))| of_units(capacitor_device(name, a, b), *units)),
    );
    let mut lines: Vec<String> = Vec::new();
    for device in &devices {
        let ((a, b), units) = passive(device);
        for k in 0..units {
            lines.push(format!("X{}_{k} {a} {b} ccell", device.name));
        }
    }
    lines.push(format!("C1 b7 top {}f", coupling.0));
    lines.push(format!("C2 b6 top {}f", coupling.1));
    (devices, lines)
}

fn strs(lines: &[String]) -> Vec<&str> {
    lines.iter().map(String::as_str).collect()
}

/// A bit of 4 units split into C7_0 of 1 and C7_2 of 3, in parallel on
/// top and b7, is one electrical element of their 4 units, which the
/// coupling compares with C6's 2 per unit, never C7_0 with C7_2: b7's
/// 0.40 fF over 4 and b6's 0.20 fF over 2, 0.10 fF each, within a tenth
/// of 1 % of 50 fF times sqrt((1 / 4 + 1 / 2) / 2), bit for bit as of the
/// bit unsplit; of 0.60 fF, short as it is; whatever the members' order
/// in the group, their names' order and the plates' way round.
#[test]
fn a_bit_split_in_parallel_is_one_element_of_the_coupling() {
    let coupled = |bit: &[(&str, i32, (&str, &str))], members: &[&str], b7: f64| {
        let (devices, lines) = dac(bit, (b7, 0.2));
        coupling_of(
            &passives_package(devices, &[(members, COUPLING_ALONE)]),
            &strs(&lines),
        )
    };
    let split = [("C7_0", 1, ("top", "b7")), ("C7_2", 3, ("top", "b7"))];
    let found = coupled(&split, &["C7_2", "C6", "C7_0"], 0.4);
    assert_eq!((found.covered, found.not_checked.as_str()), (0, ""));
    assert_eq!(found.unit_spread, 0.01);
    let [comparison] = found.comparisons.as_slice() else {
        panic!("{:?}", found.comparisons)
    };
    let limit = 0.1 * 0.01 * 50e-15 / 1e-15 * ((0.25f64 + 0.5) / 2.0).sqrt();
    assert_eq!(
        (
            comparison.net.as_str(),
            &comparison.member,
            &comparison.other,
            comparison.unit,
            comparison.limit
        ),
        (
            "top",
            &Side(names_of(&["C7_0", "C7_2"])),
            &Side::one("C6"),
            "fF",
            limit
        )
    );
    assert!((comparison.value - 0.1).abs() < 1e-12);
    assert!((comparison.other_value - 0.1).abs() < 1e-12);
    // The report labels the element, and lists both sides' members.
    assert_eq!(
        (comparison.member.label(), comparison.devices()),
        (
            "{C7_0+C7_2}".to_string(),
            (names_of(&["C7_0", "C7_2"]), names_of(&["C6"]))
        )
    );
    // The bit unsplit: the same figures, of its name alone.
    let whole = coupled(&[("C7", 4, ("top", "b7"))], &["C7", "C6"], 0.4);
    let unsplit = &whole.comparisons[0];
    assert_eq!(
        (
            unsplit.value,
            unsplit.other_value,
            unsplit.limit,
            whole.covered
        ),
        (
            comparison.value,
            comparison.other_value,
            comparison.limit,
            0
        )
    );
    assert_eq!(
        (&unsplit.member, unsplit.devices()),
        (&Side::one("C7"), (Vec::new(), Vec::new()))
    );
    // 0.60 fF over 4: 0.05 fF a unit more than b6's, over the limit, as
    // of the bit unsplit.
    let short = coupled(&split, &["C7_2", "C6", "C7_0"], 0.6);
    let short_whole = coupled(&[("C7", 4, ("top", "b7"))], &["C7", "C6"], 0.6);
    assert_eq!(short.shortfalls().len(), 1);
    assert_eq!(
        (short.comparisons[0].value, short.comparisons[0].limit),
        (
            short_whole.comparisons[0].value,
            short_whole.comparisons[0].limit
        )
    );
    // Another order of the group's members, or C7_2's plates the other way
    // round, on the same two nets: the same element, the same comparison.
    let reordered = coupled(&split, &["C7_0", "C6", "C7_2"], 0.4);
    assert_eq!(reordered.comparisons, found.comparisons);
    let turned = coupled(
        &[("C7_0", 1, ("top", "b7")), ("C7_2", 3, ("b7", "top"))],
        &["C7_2", "C6", "C7_0"],
        0.4,
    );
    assert_eq!(turned.comparisons, found.comparisons);
    // C6 first in the group: its element first.
    let first = coupled(&split, &["C6", "C7_2", "C7_0"], 0.4);
    let c = &first.comparisons[0];
    assert_eq!(
        (c.member.label(), c.other.label(), c.devices().0),
        (
            "C6".to_string(),
            "{C7_0+C7_2}".to_string(),
            names_of(&["C6"])
        )
    );
    assert_eq!(
        (c.value, c.other_value),
        (comparison.other_value, comparison.value)
    );
}

fn names_of(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| n.to_string()).collect()
}

/// Elements on three nets are compared two by two, in the order first met;
/// both sides of a comparison can be split, and a resistor's element is
/// held to the capacitances' tolerance, whatever its members' bodies or
/// ways round.
#[test]
fn every_two_elements_are_compared_split_on_either_side() {
    let (mut devices, mut lines) = dac(
        &[
            ("C7_0", 1, ("top", "b7")),
            ("C7_2", 3, ("top", "b7")),
            ("C8_0", 4, ("top", "b8")),
            ("C8_1", 4, ("b8", "top")),
        ],
        (0.4, 0.2),
    );
    devices[0] = of_units(capacitor_device("C6_0", "top", "b6"), 1);
    devices.push(of_units(capacitor_device("C6_1", "top", "b6"), 1));
    lines[0] = "XC6_0 top b6 ccell".into();
    lines[1] = "XC6_1 top b6 ccell".into();
    lines.push("C3 b8 top 0.8f".into());
    let found = coupling_of(
        &passives_package(
            devices,
            &[(
                &["C6_0", "C6_1", "C7_0", "C7_2", "C8_0", "C8_1"],
                COUPLING_ALONE,
            )],
        ),
        &strs(&lines),
    );
    let pairs: Vec<(String, String)> = (found.comparisons.iter())
        .map(|c| (c.member.label(), c.other.label()))
        .collect();
    assert_eq!(
        pairs,
        [
            ("{C6_0+C6_1}", "{C7_0+C7_2}"),
            ("{C6_0+C6_1}", "{C8_0+C8_1}"),
            ("{C7_0+C7_2}", "{C8_0+C8_1}"),
        ]
        .map(|(a, b)| (a.to_string(), b.to_string()))
    );
    // 0.2 fF over 2, 0.4 over 4 and 0.8 over 8: alike.
    assert!(found.shortfalls().is_empty());
    let last = &found.comparisons[2];
    let limit = 0.1 * 0.01 * 50e-15 / 1e-15 * ((0.25f64 + 0.125) / 2.0).sqrt();
    assert_eq!(last.limit, limit);

    let resistors = vec![
        resistor_device("R1", "top", "b6", "b8"),
        resistor_device("R2_0", "top", "b7", "b8"),
        resistor_device("R2_1", "b7", "top", "b6"),
    ];
    let lines = [
        "XR1 top b6 b8 rcell",
        "XR2_0 top b7 b8 rcell",
        "XR2_1 b7 top b6 rcell",
        "C1 b6 top 1f",
        "C2 b7 top 3f",
    ];
    let found = coupling_of(
        &passives_package(resistors, &[(&["R1", "R2_0", "R2_1"], COUPLING_ALONE)]),
        &lines,
    );
    let [shortfall] = found.shortfalls()[..] else {
        panic!("{:?}", found.comparisons)
    };
    // 1 fF against 3 fF over 2 units, held to 0.01 fF plus 1 % of 1.5 fF,
    // and no units' spread.
    assert_eq!(
        (shortfall.member.label(), shortfall.other.label()),
        ("R1".to_string(), "{R2_0+R2_1}".to_string())
    );
    assert_eq!(shortfall.limit, 0.01 + 0.01 * 1.5);
    assert_eq!(found.unit_spread, 0.0);
}

/// A device of the members' kind outside the group, on two nets of an
/// element that the coupling compares, leaves the coupling unchecked: the
/// capacitance between the nets is of its units too. Whatever its cell,
/// size or way round, or a placed block's, it is; another kind of device
/// on the nets, a capacitor on one of them alone or a tied-end dummy isn't,
/// and none matters to a group of one element, which compares nothing. The
/// units' spread isn't asked for, and the group's drops are still
/// compared.
#[test]
fn a_device_outside_the_group_on_an_element_s_nets_leaves_the_coupling_unchecked() {
    let (devices, lines) = dac(
        &[("C7_0", 1, ("top", "b7")), ("C7_2", 3, ("top", "b7"))],
        (0.4, 0.2),
    );
    let mut outside = devices.clone();
    let mut other = capacitor_device("C9", "b7", "top");
    if let Some(device::Kind::PdkCapacitor(c)) = &mut other.kind {
        c.cell = "ccell2".into();
        c.width_nm = 2 * SYNTHETIC_NM;
    }
    outside.push(other);
    let mut package = passives_package(outside, &[(&["C6", "C7_0", "C7_2"], COUPLING_ALONE)]);
    // A placed block's capacitor on the same two nets.
    let leaf = Module {
        name: "leaf".into(),
        ports: ["p", "q"]
            .map(|name| Port {
                name: name.into(),
                ..Default::default()
            })
            .to_vec(),
        body: Some(Body::Netlist(Box::new(Circuit {
            nets: ["p", "q"].map(String::from).to_vec(),
            devices: vec![capacitor_device("C1", "p", "q")],
            ..Default::default()
        }))),
        ..Default::default()
    };
    top_netlist(&mut package).instances.push(Instance {
        name: "X1".into(),
        module: "leaf".into(),
        connections: [("p", "top"), ("q", "b7")]
            .map(|(port, net)| Connection {
                port: port.into(),
                net: net.into(),
                ..Default::default()
            })
            .to_vec(),
        ..Default::default()
    });
    package.modules.push(leaf);
    let mut cards = strs(&lines);
    cards.extend(["XC9 b7 top ccell2", "XX1.C1 top b7 ccell"]);
    let uncalibrated = Calibrated {
        without: NO_SPEC.to_string(),
        ..Default::default()
    };
    let found = compared_at(&package, &cards, &uncalibrated);
    let coupling = &found[0].rules[0];
    assert_eq!(
        (
            found[0].not_checked.as_str(),
            coupling.not_checked.as_str(),
            coupling.comparisons.len(),
            coupling.passive
        ),
        (
            "",
            "C9 and X1/C1 are on top and b7 too, outside the group: the capacitance between \
             those nets is of their units as well as C7_0 and C7_2's, so it gives no coupling \
             per unit of the group's",
            0,
            false
        )
    );

    // Other loads: a resistor across the plates, a capacitor on top alone
    // and a tied-end dummy on b7.
    let mut loaded = devices.clone();
    loaded.extend([
        resistor_device("R1", "top", "b7", "b8"),
        capacitor_device("C10", "top", "b8"),
        capacitor_device("C11", "b7", "b7"),
    ]);
    let mut cards = strs(&lines);
    cards.extend([
        "XR1 top b7 b8 rcell",
        "XC10 top b8 ccell",
        "XC11 b7 b7 ccell",
    ]);
    let found = coupling_of(
        &passives_package(loaded, &[(&["C6", "C7_0", "C7_2"], COUPLING_ALONE)]),
        &cards,
    );
    assert_eq!(
        (found.not_checked.as_str(), found.comparisons.len()),
        ("", 1)
    );

    // A group of one element compares nothing, whatever is beside it.
    let mut alone = devices.clone();
    alone.push(capacitor_device("C9", "top", "b7"));
    let mut cards = strs(&lines);
    cards.push("XC9 top b7 ccell");
    let found = coupling_of(
        &passives_package(alone, &[(&["C7_0", "C7_2"], COUPLING_ALONE)]),
        &cards,
    );
    assert_eq!(
        (found.not_checked.as_str(), found.comparisons.len()),
        ("", 0)
    );

    // Asking for the drops too, of members that no card joins: the drops
    // are what they are, the coupling unchecked as above.
    let (devices, lines) = dac(&[("C7", 4, ("top", "b7"))], (0.4, 0.2));
    let mut both = devices;
    let mut other = capacitor_device("C9", "b7", "top");
    if let Some(device::Kind::PdkCapacitor(c)) = &mut other.kind {
        c.cell = "ccell2".into();
    }
    both.push(other);
    let mut cards = strs(&lines);
    cards.push("XC9 b7 top ccell2");
    let found = compared_at(
        &passives_package(
            both,
            &[(
                &["C6", "C7"],
                &[
                    match_group::Electrical::WIRING_DROP_MATCH,
                    match_group::Electrical::EQUAL_COUPLING_PER_UNIT,
                ],
            )],
        ),
        &cards,
        &uncalibrated,
    );
    let rules: Vec<(&str, &str)> = (found[0].rules.iter())
        .map(|rule| (rule.rule, rule.not_checked.as_str()))
        .collect();
    assert_eq!(
        rules,
        [
            (DROPS, NO_SPEC),
            (
                COUPLING,
                "C9 is on top and b7 too, outside the group: the capacitance between those \
                 nets is of its units as well as C7's, so it gives no coupling per unit of the \
                 group's"
            ),
        ]
    );
}

/// A group whose members are one element on each net that they share has
/// nothing to compare: its coupling compares nothing, with no reason, and
/// asks for no units' spread.
#[test]
fn a_group_of_one_element_has_nothing_to_compare() {
    let (devices, lines) = dac(
        &[("C7_0", 1, ("top", "b7")), ("C7_2", 3, ("b7", "top"))],
        (0.4, 0.2),
    );
    let package = passives_package(devices, &[(&["C7_0", "C7_2"], COUPLING_ALONE)]);
    let uncalibrated = Calibrated {
        without: NO_SPEC.to_string(),
        ..Default::default()
    };
    let found = compared_at(&package, &strs(&lines), &uncalibrated);
    assert_eq!(found[0].not_checked, "");
    assert_eq!(
        found[0].rules,
        [RuleComparison {
            passive: true,
            ..RuleComparison::of(COUPLING)
        }]
    );
}

/// An element is left to the pairs where the mirror images of its members
/// are the other element's, one each, as a member's is the other member;
/// not where only some of them are, C7_2 of 3 units no image of C6_1's 1.
#[test]
fn an_element_is_left_to_the_pairs_where_its_members_mirror_the_other_s() {
    let bits = |pairs: &[(&str, &str)]| {
        let units = if pairs.len() == 2 { 1 } else { 3 };
        let devices = vec![
            capacitor_device("C6_0", "top", "b6"),
            capacitor_device("C6_1", "top", "b6"),
            capacitor_device("C7_0", "top", "b7"),
            of_units(capacitor_device("C7_2", "top", "b7"), units),
        ];
        let mut package = passives_package(
            devices,
            &[(&["C6_0", "C6_1", "C7_0", "C7_2"], COUPLING_ALONE)],
        );
        // Every member mirrored is a symmetry of the circuit, its pairs
        // symmetric; one alone, a mirrored pair.
        let intents = &mut top_netlist(&mut package).intents;
        intents.extend(pairs.iter().map(|(a, b)| {
            let (a, b) = (a.to_string(), b.to_string());
            intent(if pairs.len() == 2 {
                intent::Kind::Symmetry(Box::new(SymmetryPair {
                    a,
                    b,
                    ..Default::default()
                }))
            } else {
                intent::Kind::Mirrored(Box::new(MirroredPair {
                    a,
                    b,
                    ..Default::default()
                }))
            })
        }));
        intents.push(intent(intent::Kind::MirrorParasitics(Box::new(
            circuit_rust_proto::ledare::MirrorParasitics {
                capacitance: true,
                ..Default::default()
            },
        ))));
        coupling_of(
            &package,
            &[
                "XC6_0 top b6 ccell",
                "XC6_1 top b6 ccell",
                "XC7_0 top b7 ccell",
                "XC7_2a top b7 ccell",
                "C1 b6 top 0.4f",
                "C2 b7 top 0.4f",
            ],
        )
    };
    let whole = bits(&[("C6_0", "C7_0"), ("C6_1", "C7_2")]);
    assert_eq!((whole.covered, whole.comparisons.len()), (1, 0));
    let part = bits(&[("C6_0", "C7_0")]);
    assert_eq!((part.covered, part.comparisons.len()), (0, 1));
}

/// Two elements of two resistors each, R6_0 and R6_1 on b6, R7_0 and R7_1
/// on b7, each member's image the other element's, are left to the pairs
/// only where the pairs compare the two capacitances, as their own
/// selection finds them: where a card couples either pair of nets and no
/// exclusion leaves the comparison out; else they are compared here, where
/// the pairs compare nothing. `wiring` is the extracted netlist's wiring
/// capacitances, `excluded` the intent's exclusions.
#[test]
fn elements_are_left_to_the_pairs_only_where_the_pairs_compare_them() {
    let elements = |wiring: &[&str], excluded: &[(&str, &str)]| {
        let devices = ["R6_0", "R6_1", "R7_0", "R7_1"]
            .map(|name| {
                let bit = if name.starts_with("R6") { "b6" } else { "b7" };
                resistor_device(name, "top", bit, "b8")
            })
            .to_vec();
        let mut package = passives_package(
            devices,
            &[(&["R6_0", "R6_1", "R7_0", "R7_1"], COUPLING_ALONE)],
        );
        let intents = &mut top_netlist(&mut package).intents;
        intents.extend([("R6_0", "R7_0"), ("R6_1", "R7_1")].map(|(a, b)| {
            intent(intent::Kind::Symmetry(Box::new(SymmetryPair {
                a: a.into(),
                b: b.into(),
                ..Default::default()
            })))
        }));
        intents.push(intent(intent::Kind::MirrorParasitics(Box::new(
            circuit_rust_proto::ledare::MirrorParasitics {
                capacitance: true,
                exclude_capacitances: excluded
                    .iter()
                    .map(|(a, b)| circuit_rust_proto::ledare::NetPair {
                        a: a.to_string(),
                        b: b.to_string(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            },
        ))));
        let mut lines = vec![
            "XR6_0 top b6 b8 rcell",
            "XR6_1 top b6 b8 rcell",
            "XR7_0 top b7 b8 rcell",
            "XR7_1 top b7 b8 rcell",
        ];
        lines.extend(wiring);
        let read = netlist_of(&lines);
        let schematic = compare::Schematic::of(&package).unwrap();
        let pairs = compare::compare(&cards(&read), &package, &schematic, &HashMap::new()).unwrap();
        let mirrored = (pairs.comparisons.iter())
            .filter(|c| c.quantity.starts_with("capacitance between"))
            .count();
        let coupling = coupling_of(&package, &lines);
        (mirrored, coupling.covered, coupling.comparisons.len())
    };
    // No card couples either pair: the pairs compare nothing, so the
    // elements are compared here.
    assert_eq!(elements(&[], &[]), (0, 0, 1));
    // A card of one pair: the pairs compare it with its image's 0 fF.
    assert_eq!(elements(&["C1 b6 top 0.4f"], &[]), (1, 1, 0));
    assert_eq!(
        elements(&["C1 b6 top 0.4f", "C2 b7 top 0.4f"], &[]),
        (1, 1, 0)
    );
    // The comparison excluded, the pairs leave it to the group.
    assert_eq!(
        elements(&["C1 b6 top 0.4f", "C2 b7 top 0.4f"], &[("top", "b6")]),
        (0, 0, 1)
    );
    // Two members, each the other's image, are left to the pairs where an
    // intent asks, as they were, cards or none.
    let mut package = passives_package(
        vec![
            resistor_device("R6", "top", "b6", "b8"),
            resistor_device("R7", "top", "b7", "b8"),
        ],
        &[(&["R6", "R7"], COUPLING_ALONE)],
    );
    let intents = &mut top_netlist(&mut package).intents;
    intents.push(intent(intent::Kind::Symmetry(Box::new(SymmetryPair {
        a: "R6".into(),
        b: "R7".into(),
        ..Default::default()
    }))));
    intents.push(intent(intent::Kind::MirrorParasitics(Box::new(
        circuit_rust_proto::ledare::MirrorParasitics {
            capacitance: true,
            ..Default::default()
        },
    ))));
    let pair = coupling_of(&package, &["XR6 top b6 b8 rcell", "XR7 top b7 b8 rcell"]);
    assert_eq!((pair.covered, pair.comparisons.len()), (1, 0));
}

/// The planner asks for a split bit's one unit, once, as its comparison
/// does; and for none where a capacitor outside the group leaves the
/// coupling unchecked, or where the group is one element, which compares
/// nothing.
#[test]
fn the_planner_asks_for_the_units_that_the_elements_compare() {
    let planned = |devices: Vec<Device>, members: &[&str], lines: &[String]| {
        let read = netlist_of(&strs(lines));
        let readings = SymmetryReadings {
            netlist: MessageField::some(read.clone()),
            ..Default::default()
        };
        crate::report::plan_calibrations(
            &passives_package(devices, &[(members, COUPLING_ALONE)]),
            &Pdk::default(),
            &Evidence::from(synthetic_sizes(&read)),
            &readings,
        )
        .unwrap()
    };
    let (devices, lines) = dac(
        &[("C7_0", 1, ("top", "b7")), ("C7_2", 3, ("top", "b7"))],
        (0.4, 0.2),
    );
    let unit = unit_of(&capacitor_device("C", "", "")).encode_to_vec();
    assert_eq!(
        planned(devices.clone(), &["C6", "C7_0", "C7_2"], &lines),
        [calibration::Request::Unit { device: unit }]
    );
    assert_eq!(planned(devices.clone(), &["C7_0", "C7_2"], &lines), []);
    let mut outside = devices;
    outside.push(capacitor_device("C9", "top", "b6"));
    let mut cards = lines;
    cards.push("XC9 top b6 ccell".into());
    assert_eq!(planned(outside, &["C6", "C7_0", "C7_2"], &cards), []);
}

/// Members in parallel with another device, on the same nets, leave a group
/// of MOSFETs not compared, with why and no rule, which the symmetry test
/// then requires the block to list alone: M1 in parallel with M3. A group
/// of passives is compared whatever its members' parallels: of a bit split
/// into two members in parallel on its nets, C7_0 and C7_2 beside C6, or a
/// pair one of whose members is in parallel with a capacitor outside the
/// group, C1 with C3, the drops are left unchecked where no cells tell
/// their cards apart, and the coupling compares the elements.
#[test]
fn members_in_parallel_leave_only_a_group_of_mosfets_uncompared() {
    let both = [
        match_group::Electrical::WIRING_DROP_MATCH,
        match_group::Electrical::EQUAL_COUPLING_PER_UNIT,
    ];
    let (mut parallel, _) = group(&[("M1", 1, 1), ("M2", 1, 1)]);
    top_netlist(&mut parallel)
        .devices
        .push(mosfet_device("M3", "dM1", "g", "tail"));
    let lines = [
        "XM1 dM1 g tail vss nfet w=1",
        "XM3 dM1 g tail vss nfet w=1",
        "XM2 dM2 g tail vss nfet w=1",
    ];
    let mosfets = compared_at(&parallel, &lines, &units_calibrated()).remove(0);
    assert_eq!(
        (mosfets.group.as_str(), mosfets.not_checked.as_str()),
        (
            "M1+M2",
            "M1 and M3 are in parallel, on the same nets, which the extracted netlist can't \
             tell apart"
        )
    );
    assert!(mosfets.rules.is_empty());
    let (devices, dac_lines) = dac(
        &[("C7_0", 1, ("top", "b7")), ("C7_2", 3, ("top", "b7"))],
        (0.4, 0.2),
    );
    let biased = |members: &[&str]| -> Calibrated {
        let mut calibrated = units_calibrated();
        calibrated.operating = Some(OperatingPoint::new(
            Default::default(),
            members
                .iter()
                .map(|m| {
                    (
                        m.to_string(),
                        [("a".to_string(), 1.0), ("b".to_string(), 0.0)].into(),
                    )
                })
                .collect(),
            Vec::new(),
        ));
        calibrated
    };
    let split = compared_at(
        &passives_package(devices, &[(&["C7_2", "C6", "C7_0"], &both)]),
        &strs(&dac_lines),
        &biased(&["C6", "C7_0", "C7_2"]),
    )
    .remove(0);
    assert_eq!(
        (split.group.as_str(), split.not_checked.as_str()),
        ("C6+C7_0+C7_2", "")
    );
    let rules: Vec<(&str, &str, usize)> = (split.rules.iter())
        .map(|r| (r.rule, r.not_checked.as_str(), r.comparisons.len()))
        .collect();
    assert_eq!(
        rules,
        [
            (
                DROPS,
                "the cards of C7_0 and C7_2, in parallel on the same nets, can't be told \
                 apart, as the extraction gives the card XC7_0_0 no point",
                0
            ),
            (COUPLING, "", 1),
        ]
    );
    let outside = compared_at(
        &passives_package(
            vec![
                capacitor_device("C1", "top", "b6"),
                capacitor_device("C2", "top", "b7"),
                capacitor_device("C3", "top", "b6"),
            ],
            &[(&["C1", "C2"], &both)],
        ),
        &["XC1 top b6 ccell", "XC2 top b7 ccell", "XC3 top b6 ccell"],
        &biased(&["C1", "C2"]),
    )
    .remove(0);
    assert_eq!(
        (outside.group.as_str(), outside.not_checked.as_str()),
        ("C1+C2", "")
    );
    assert_eq!(
        outside.rules[0].not_checked,
        "the cards of C1 and C3, in parallel on the same nets, can't be told apart, as the \
         extraction gives the card XC1 no point"
    );
}

/// A pinned network of two resistors in parallel from `a` to `b`, both
/// ports, R1 of one unit and R2 of two, each 1 V across, `b` the
/// reference: of the 3 mA that they draw at `a`, each of their three cards
/// takes 1 mA, 10, 20 and 40 ohms from `a`'s pin; and whose each card is,
/// by its point, `points`, and the units that the top cell records,
/// `units`, each a device and its corner.
/// Each device's values at its ends, by its name and theirs, `a` and `b`.
type ByEnds = Vec<(&'static str, [(&'static str, f64); 2])>;

/// Units that a cell records, each a device and its unit's left edge.
type Recorded = Vec<(&'static str, i64)>;

struct Parallel {
    devices: Vec<Device>,
    group: Vec<&'static str>,
    lines: Vec<String>,
    points: Vec<(String, i64)>,
    units: Recorded,
    /// The blocks that the top cell places: each an instance, its cell's
    /// units and its offset, the cell named `leaf`.
    blocks: Vec<(&'static str, Recorded, i64)>,
    modules: Vec<Module>,
    instances: Vec<Instance>,
    cells: bool,
    currents: ByEnds,
    voltages: ByEnds,
    ports: Vec<&'static str>,
}

impl Parallel {
    fn new() -> Parallel {
        Parallel {
            devices: vec![
                of_units(resistor_device("R1", "a", "b", "sub"), 1),
                of_units(resistor_device("R2", "a", "b", "sub"), 2),
            ],
            group: vec!["R1", "R2"],
            lines: [
                "XRa a.n1 b sub rcell",
                "XRb a.n2 b sub rcell",
                "XRc a.n3 b sub rcell",
                "R_1 a a.n1 10",
                "R_2 a a.n2 20",
                "R_3 a a.n3 40",
            ]
            .map(String::from)
            .to_vec(),
            points: [("XRa", 0), ("XRb", 10_000), ("XRc", 20_000)]
                .map(|(card, x)| (card.to_string(), x))
                .to_vec(),
            units: vec![("R1", 0), ("R2", 10_000), ("R2", 20_000)],
            blocks: Vec::new(),
            modules: Vec::new(),
            instances: Vec::new(),
            cells: true,
            currents: vec![
                ("R1", [("a", 1e-3), ("b", -1e-3)]),
                ("R2", [("a", 2e-3), ("b", -2e-3)]),
            ],
            voltages: vec![
                ("R1", [("a", 1.0), ("b", 0.0)]),
                ("R2", [("a", 1.0), ("b", 0.0)]),
            ],
            ports: vec!["a", "b", "sub"],
        }
    }

    /// The package of a top module of the nets `a`, `b`, `sub` and `c`,
    /// those of `ports` its ports, its devices, and its group asking for
    /// the same drops alone.
    fn package(&self) -> Package {
        let ports = self.ports.iter().map(|net| Port {
            name: net.to_string(),
            ..Default::default()
        });
        let mut package = passives_package(
            self.devices.clone(),
            &[(&self.group, &[match_group::Electrical::WIRING_DROP_MATCH])],
        );
        package.modules[0].ports = ports.collect();
        let top = top_netlist(&mut package);
        top.nets = ["a", "b", "sub", "c"].map(String::from).to_vec();
        top.instances.clone_from(&self.instances);
        package.modules.extend(self.modules.iter().cloned());
        package
    }

    /// The evidence of its cards: each sized as the synthetic passives
    /// are, its points, and, where `cells`, the top cell's units and its
    /// blocks' cells.
    fn evidence(&self, package: &Package, read: &Netlist) -> Evidence {
        let extraction = Extraction {
            cards: (cards(read).iter())
                .filter(|card| {
                    net_names::Card::words(*card)
                        .last()
                        .is_some_and(|w| w.ends_with("cell"))
                })
                .map(|card| extraction::Card {
                    name: net_names::Card::words(card)[0].clone(),
                    element: Some(extraction::card::Element::Device(Box::new(
                        extraction::Device {
                            size: MessageField::some(extraction::Size {
                                width_nm: SYNTHETIC_NM,
                                length_nm: SYNTHETIC_NM,
                                ..Default::default()
                            }),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                })
                .collect(),
            passives: (self.points.iter())
                .map(|(device, x_nm)| extraction::Point {
                    device: device.clone(),
                    x_nm: *x_nm,
                    y_nm: 0,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let at_y = |units: &Recorded| -> Vec<(&'static str, i64, i64)> {
            units.iter().map(|&(device, x)| (device, x, 0)).collect()
        };
        let cells = self.cells.then(|| {
            let placed: Vec<(&str, &str, i64)> = (self.blocks.iter())
                .map(|(instance, _, x)| (*instance, "leaf", *x))
                .collect();
            let mut cells = vec![crate::tests::drawn_cell("top", &at_y(&self.units), &placed)];
            if let Some((_, units, _)) = self.blocks.first() {
                cells.push(crate::tests::drawn_cell("leaf", &at_y(units), &[]));
            }
            crate::tests::library("top", "", cells)
        });
        Evidence::of(
            Some(&extraction),
            cells.as_deref(),
            package,
            &Pdk::default(),
        )
        .unwrap()
    }

    fn calibrated(&self, spread: f64) -> Calibrated {
        let by = |of: &ByEnds| -> calibration::ByTerminal {
            (of.iter())
                .map(|(device, terminals)| {
                    let terminals = terminals.iter().map(|&(t, v)| (t.to_string(), v));
                    (device.to_string(), terminals.collect())
                })
                .collect()
        };
        let unit = PassiveUnit {
            spread,
            value: 1000.0,
            resting: String::new(),
        };
        Calibrated {
            operating: Some(OperatingPoint::new(
                by(&self.currents),
                by(&self.voltages),
                Vec::new(),
            )),
            units: Some(Units::new(vec![(
                unit_of(&resistor_device("unit", "", "", "")).encode_to_vec(),
                unit,
            )])),
            without: UNMEASURED.to_string(),
        }
    }

    /// The group's drops at a unit spread of 0.1, or their refusal.
    fn drops(&self) -> Result<RuleComparison, Raised> {
        let package = self.package();
        let read = netlist_of(&strs(&self.lines));
        let found = compare_groups(
            &cards(&read),
            &package,
            &Pdk::default(),
            &self.evidence(&package, &read),
            &self.calibrated(0.1),
        )?;
        Ok(found[0].rules[0].clone())
    }

    /// The members' shares, the first comparison's, in its order.
    fn shares(&self) -> (String, f64, String, f64) {
        let drops = self.drops().unwrap();
        assert_eq!(drops.not_checked, "", "{drops:?}");
        let c = &drops.comparisons[0];
        (c.member.label(), c.value, c.other.label(), c.other_value)
    }
}

/// Close to the last bits that the network's solve leaves.
fn close(
    (member, value, other, other_value): (String, f64, String, f64),
    want: (&str, f64, &str, f64),
) {
    assert_eq!((member.as_str(), other.as_str()), (want.0, want.2));
    assert!(
        (value - want.1).abs() < 1e-12 && (other_value - want.3).abs() < 1e-12,
        "{value} and {other_value}, not {} and {}",
        want.1,
        want.3
    );
}

/// Each member's drops are of the cards that it owns, whose points its
/// drawn units hold, while their current is the pool's, an equal share a
/// card: R1, one unit at 10 ohms from the pin, reads -0.01, and R2, two at
/// 20 and 40 ohms, -0.03, apart by more than a tenth of 0.1 times
/// sqrt((1 / 1 + 1 / 2) / 2); whatever the cards' order, and of R2 wired
/// the other way round, whose wiring's share of its voltage is the same;
/// and the cards' owners exchanged, R1 reads the card at 40 ohms.
#[test]
fn each_member_s_drops_are_of_the_cards_that_it_owns() {
    let parallel = Parallel::new();
    close(parallel.shares(), ("R1", -0.01, "R2", -0.03));
    let drops = parallel.drops().unwrap();
    assert_eq!(drops.comparisons.len(), 1);
    assert_eq!(drops.comparisons[0].limit, 0.1 * 0.1 * (0.75f64).sqrt());
    assert_eq!(drops.shortfalls().len(), 1);
    assert_eq!(drops.worst(), Some(&drops.comparisons[0]));

    let mut shuffled = Parallel::new();
    shuffled.lines.swap(0, 2);
    shuffled.points.reverse();
    close(shuffled.shares(), ("R1", -0.01, "R2", -0.03));

    let mut reversed = Parallel::new();
    reversed.devices[1] = of_units(resistor_device("R2", "b", "a", "sub"), 2);
    reversed.currents[1] = ("R2", [("a", -2e-3), ("b", 2e-3)]);
    reversed.voltages[1] = ("R2", [("a", 0.0), ("b", 1.0)]);
    close(reversed.shares(), ("R1", -0.01, "R2", -0.03));

    let mut exchanged = Parallel::new();
    exchanged.units = vec![("R2", 0), ("R2", 10_000), ("R1", 20_000)];
    close(exchanged.shares(), ("R1", -0.04, "R2", -0.015));
}

/// Where its sub-pool holds no member, a card's owner is never asked for:
/// R3 and R4 in parallel from `b` to `c`, which no point tells apart, are
/// terminals on `b` beside the group's, whose drops are measured. On a net
/// without a pin, the group's ends are referred to the mean of what else is
/// on it, an outsider of the members' own sub-pool among it: R5, in
/// parallel with R1 and R2, and R6, from `a` to `c`, which brings the
/// current in, their cards at `a`.
#[test]
fn a_card_s_owner_is_asked_for_only_where_its_pool_holds_a_member() {
    let mut beside = Parallel::new();
    beside.devices.extend([
        resistor_device("R3", "b", "c", "sub"),
        resistor_device("R4", "b", "c", "sub"),
    ]);
    beside
        .lines
        .extend(["XRd b c sub rcell", "XRe b c sub rcell"].map(String::from));
    close(beside.shares(), ("R1", -0.01, "R2", -0.03));

    let mut unpinned = Parallel::new();
    unpinned.ports = vec!["b", "c", "sub"];
    unpinned.devices.extend([
        resistor_device("R5", "a", "b", "sub"),
        resistor_device("R6", "a", "c", "sub"),
    ]);
    unpinned
        .lines
        .extend(["XRf a b sub rcell", "XRg a c sub rcell"].map(String::from));
    unpinned.points.push(("XRf".into(), 30_000));
    unpinned.units.push(("R5", 30_000));
    unpinned.currents.extend([
        ("R5", [("a", 0.0), ("b", 0.0)]),
        ("R6", [("a", -3e-3), ("b", 3e-3)]),
    ]);
    // Of the 3 mA that the pool draws, each of its four cards' 0.75 mA, R5's
    // at `a`, which R6 brings 3 mA to: R1's 7.5 mV under `a`, R2's 15 and 30.
    close(unpinned.shares(), ("R1", -0.0075, "R2", -0.0225));
}

/// A placed block's device in parallel with a member is told apart by the
/// units of its block's cell, by its path: X1/R1, of the block `leaf`; a
/// cell of it that records no unit leaves the drops unchecked, unless a
/// member of a recorded cell contradicts its count.
#[test]
fn a_placed_block_s_device_is_told_apart_by_its_cell_s_units() {
    let mut placed = Parallel::new();
    placed.modules.push(Module {
        name: "leaf".into(),
        ports: ["p", "q", "s"]
            .map(|name| Port {
                name: name.into(),
                ..Default::default()
            })
            .to_vec(),
        body: Some(Body::Netlist(Box::new(Circuit {
            nets: ["p", "q", "s"].map(String::from).to_vec(),
            devices: vec![resistor_device("R1", "p", "q", "s")],
            ..Default::default()
        }))),
        ..Default::default()
    });
    let connections = [("p", "a"), ("q", "b"), ("s", "sub")].map(|(port, net)| Connection {
        port: port.into(),
        net: net.into(),
        ..Default::default()
    });
    placed.instances.push(Instance {
        name: "X1".into(),
        module: "leaf".into(),
        connections: connections.to_vec(),
        ..Default::default()
    });
    placed.lines.push("XRf a.n1 b sub rcell".into());
    placed.points.push(("XRf".into(), 40_000));
    placed.blocks.push(("X1", vec![("R1", 0)], 40_000));
    placed.currents.push(("XX1.R1", [("a", 0.0), ("b", 0.0)]));
    // Of 3 mA at `a`, each of four cards' 0.75 mA: R1's and X1/R1's both at
    // a.n1, 10 ohms from the pin, R2's at 20 and 40.
    close(placed.shares(), ("R1", -0.015, "R2", -0.0225));
    placed.blocks[0].1.clear();
    assert_eq!(
        placed.drops().unwrap().not_checked,
        "the cards of R1, R2 and X1/R1, in parallel on the same nets, can't be told apart, as \
         the cell of X1, which draws X1/R1, records no strip or plate that it draws"
    );
    // The cell of X1 recording nothing, R2 drawn once of its twice, the card
    // that its other unit would hold without a point, is refused: X1/R1's
    // absent record waits on R2's count.
    placed.units.remove(2);
    placed.points.retain(|(card, _)| card != "XRc");
    assert_eq!(
        placed.drops().unwrap_err(),
        Raised::new(
            MIRROR_ERROR,
            "R1+R2: the cards of R1, R2 and X1/R1, in parallel on the same nets, can't be told \
             apart: R2's drawn units are 1, of its multiplier 2"
                .to_string()
        )
    );
}

/// What leaves the drops unchecked: evidence that tells the members' cards
/// apart, missing; and what refuses them, a MirrorError: evidence that
/// contradicts itself, a contradiction before a missing point.
#[test]
fn missing_evidence_leaves_the_drops_unchecked_and_contradictions_refuse_them() {
    let apart = "the cards of R1 and R2, in parallel on the same nets, can't be told apart";
    let unchecked = |parallel: Parallel| {
        let drops = parallel.drops().unwrap();
        assert!(drops.comparisons.is_empty());
        drops.not_checked
    };
    let refused = |parallel: Parallel| parallel.drops().unwrap_err();
    let mirror = |why: &str| Raised::new(MIRROR_ERROR, format!("R1+R2: {apart}: {why}"));

    let mut no_cells = Parallel::new();
    no_cells.cells = false;
    assert_eq!(
        unchecked(no_cells),
        format!("{apart}, as the layout's cells, whose units hold the cards' points, aren't given")
    );
    let mut no_point = Parallel::new();
    no_point.points.remove(1);
    assert_eq!(
        unchecked(no_point),
        format!("{apart}, as the extraction gives the card XRb no point")
    );
    let mut legacy = Parallel::new();
    legacy.units.clear();
    assert_eq!(
        unchecked(legacy),
        format!(
            "{apart}, as the top cell, which draws R1, records no strip or plate that it draws"
        )
    );

    let mut twice = Parallel::new();
    twice.points.push(("XRb".into(), 10_000));
    twice.points.remove(0);
    assert_eq!(
        refused(twice),
        mirror("the extraction gives the card XRb 2 points")
    );
    let mut named_twice = Parallel::new();
    named_twice.lines[2] = "XRa a.n3 b sub rcell".into();
    assert_eq!(
        refused(named_twice),
        mirror("2 cards of the extracted netlist are named XRa")
    );
    let mut outside = Parallel::new();
    outside.points[1].1 = 50_000;
    assert_eq!(
        refused(outside),
        mirror("the point of the card XRb, (50000, 0) nm, is in no unit that the cells record")
    );
    let mut overlapping = Parallel::new();
    overlapping
        .devices
        .push(resistor_device("R9", "b", "c", "sub"));
    overlapping.units.push(("R9", 9_000));
    assert_eq!(
        refused(overlapping),
        mirror("the point of the card XRb, (10000, 0) nm, is in 2 units, of R2 and R9")
    );
    let mut elsewhere = Parallel::new();
    elsewhere
        .devices
        .push(resistor_device("R9", "b", "c", "sub"));
    elsewhere.units.push(("R9", 30_000));
    elsewhere.points[1].1 = 30_000;
    assert_eq!(
        refused(elsewhere),
        mirror("the point of the card XRb, (30000, 0) nm, is in a unit of R9")
    );
    let mut shared = Parallel::new();
    shared.points[2].1 = 10_500;
    assert_eq!(
        refused(shared),
        mirror("the points of the cards XRb and XRc are in one unit, of R2")
    );
    let mut counted = Parallel::new();
    counted.units = vec![("R1", 0), ("R1", 10_000), ("R2", 20_000), ("R2", 30_000)];
    assert_eq!(
        refused(counted),
        mirror("R1's drawn units are 2, of its multiplier 1")
    );
    let mut surplus = Parallel::new();
    surplus.units.push(("R2", 30_000));
    assert_eq!(
        refused(surplus),
        mirror("R2's drawn units are 3, of its multiplier 2")
    );
    // A record that lacks a unit is refused though the card that it would
    // hold has no point either.
    let mut partial = Parallel::new();
    partial.units.remove(2);
    partial.points.remove(2);
    assert_eq!(
        refused(partial),
        mirror("R2's drawn units are 1, of its multiplier 2")
    );
    // A contradiction is refused before a missing point is listed.
    let mut both = Parallel::new();
    both.points[0].1 = 50_000;
    both.points.remove(2);
    assert_eq!(
        refused(both),
        Raised::new(
            MIRROR_ERROR,
            "R1+R2: the cards of R1 and R2, in parallel on the same nets, can't be told apart: \
             the point of the card XRa, (50000, 0) nm, is in no unit that the cells record"
                .to_string()
        )
    );
}

/// An outsider of a member's sub-pool whose card's point is in no unit
/// refuses the group's drops, its pool's cards unowned; and a member with
/// other than its multiplier of cards is refused whatever its pool: C6, of
/// two units, of one card; and R3, of two, of one, though another pool's
/// card lacks its point.
#[test]
fn a_pool_that_holds_a_member_is_owned_whole_and_each_member_counted() {
    let mut outsider = Parallel::new();
    outsider
        .devices
        .push(resistor_device("R5", "a", "b", "sub"));
    outsider.lines.push("XRf a b sub rcell".into());
    outsider.points.push(("XRf".into(), 60_000));
    outsider.units.push(("R5", 30_000));
    outsider.currents.push(("R5", [("a", 0.0), ("b", 0.0)]));
    let mut short = Parallel::new();
    short.group.push("R3");
    short
        .devices
        .push(of_units(resistor_device("R3", "a", "c", "sub"), 2));
    short.lines.push("XRg a c sub rcell".into());
    short.currents.push(("R3", [("a", 0.0), ("b", 0.0)]));
    short.voltages.push(("R3", [("a", 1.0), ("b", 0.0)]));
    short.points.remove(1);
    assert_eq!(
        short.drops().unwrap_err(),
        Raised::new(
            MIRROR_ERROR,
            "R1+R2+R3: R3's cards in the extracted netlist are 1, of its multiplier 2".to_string()
        )
    );
    assert_eq!(
        outsider.drops().unwrap_err(),
        Raised::new(
            MIRROR_ERROR,
            "R1+R2: the cards of R1, R2 and R5, in parallel on the same nets, can't be told \
             apart: the point of the card XRf, (60000, 0) nm, is in no unit that the cells \
             record"
                .to_string()
        )
    );

    let (mut devices, mut lines) = dac(&[("C7", 2, ("top", "b7"))], (0.4, 0.2));
    devices.retain(|d| d.name != "C7");
    devices.push(of_units(capacitor_device("C7", "top", "b7"), 1));
    lines.retain(|line| line != "XC7_1 top b7 ccell");
    let mut package = passives_package(
        devices,
        &[(&["C6", "C7"], &[match_group::Electrical::WIRING_DROP_MATCH])],
    );
    package.modules[0].ports = ["top", "b6", "b7"]
        .map(|name| Port {
            name: name.into(),
            ..Default::default()
        })
        .to_vec();
    lines.retain(|line| line != "XC6_1 top b6 ccell");
    let mut calibrated = units_calibrated();
    calibrated.operating = Some(OperatingPoint::new(
        Default::default(),
        ["C6", "C7"]
            .iter()
            .map(|m| {
                (
                    m.to_string(),
                    [("a".to_string(), 1.0), ("b".to_string(), 0.0)].into(),
                )
            })
            .collect(),
        Vec::new(),
    ));
    let read = netlist_of(&strs(&lines));
    assert_eq!(
        compare_groups(
            &cards(&read),
            &package,
            &Pdk::default(),
            &Evidence::from(synthetic_sizes(&read)),
            &calibrated,
        )
        .unwrap_err(),
        Raised::new(
            MIRROR_ERROR,
            "C6+C7: C6's cards in the extracted netlist are 1, of its multiplier 2".to_string()
        )
    );
}

/// Whose each card is is found before the units' spread is asked for: the
/// planner asks for the unit that drops of owned cards read, none of drops
/// left unchecked as a point is missing, and refuses what the report
/// refuses.
#[test]
fn the_planner_asks_for_no_unit_of_drops_whose_cards_are_unowned() {
    let planned = |parallel: &Parallel| {
        let package = parallel.package();
        let read = netlist_of(&strs(&parallel.lines));
        let terminals = |of: &ByEnds| -> Vec<Terminals> {
            (of.iter())
                .map(|(device, values)| Terminals {
                    device: device.to_string(),
                    terminals: values.iter().map(|(t, _)| t.to_string()).collect(),
                    values: values.iter().map(|(_, v)| *v).collect(),
                    ..Default::default()
                })
                .collect()
        };
        let readings = SymmetryReadings {
            netlist: MessageField::some(read.clone()),
            has_operating_point: true,
            currents: terminals(&parallel.currents),
            voltages: terminals(&parallel.voltages),
            ..Default::default()
        };
        crate::report::plan_calibrations(
            &package,
            &Pdk::default(),
            &parallel.evidence(&package, &read),
            &readings,
        )
    };
    let unit = unit_of(&resistor_device("unit", "", "", "")).encode_to_vec();
    assert_eq!(
        planned(&Parallel::new()).unwrap(),
        [calibration::Request::Unit { device: unit }]
    );
    let mut no_point = Parallel::new();
    no_point.points.remove(1);
    assert_eq!(planned(&no_point).unwrap(), []);
    let mut outside = Parallel::new();
    outside.points[1].1 = 50_000;
    assert_eq!(planned(&outside).unwrap_err(), outside.drops().unwrap_err());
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
        &Evidence::from(synthetic_sizes(&read)),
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
    let found = compare_groups(
        &cards(&read),
        &package,
        pdk,
        &Evidence::from(sizes.clone()),
        &calibrated,
    )?;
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
