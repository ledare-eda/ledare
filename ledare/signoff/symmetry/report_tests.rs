// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The report held to what check.py's `report_of` wrote of the same
//! readings: its fields of the pairs' comparison and of the groups', and
//! what the spec says of its typical DC state.

use buffa::MessageField;
use symmetry_readings_rust_proto::ledare::symmetry_readings::{
    Card, Item, Netlist, Terminals, item,
};

use super::*;
use crate::groups::tests::{extracted, pair};

/// The pair's extracted netlist, its drains wired to their pins, outp's by
/// 1 ohm and outn's by 3, so that the pairs' resistances are compared on
/// every net and the drains' differ.
fn netlist() -> Netlist {
    let mut found = extracted();
    for line in ["R5 outp outp.n1 1", "R6 outn outn.n1 3"] {
        found.body.push(Item {
            item: Some(item::Item::Card(Box::new(Card {
                words: line.split(' ').map(String::from).collect(),
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    found
}

/// The readings of the pair's extracted netlist, of a block with a spec
/// that declares `state`, uncalibrated.
fn readings(state: Option<&str>) -> SymmetryReadings {
    SymmetryReadings {
        spec: true,
        typical_state: state.map(str::to_string),
        netlist: MessageField::some(netlist()),
        ..Default::default()
    }
}

fn pdk(name: &str) -> Pdk {
    Pdk {
        name: name.into(),
        ..Default::default()
    }
}

#[test]
fn a_pair_s_report_holds_both_comparisons() {
    let found = report(
        &pair(&[&["M2", "M1"]]),
        &pdk("gf180mcuD"),
        &Evidence::default(),
        &readings(Some("fed")),
        None,
    )
    .unwrap();
    assert_eq!(
        (found.cell.as_str(), found.pdk.as_str(), found.symmetric),
        ("top", "gf180mcuD", true)
    );
    assert_eq!(
        (
            found.typical_state.as_str(),
            found.no_operating_point.as_str()
        ),
        ("the DC state fed", "")
    );
    // The pairs': each comparison, its count, and the mismatch of the
    // drains' resistances to their pins, 1 ohm against 3.
    assert_eq!(found.compared, found.comparisons.len() as i64);
    assert!(found.compared > 0);
    assert_eq!(found.mismatches.len(), 1);
    let mismatch = &found.mismatches[0];
    assert_eq!(
        (
            mismatch.quantity.as_str(),
            mismatch.mirror.as_str(),
            mismatch.unit.as_str()
        ),
        (
            "resistance on outn between M2.d and the pin",
            "resistance on outp between M1.d and the pin",
            "ohm"
        )
    );
    assert_eq!((mismatch.value, mismatch.mirror_value), (3.0, 1.0));
    // What each is of, as the sign-off table's places name it.
    assert_eq!(
        (
            &mismatch.nets[..],
            &mismatch.devices[..],
            &mismatch.mirror_nets[..],
            &mismatch.mirror_devices[..]
        ),
        (
            &["outn".to_string()][..],
            &["M2".to_string()][..],
            &["outp".to_string()][..],
            &["M1".to_string()][..]
        )
    );
    let held = (found.comparisons.iter())
        .find(|c| c.quantity == mismatch.quantity)
        .unwrap();
    assert_eq!(
        (
            &held.nets,
            &held.devices,
            &held.mirror_nets,
            &held.mirror_devices
        ),
        (
            &mismatch.nets,
            &mismatch.devices,
            &mismatch.mirror_nets,
            &mismatch.mirror_devices
        )
    );
    // Every comparison names its nets and its image's.
    assert!((found.comparisons.iter()).all(|c| !c.nets.is_empty() && !c.mirror_nets.is_empty()));
    // The group's: its drops unchecked, uncalibrated, for the reason that
    // the spec gives; its coupling left to the pairs.
    let group = &found.groups[0];
    assert_eq!(
        (group.group.as_str(), group.level.as_str()),
        ("M1+M2", "custom")
    );
    assert_eq!(group.members, ["M1", "M2"]);
    let (drops, coupling) = (&group.rules[0], &group.rules[1]);
    assert_eq!(drops.rule, "wiring_drop_match");
    assert_eq!(
        drops.not_checked,
        "the block's spec declares DC states, but none was measured"
    );
    assert!(drops.worst.as_option().is_none() && drops.shortfalls.is_empty());
    assert_eq!((coupling.compared, coupling.covered), (0, 1));
}

#[test]
fn a_block_without_a_spec_records_no_state() {
    let mut given = readings(Some("fed"));
    given.spec = false;
    given.no_operating_point = Some("refused".into());
    let found = report(
        &pair(&[]),
        &pdk("gf180mcuD"),
        &Evidence::default(),
        &given,
        None,
    )
    .unwrap();
    assert_eq!(
        (
            found.typical_state.as_str(),
            found.no_operating_point.as_str()
        ),
        ("", "")
    );
    given.spec = true;
    given.typical_state = None;
    let found = report(
        &pair(&[]),
        &pdk("gf180mcuD"),
        &Evidence::default(),
        &given,
        None,
    )
    .unwrap();
    assert_eq!(
        (
            found.typical_state.as_str(),
            found.no_operating_point.as_str()
        ),
        ("", "refused")
    );
}

#[test]
fn a_shortfall_is_the_rule_s_worst_and_listed() {
    // At an operating point of a milliampere through each source: M2's
    // 9 mV against M1's 5 mV, beyond the limit of a tenth of 2 mV.
    let mut given = readings(Some("fed"));
    given.calibrated = true;
    given.has_operating_point = true;
    given.currents = ["M1", "M2"]
        .iter()
        .map(|m| Terminals {
            device: m.to_string(),
            terminals: vec!["d".into(), "s".into()],
            values: vec![1e-3, -1e-3],
            ..Default::default()
        })
        .collect();
    let unit = circuit_rust_proto::ledare::Mosfet {
        cell: "nfet".into(),
        fingers: 1,
        multiplier: 1,
        ..Default::default()
    };
    given.sigmas = vec![
        symmetry_readings_rust_proto::ledare::symmetry_readings::Sigma {
            unit: buffa::Message::encode_to_vec(&unit),
            amperes: 1e-3,
            sigma: 2e-3,
            ..Default::default()
        },
    ];
    let found = report(
        &pair(&[&["M1", "M2"]]),
        &pdk("gf180mcuD"),
        &Evidence::default(),
        &given,
        None,
    )
    .unwrap();
    let drops = &found.groups[0].rules[0];
    assert_eq!((drops.compared, drops.shortfalls.len()), (1, 1));
    assert_eq!((drops.finger_current, drops.unit_sigma), (1e-3, 2e-3));
    let worst = drops.worst.as_option().unwrap();
    assert_eq!(worst, &drops.shortfalls[0]);
    assert_eq!(
        (
            worst.net.as_str(),
            worst.member.as_str(),
            worst.other.as_str(),
            worst.unit.as_str()
        ),
        ("tail", "M1", "M2", "V")
    );
    assert!((worst.limit - 2e-4).abs() < 1e-15);
}

#[test]
fn refusals_come_in_check_py_s_order() {
    // The calibration's, after the pairs' comparison and before the
    // groups'.
    let mut given = readings(None);
    given.calibrated = true;
    given.currents = vec![Terminals {
        device: "M1".into(),
        terminals: vec!["d".into()],
        ..Default::default()
    }];
    assert_eq!(
        report(
            &pair(&[&["M1", "M2"]]),
            &pdk("gf180mcuD"),
            &Evidence::default(),
            &given,
            None
        ),
        Err(Raised::new(
            "ValueError",
            "zip() argument 2 is shorter than argument 1"
        ))
    );
    // The pairs' comparison's before the calibration's: a card of no words,
    // which the pairs read first.
    let mut empty = given.clone();
    if let Some(netlist) = empty.netlist.as_option_mut() {
        netlist.body.push(Item {
            item: Some(item::Item::Card(Box::default())),
            ..Default::default()
        });
    }
    assert_eq!(
        report(
            &pair(&[&["M1", "M2"]]),
            &pdk("gf180mcuD"),
            &Evidence::default(),
            &empty,
            None
        ),
        Err(Raised::new("IndexError", "tuple index out of range"))
    );
    // The symmetry intents' first, of a circuit without its top module.
    let mut package = pair(&[]);
    package.top = "missing".into();
    assert_eq!(
        report(
            &package,
            &pdk("gf180mcuD"),
            &Evidence::default(),
            &given,
            None
        )
        .unwrap_err()
        .class,
        "StopIteration"
    );
}

/// The requests that the Python planner collected through the report
/// program, a run for each (calibration.py's `plan`, until step 8 of
/// proposals/done/measurement_api.md): the matched groups' comparison alone
/// (`compared_groups`, as the program's `--plan` ran it) asked of the
/// answers so far until it asks for none, each request answered as `plan`
/// answered it, and kept the first time, by the key of `plan`'s sets: a
/// unit and a current equal to it (-0.0 is 0.0, and a NaN is no other's),
/// or a device.
fn asked_one_by_one(
    package: &Package,
    readings: &SymmetryReadings,
) -> Result<Vec<calibration::Request>, Raised> {
    use calibration::{ASKED, Asked, Asking, PassiveUnit, Request};
    let mut answers: Vec<Asked> = Vec::new();
    let mut found: Vec<Request> = Vec::new();
    loop {
        let given = InProcess {
            asking: Rc::new(Asking::new(answers.clone())),
            units: true,
        };
        let empty = Default::default();
        let read = cards::cards(readings.netlist.as_option().unwrap_or(&empty));
        match compared_groups(
            &read,
            package,
            &Pdk::default(),
            &Evidence::default(),
            readings,
            Some(&given),
            None,
        ) {
            Ok(_) => return Ok(found),
            Err(raised) if raised.class == ASKED => {}
            Err(raised) => return Err(raised),
        }
        let asked = given.asking.asked().expect("a request past the answers");
        let (request, answer) = match asked {
            Asked::Sigma { unit, amperes, .. } => (
                Request::Sigma {
                    unit: unit.clone(),
                    amperes,
                },
                Asked::Sigma {
                    unit,
                    amperes,
                    sigma: 1.0,
                },
            ),
            Asked::Unit { device, .. } => (
                Request::Unit {
                    device: device.clone(),
                },
                Asked::Unit {
                    device,
                    unit: PassiveUnit {
                        spread: 1.0,
                        value: 1.0,
                        resting: String::new(),
                    },
                },
            ),
        };
        let seen = found.iter().any(|kept| match (kept, &request) {
            (
                Request::Sigma { unit, amperes },
                Request::Sigma {
                    unit: asked,
                    amperes: at,
                },
            ) => unit == asked && amperes == at,
            (a, b) => a == b,
        });
        if !seen {
            found.push(request);
        }
        answers.push(answer);
    }
}

/// The readings of a matched group's extracted netlist at an operating
/// point of each member's drain current, as the planner builds them.
fn group_readings(netlist: Netlist, currents: &[(&str, f64)]) -> SymmetryReadings {
    SymmetryReadings {
        spec: true,
        typical_state: Some("fed".to_string()),
        has_operating_point: true,
        currents: currents
            .iter()
            .map(|&(member, amperes)| Terminals {
                device: member.to_string(),
                terminals: vec!["d".into()],
                values: vec![amperes],
                ..Default::default()
            })
            .collect(),
        netlist: MessageField::some(netlist),
        ..Default::default()
    }
}

/// `package`'s matched groups made `groups`, each asking for the same
/// drops, in their order.
fn regrouped(mut package: Package, groups: &[&[&str]]) -> Package {
    use circuit_rust_proto::ledare::{Intent, MatchGroup, intent, match_group, module};
    let Some(module::Body::Netlist(circuit)) = &mut package.modules[0].body else {
        panic!("the group's netlist");
    };
    circuit.intents = groups
        .iter()
        .map(|members| Intent {
            kind: Some(intent::Kind::Match(Box::new(MatchGroup {
                members: members.iter().map(|m| m.to_string()).collect(),
                electrical: vec![match_group::Electrical::WIRING_DROP_MATCH.into()],
                ..Default::default()
            }))),
            ..Default::default()
        })
        .collect();
    package
}

/// Replaces the planner's requests through symmetry_program.py's `planned`
/// (calibration.py's `plan`): one pass collects the requests that the
/// Python planner asked one by one, each once, in their order: of three
/// groups of members of one unit, two of them at the same current per
/// finger; and of the pair, whose drains' wiring the pairs' comparison
/// refuses, as the groups' comparison doesn't.
#[test]
fn one_pass_collects_the_requests_that_the_planner_asked_one_by_one() {
    let (package, netlist) =
        crate::groups::tests::group(&[("M1", 1, 1), ("M2", 1, 1), ("M3", 1, 1), ("M4", 2, 1)]);
    let package = regrouped(package, &[&["M3", "M4"], &["M1", "M2"], &["M1", "M3"]]);
    let readings = group_readings(
        netlist,
        &[("M1", 1e-3), ("M2", 1e-3), ("M3", 1e-3), ("M4", 4e-3)],
    );
    let collected =
        plan_calibrations(&package, &Pdk::default(), &Evidence::default(), &readings).unwrap();
    assert_eq!(collected, asked_one_by_one(&package, &readings).unwrap());
    // Two requests of the one unit: M3 and M4's current per finger, and
    // M1 and M2's, which M1 and M3's repeats.
    assert_eq!(collected.len(), 2, "{collected:?}");
    let units: Vec<_> = collected.iter().map(unit_of).collect();
    assert_eq!(units[0], units[1]);
    assert_eq!((units[0].fingers, units[0].multiplier), (1, 1));
    assert!(matches!(
        collected[1],
        calibration::Request::Sigma { amperes, .. } if amperes == 1e-3
    ));
    // The pair: its drains' wiring the report's to refuse, not the plan's.
    let mut pair_readings = readings_of_pair();
    pair_readings.has_operating_point = true;
    pair_readings.currents = ["M1", "M2"]
        .iter()
        .map(|m| Terminals {
            device: m.to_string(),
            terminals: vec!["d".into(), "s".into()],
            values: vec![1e-3, -1e-3],
            ..Default::default()
        })
        .collect();
    let package = pair(&[&["M1", "M2"]]);
    let planned = plan_calibrations(
        &package,
        &Pdk::default(),
        &Evidence::default(),
        &pair_readings,
    );
    assert_eq!(planned, asked_one_by_one(&package, &pair_readings));
    assert_eq!(planned.map(|found| found.len()), Ok(1));
}

fn readings_of_pair() -> SymmetryReadings {
    readings(Some("fed"))
}

/// A collected calibration answers as calibration.py's `plan` answered,
/// keeps each request once, the first asked, by the unit and a current
/// equal to it (-0.0 is 0.0, a NaN no other's), or by the device, and
/// refuses as `asked` refuses.
#[test]
fn a_collected_calibration_answers_as_the_planner_did() {
    use calibration::{Collecting, PassiveUnit, Request};
    let collecting = Rc::new(Collecting::default());
    let mut given = readings(Some("fed"));
    given.has_operating_point = true;
    let calibrated = calibration::collecting(&given, &collecting).unwrap();
    let operating = calibrated.operating.as_ref().unwrap();
    let units = calibrated.units.as_ref().unwrap();
    let unit = circuit_rust_proto::ledare::Mosfet {
        cell: "nfet".into(),
        fingers: 1,
        multiplier: 1,
        ..Default::default()
    };
    let other = circuit_rust_proto::ledare::Mosfet {
        cell: "pfet".into(),
        ..unit.clone()
    };
    let device = circuit_rust_proto::ledare::Device {
        name: "R1".into(),
        ..Default::default()
    };
    for (asked, amperes) in [
        (&unit, -0.0),
        (&unit, 0.0),
        (&other, 0.0),
        (&unit, f64::NAN),
        (&unit, f64::NAN),
        (&unit, 1e-3),
        (&unit, -0.0),
    ] {
        assert_eq!(operating.unit_sigma(asked, amperes), Ok(1.0));
    }
    for _ in 0..2 {
        assert_eq!(
            units.of(&device),
            Ok(PassiveUnit {
                spread: 1.0,
                value: 1.0,
                resting: String::new(),
            })
        );
    }
    let key = |mosfet: &circuit_rust_proto::ledare::Mosfet| buffa::Message::encode_to_vec(mosfet);
    let found = collecting.requests();
    assert_eq!(found.len(), 6);
    assert_eq!(
        found[0],
        Request::Sigma {
            unit: key(&unit),
            amperes: -0.0
        }
    );
    assert!(matches!(&found[0], Request::Sigma { amperes, .. } if amperes.is_sign_negative()));
    assert_eq!(
        found[1],
        Request::Sigma {
            unit: key(&other),
            amperes: 0.0
        }
    );
    // Each NaN its own request, of the unit asked, the fixture's MOSFET.
    let asked = key(&unit);
    for nan in &found[2..4] {
        assert!(
            matches!(nan, Request::Sigma { unit, amperes } if *unit == asked && amperes.is_nan()),
            "{nan:?}"
        );
    }
    assert_eq!(
        found[4..],
        [
            Request::Sigma {
                unit: key(&unit),
                amperes: 1e-3
            },
            Request::Unit {
                device: buffa::Message::encode_to_vec(&device)
            },
        ]
    );
    // Its refusals are `asked`'s: a device's terminals and values unpaired.
    let mut unpaired = given.clone();
    unpaired.currents = vec![Terminals {
        device: "M1".into(),
        terminals: vec!["d".into()],
        ..Default::default()
    }];
    assert_eq!(
        calibration::collecting(&unpaired, &collecting).err(),
        Some(Raised::new(
            "ValueError",
            "zip() argument 2 is shorter than argument 1"
        ))
    );
    assert_eq!(
        plan_calibrations(
            &pair(&[&["M1", "M2"]]),
            &Pdk::default(),
            &Evidence::default(),
            &unpaired
        ),
        Err(Raised::new(
            "ValueError",
            "zip() argument 2 is shorter than argument 1"
        ))
    );
}

#[test]
fn coupling_placement_report_bytes_are_deterministic_across_runs_and_card_orders() {
    use buffa::Message as _;

    let card = |line: &str| Item {
        item: Some(item::Item::Card(Box::new(Card {
            words: line.split(' ').map(String::from).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let build = |cap_lines: &[&str]| -> SymmetryReadings {
        let mut net = netlist();
        // Extend `tail` with a chain of subnodes so coupling sums span many
        // attachment nodes with non-power-of-two femtofarad weights whose
        // floating-point sum depends on iteration order if unsorted.
        for line in [
            "R10 tail.n1 tail.n3 1.1",
            "R11 tail.n3 tail.n4 1.3",
            "R12 tail.n4 tail.n5 1.7",
            "R13 tail.n5 tail.n6 1.9",
            "R14 tail.n6 tail.n7 2.3",
            "R15 tail.n7 tail.n8 2.9",
            "R16 tail.n8 tail.n9 3.1",
            "R17 tail.n9 tail.n2 3.7",
        ] {
            net.body.push(card(line));
        }
        for line in cap_lines {
            net.body.push(card(line));
        }
        SymmetryReadings {
            spec: true,
            typical_state: Some("fed".to_string()),
            netlist: MessageField::some(net),
            ..Default::default()
        }
    };

    let caps = [
        "C10 tail.n3 vss 0.11f",
        "C11 tail.n4 vss 0.13f",
        "C12 tail.n5 vss 0.17f",
        "C13 tail.n6 vss 0.19f",
        "C14 tail.n7 vss 0.23f",
        "C15 tail.n8 vss 0.29f",
        "C16 tail.n9 vss 0.31f",
        "C17 tail.n3 vss 0.37f",
        "C18 tail.n5 vss 0.41f",
    ];
    let pkg = pair(&[&["M2", "M1"]]);
    let pdk = pdk("gf180mcuD");
    let evidence = Evidence::default();
    let given = build(&caps);

    let first = report(&pkg, &pdk, &evidence, &given, None).unwrap();
    assert!(!first.coupling_placements.is_empty());
    let first_bytes = first.encode_to_vec();
    for _ in 0..20 {
        let again = report(&pkg, &pdk, &evidence, &given, None).unwrap();
        assert_eq!(again.encode_to_vec(), first_bytes);
    }

    // Reordering the coupling cards must leave every CouplingPlacement entry
    // bit-for-bit identical.
    let cp_bytes = |rep: &SymmetryReport| -> Vec<Vec<u8>> {
        rep.coupling_placements
            .iter()
            .map(|p| p.encode_to_vec())
            .collect()
    };
    let expected_cp = cp_bytes(&first);
    let reversed: Vec<&str> = caps.iter().copied().rev().collect();
    let interleaved = [
        caps[4], caps[0], caps[8], caps[2], caps[6], caps[1], caps[7], caps[3], caps[5],
    ];
    for permuted in [&reversed[..], &interleaved[..]] {
        let rep = report(&pkg, &pdk, &evidence, &build(permuted), None).unwrap();
        assert_eq!(cp_bytes(&rep), expected_cp);
    }
}

/// The unit that a collected sigma request is of.
fn unit_of(request: &calibration::Request) -> circuit_rust_proto::ledare::Mosfet {
    match request {
        calibration::Request::Sigma { unit, .. } => {
            buffa::Message::decode_from_slice(unit).expect("a unit's bytes")
        }
        calibration::Request::Unit { .. } => panic!("a sigma's request"),
    }
}
