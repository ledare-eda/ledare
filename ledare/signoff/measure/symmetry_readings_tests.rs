// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! symmetry_readings.rs's tests, each naming the Python case that it
//! replaces: calibration_test.py's reduction cases, operating_point_test.py's
//! reduction in sample order, and symmetry_readings_test.py's readings and
//! read.py's order of refusals (the readings' program's own, the order of
//! its files, are read_tests.rs's). Every result is asserted whole, and
//! every refusal by its class and words, each on a copy of a whole input
//! modified so.

use std::collections::BTreeMap;

use buffa::{Message, MessageField};
use calibration_rust_proto::ledare::calibration_batch::Difference;
use calibration_rust_proto::ledare::calibration_plan::Calibration as Requested;
use calibration_rust_proto::ledare::{CalibrationBatch, CalibrationPlan, CalibrationState};
use circuit_rust_proto::ledare::match_group::Electrical;
use circuit_rust_proto::ledare::{Device, Mosfet, Package, PdkResistor, device};
use preparation_rust_proto::ledare::spec::{Preparation, PreparedInvocation, WorkflowState};
use spec_decode::stages::Stages;
use symmetry_readings_rust_proto::ledare::SymmetryReadings;
use symmetry_readings_rust_proto::ledare::symmetry_readings::{Sigma, Terminals, Unit};

use super::{PassiveUnit, Reduced, calibration_part, reduce, written};
use crate::symmetry_plan::{
    BENCH, Calibration, STATE, declared_part, identity_digest, measured, netlist_part, plan_digest,
    state_bytes,
};
use crate::symmetry_testing::{
    Hooks, a_sample_a_session, array, bank, cells, given, lower, operating_point, pdk,
    unit_of_member, words,
};
use signoff_prepared::Process;
use signoff_prepared::{Fault, Measurement};

/// calibration_test.py's plan of the bank on `pdk`: one unit at 5 uA, 19
/// samples, its operating point measured.
fn bank_plan(pdk: &Process) -> (Package, String, CalibrationPlan) {
    let (bank, spice) = bank(pdk);
    let plan = CalibrationPlan {
        identity_digest: identity_digest(
            pdk,
            &bank,
            &crate::symmetry_testing::bound_extraction(pdk, &bank, &spice),
            None,
        ),
        samples: 19,
        has_operating_point: true,
        calibrations: vec![Requested {
            unit: MessageField::some(unit_of_member(pdk, 2000)),
            amperes: 5e-6,
            ..Default::default()
        }],
        ..Default::default()
    };
    (bank, spice, plan)
}

/// `plan`'s samples measured in `count` batches, as calibration.py's
/// `batch` dealt them, each session its owner's, sample k's difference k^2
/// * 10 uV, of `pdk`'s sessions of one sample.
fn batches(plan: &CalibrationPlan, count: u32) -> Vec<CalibrationBatch> {
    let mut found: Vec<CalibrationBatch> = (0..count)
        .map(|index| CalibrationBatch {
            plan_digest: plan_digest(plan),
            batch_index: index,
            batch_count: count,
            ..Default::default()
        })
        .collect();
    for index in 0..plan.calibrations.len() as u32 {
        for sample in 1..=plan.samples {
            let owner = (index * plan.samples + sample - 1) % count;
            found[owner as usize].differences.push(Difference {
                calibration_index: index,
                sample,
                volts: f64::from(sample * sample) * 1e-5,
                ..Default::default()
            });
        }
    }
    found
}

/// A modification of batches, of a case that the reduction refuses.
type Modify = Box<dyn Fn(&mut Vec<CalibrationBatch>)>;

/// Replaces calibration_test.py's
/// `test_incomplete_stale_and_misassigned_samples_fail`: a batch missing or
/// given twice, a sample missing, given twice, past the population or in
/// another batch's session, a batch of another plan, and a plan of another
/// circuit, each refused in its words; and the reduction's other refusals,
/// no batch, a batch of other coordinates, and MOSFET units without an
/// operating point.
#[test]
fn incomplete_stale_and_misassigned_samples_fail() {
    let pdk = a_sample_a_session(&pdk("gf180mcuD"));
    let (bank, spice, plan) = bank_plan(&pdk);
    let reduced = |plan: &CalibrationPlan, given: &[CalibrationBatch]| {
        reduce(
            plan,
            given,
            &pdk,
            &bank,
            &crate::symmetry_testing::bound_extraction(&pdk, &bank, &spice),
            None,
        )
        .err()
        .map(|fault| {
            let (class, said) = words(&fault);
            (class.to_string(), said.to_string())
        })
    };
    let refused = |words: &str| Some(("ValueError".to_string(), words.to_string()));
    assert_eq!(reduced(&plan, &batches(&plan, 3)), None);
    let cases: Vec<(&str, Modify)> = vec![
        ("missing calibration batches", Box::new(|b| drop(b.pop()))),
        (
            "duplicate calibration batch",
            Box::new(|b| {
                let first = b[0].clone();
                b.push(first);
            }),
        ),
        (
            "missing calibration samples",
            Box::new(|b| drop(b[0].differences.remove(0))),
        ),
        (
            "duplicate or misassigned calibration sample",
            Box::new(|b| {
                let first = b[0].differences[0].clone();
                b[0].differences.push(first);
            }),
        ),
        (
            "calibration batch belongs to another plan",
            Box::new(|b| b[0].plan_digest = b"stale".to_vec()),
        ),
        (
            "duplicate or misassigned calibration sample",
            Box::new(|b| {
                let other = b[1].differences[0].clone();
                b[0].differences.push(other);
            }),
        ),
        (
            "unexpected calibration sample",
            Box::new(|b| b[0].differences[0].sample = 20),
        ),
        (
            "inconsistent calibration batch coordinates",
            Box::new(|b| b[1].batch_count = 4),
        ),
        (
            "invalid calibration plan or missing batches",
            Box::new(|b| b.clear()),
        ),
    ];
    for (words, modify) in cases {
        let mut given = batches(&plan, 3);
        modify(&mut given);
        assert_eq!(reduced(&plan, &given), refused(words), "{words}");
    }
    // Of another circuit's extracted netlist.
    assert_eq!(
        reduce(
            &plan,
            &batches(&plan, 3),
            &pdk,
            &bank,
            b"another extraction",
            None
        )
        .err()
        .map(|fault| words(&fault).1.to_string()),
        Some(
            "calibration plan belongs to another PDK, circuit, extraction or layout's cells"
                .to_string()
        )
    );
    // MOSFET units without an operating point.
    let unmeasured = CalibrationPlan {
        has_operating_point: false,
        ..plan.clone()
    };
    assert_eq!(
        reduced(&unmeasured, &batches(&unmeasured, 1)),
        refused("calibration data without an operating point")
    );
}

/// Sample k's difference, 1/k thousandths, whose spread's bits, of 19
/// samples, differ where they are summed in the reverse order.
fn harmonic(sample: u32) -> f64 {
    1e-3 / f64::from(sample)
}

/// Replaces operating_point_test.py's `CalibrationSchedulingTest`'s
/// reduction in sample order, and calibration_test.py's reduction of a
/// MOSFET unit's: the spread of the population in sample order 1..n,
/// whatever the order of the batch's differences, every bit the same, of
/// differences whose spread in the reverse order has other bits.
#[test]
fn the_reduction_is_in_sample_order() {
    let pdk = a_sample_a_session(&pdk("gf180mcuD"));
    let (bank, spice, plan) = bank_plan(&pdk);
    let mut given = batches(&plan, 1);
    for difference in &mut given[0].differences {
        difference.volts = harmonic(difference.sample);
    }
    let ordered = reduce(
        &plan,
        &given,
        &pdk,
        &bank,
        &crate::symmetry_testing::bound_extraction(&pdk, &bank, &spice),
        None,
    )
    .unwrap();
    given[0].differences.reverse();
    let reversed = reduce(
        &plan,
        &given,
        &pdk,
        &bank,
        &crate::symmetry_testing::bound_extraction(&pdk, &bank, &spice),
        None,
    )
    .unwrap();
    let volts: Vec<f64> = (1..=19).map(harmonic).collect();
    let backwards: Vec<f64> = volts.iter().rev().copied().collect();
    assert_ne!(
        lower(&volts, "V").to_bits(),
        lower(&backwards, "V").to_bits()
    );
    let expected = Reduced {
        has_operating_point: true,
        sigmas: vec![(
            (unit_of_member(&pdk, 2000).encode_to_vec(), 5e-6),
            lower(&volts, "V"),
        )],
        ..Default::default()
    };
    assert_eq!(ordered, expected);
    assert_eq!(
        reversed.sigmas[0].1.to_bits(),
        expected.sigmas[0].1.to_bits()
    );
}

/// A MIM capacitor's value in each of 19 samples, about 28 fF, 1 % apart
/// (28 fF (1 + sin(7 k) / 100), as Python writes them), whose compensated
/// sum, Python's `sum`, differs from their sum left to right, from it right
/// to left, and from numpy's pairwise sum.
const VALUES: [f64; 19] = [
    2.8183956247641257e-14,
    2.8277370059594564e-14,
    2.8234263578790095e-14,
    2.80758536207262e-14,
    2.788010885254108e-14,
    2.774337396658362e-14,
    2.7732949257227348e-14,
    2.7853965719415667e-14,
    2.8046859596084784e-14,
    2.8216689390836208e-14,
    2.8279865644402607e-14,
    2.820529328962052e-14,
    2.8029676503290323e-14,
    2.7839453075842683e-14,
    2.7728250120609504e-14,
    2.7750801230777288e-14,
    2.7896006851597337e-14,
    2.8092397431188658e-14,
    2.824331041173999e-14,
];

/// Replaces calibration_test.py's
/// `test_capacitors_units_without_an_operating_point`'s reduction: a
/// passive unit's spread, the lower bound of its relative differences',
/// and its mean value, Python's `sum` over the samples in sample order,
/// with what the spread rests on; of values whose mean another sum or the
/// reverse order would give other bits of, whatever the order of the
/// batch's differences.
#[test]
fn a_passive_units_spread_and_value() {
    let pdk = pdk("gf180mcuD");
    let both = [
        Electrical::WIRING_DROP_MATCH,
        Electrical::EQUAL_COUPLING_PER_UNIT,
    ];
    let (array, spice) = array(&pdk, &both);
    let unit = Device {
        name: "unit".to_string(),
        ..Default::default()
    };
    let plan = CalibrationPlan {
        identity_digest: identity_digest(
            &pdk,
            &array,
            &crate::symmetry_testing::bound_extraction(&pdk, &array, &spice),
            None,
        ),
        samples: 19,
        calibrations: vec![Requested {
            passive: MessageField::some(unit.clone()),
            resting: "with the `mim` mismatch".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut batch = CalibrationBatch {
        plan_digest: plan_digest(&plan),
        batch_count: 1,
        differences: (1..=19u32)
            .map(|k| Difference {
                calibration_index: 0,
                sample: k,
                relative: harmonic(k),
                value: VALUES[k as usize - 1],
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let mean = expectations::statistics::builtin_sum(&VALUES) / 19.0;
    let backwards: Vec<f64> = VALUES.iter().rev().copied().collect();
    let left_to_right = VALUES.iter().fold(0.0, |total, value| total + value);
    let right_to_left = backwards.iter().fold(0.0, |total, value| total + value);
    for other in [
        left_to_right,
        right_to_left,
        expectations::statistics::sum(&VALUES),
        expectations::statistics::sum(&backwards),
    ] {
        assert_ne!((other / 19.0).to_bits(), mean.to_bits());
    }
    let relative: Vec<f64> = (1..=19).map(harmonic).collect();
    let relative_backwards: Vec<f64> = relative.iter().rev().copied().collect();
    assert_ne!(
        lower(&relative, "1").to_bits(),
        lower(&relative_backwards, "1").to_bits()
    );
    let expected = Reduced {
        units: vec![(
            unit.encode_to_vec(),
            PassiveUnit {
                spread: lower(&relative, "1"),
                value: mean,
                resting: "with the `mim` mismatch".to_string(),
            },
        )],
        ..Default::default()
    };
    assert_eq!(
        reduce(
            &plan,
            std::slice::from_ref(&batch),
            &pdk,
            &array,
            &crate::symmetry_testing::bound_extraction(&pdk, &array, &spice),
            None
        )
        .unwrap(),
        expected
    );
    batch.differences.reverse();
    assert_eq!(
        reduce(
            &plan,
            &[batch],
            &pdk,
            &array,
            &crate::symmetry_testing::bound_extraction(&pdk, &array, &spice),
            None
        )
        .unwrap(),
        expected
    );
}

/// Replaces symmetry_readings_test.py's `CalibrationTest
/// .test_the_calibration_through_its_file` and `OrderTest`: the
/// calibration as the readings record it, each device and terminal by its
/// name, sorted, every double's bits kept, each unit's spread in the plan's
/// order.
#[test]
fn the_calibration_as_the_readings_record_it() {
    let unit = Mosfet {
        finger_width_nm: 1000,
        length_nm: 500,
        fingers: 2,
        ..Default::default()
    };
    let resistor = Device {
        name: "R1".to_string(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            cell: "ppolyf_u_1k".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let terminals = |pairs: &[(&str, f64)]| -> BTreeMap<String, f64> {
        pairs.iter().map(|(t, v)| (t.to_string(), *v)).collect()
    };
    let found = Reduced {
        has_operating_point: true,
        currents: [
            ("M2".to_string(), terminals(&[("s", 1e-300), ("d", 5e-6)])),
            ("M1".to_string(), terminals(&[("d", 5e-6), ("s", -5e-6)])),
            ("M0".to_string(), BTreeMap::new()),
        ]
        .into(),
        voltages: [("M2".to_string(), terminals(&[("d", 1.0 / 3.0)]))].into(),
        sigmas: vec![((unit.encode_to_vec(), 5e-6), 2f64.powi(-1074))],
        units: vec![(
            resistor.encode_to_vec(),
            PassiveUnit {
                spread: 0.1 + 0.2,
                value: 1e3 / 3.0,
                resting: "with Ledare's estimate".to_string(),
            },
        )],
    };
    let mut readings = SymmetryReadings::default();
    calibration_part(&found, &mut readings);
    let recorded = |device: &str, names: &[&str], values: &[f64]| Terminals {
        device: device.to_string(),
        terminals: names.iter().map(|n| n.to_string()).collect(),
        values: values.to_vec(),
        ..Default::default()
    };
    assert_eq!(
        readings,
        SymmetryReadings {
            calibrated: true,
            has_operating_point: true,
            currents: vec![
                recorded("M0", &[], &[]),
                recorded("M1", &["d", "s"], &[5e-6, -5e-6]),
                recorded("M2", &["d", "s"], &[5e-6, 1e-300]),
            ],
            voltages: vec![recorded("M2", &["d"], &[1.0 / 3.0])],
            sigmas: vec![Sigma {
                unit: unit.encode_to_vec(),
                amperes: 5e-6,
                sigma: 2f64.powi(-1074),
                ..Default::default()
            }],
            units: vec![Unit {
                device: resistor.encode_to_vec(),
                spread: 0.1 + 0.2,
                value: 1e3 / 3.0,
                resting: "with Ledare's estimate".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }
    );
    // The report's calibration reads them back, each bit kept.
    let calibrated = signoff_symmetry::calibration::calibrated(
        &SymmetryReadings::decode_from_slice(&readings.encode_to_vec()).unwrap(),
    )
    .unwrap();
    let operating = calibrated.operating.unwrap();
    assert_eq!(
        operating.unit_sigma(&unit, 5e-6).unwrap().to_bits(),
        2f64.powi(-1074).to_bits()
    );
    assert_eq!(operating.currents["M2"]["s"].to_bits(), 1e-300f64.to_bits());
}

/// Replaces symmetry_readings_test.py's `DeclaredTest
/// .test_as_operating_point_says_it`: what the spec says of its typical DC
/// state, of a block without a spec, of one that refuses DC states and of
/// one that declares one, and why the drops go unchecked so.
#[test]
fn the_specs_declarations_as_the_readings_record_them() {
    let (bank, _) = bank(&pdk("gf180mcuD"));
    let refusing = Hooks::unbiased("a fixture that has none");
    let declaring = Hooks::typical("fed", bank);
    for (declared, typical, reason, without) in [
        (
            None,
            None,
            None,
            "the block has no spec, which would declare its DC states",
        ),
        (
            Some(&refusing.declared),
            None,
            Some("a fixture that has none"),
            "the block's spec refuses DC states: a fixture that has none",
        ),
        (
            Some(&declaring.declared),
            Some("fed"),
            None,
            "the block's spec declares DC states, but none was measured",
        ),
    ] {
        let mut found = SymmetryReadings::default();
        declared_part(declared, &mut found);
        assert_eq!(
            found,
            SymmetryReadings {
                spec: declared.is_some(),
                typical_state: typical.map(str::to_string),
                no_operating_point: reason.map(str::to_string),
                ..Default::default()
            }
        );
        assert_eq!(
            signoff_symmetry::calibration::drops_unchecked(
                found.spec,
                found.no_operating_point.as_deref()
            ),
            without
        );
    }
}

/// As Magic extracts a block on gf180mcuD: comments before the subcircuit, a
/// `.subckt` card on two lines, cards with end comments and a comment between
/// them, and a comment after `.ends` (symmetry_readings_test.py's
/// `_EXTRACTED`).
const EXTRACTED: &str = "\
* ledare: extracted from the GDS with sha256 5c1e
* NGSPICE file created from dut.ext - technology: gf180mcuD
* ledare: device X0 at 0 0

.subckt dut a y vdd
+ vss b0
X0 y a.t1 vss vss nfet_03v3 ad=0.26p pd=1.52u w=1u l=0.5u nrd=0.164556 sa=6.56e-06
R0 a a.t1 2.0
* between the cards
C1 XX1.mid vss 0.0597004f ; **FLOATING
C2 y vss 1.2e-05f
.ends
* after it
";

/// Replaces symmetry_readings_test.py's `NetlistTest
/// .test_the_netlist_through_its_file`: the netlist as the readings record
/// it, each card's words, line and comment, and each comment line, of the
/// extraction's typed result, as its card writer writes its text: the
/// marks of its fields first.
#[test]
fn the_netlist_as_the_readings_record_it() {
    let pdk = pdk("gf180mcuD");
    let cards = crate::symmetry_testing::cards(&pdk.descriptor.name);
    let vocabulary =
        magic_netlist::vocabulary(Some((&pdk.descriptor, &cards.mosfet_parameters[..]))).unwrap();
    let message = extraction_testing::extraction(EXTRACTED, &vocabulary, None).unwrap();
    let found = netlist_part(&extraction_cards::spice(&message).unwrap());
    assert_eq!(found.subckt, "dut");
    assert_eq!(found.pins, ["a", "y", "vdd", "vss", "b0"]);
    assert_eq!(found.widths, [3, 2]);
    // The marks of its GDS, its device and its own fill, then Magic's
    // comment and the blank line.
    assert_eq!(found.head.len(), 5);
    assert_eq!(found.ends, [".ends"]);
    assert_eq!(found.tail, ["* after it", ""]);
    use symmetry_readings_rust_proto::ledare::symmetry_readings::item::Item;
    let lines: Vec<String> = found
        .body
        .iter()
        .map(|item| match &item.item {
            Some(Item::Card(card)) => format!("{} {} {}", card.line, card.words[0], card.comment),
            Some(Item::Comment(comment)) => comment.clone(),
            None => panic!("an item"),
        })
        .collect();
    assert_eq!(
        lines,
        [
            "8 X0 ",
            "9 R0 ",
            "* between the cards",
            "11 C1  ; **FLOATING",
            "12 C2 ",
        ]
    );
}

/// The calibration of the bank on gf180mcuD, extracted as `spice`, whose
/// spec declares the typical DC state, and its pool's terminal plan, whose
/// one invocation is done in `state`.
fn terminal(spice: &str, state: &CalibrationState) -> (Calibration, Preparation) {
    let pdk = pdk("gf180mcuD");
    let (bank, _) = bank(&pdk);
    let calibration = Calibration::of(
        &given(&pdk, &bank, spice, vec![]),
        pdk,
        bank.clone(),
        Some(Box::new(Hooks::typical("biased", bank))),
        2,
    )
    .unwrap();
    let planned = Preparation {
        identity: calibration.identity.clone(),
        invocations: vec![PreparedInvocation {
            id: BENCH.to_string(),
            complete: true,
            state: MessageField::some(WorkflowState {
                type_name: STATE.to_string(),
                payload: state_bytes(state),
                ..Default::default()
            }),
            stages: 3,
            ..Default::default()
        }],
        ..Default::default()
    };
    (calibration, planned)
}

/// A pool's terminal plan, prepared of the bank's cells with a unit of
/// `prepared`, is refused by the readings of the same circuit and
/// extraction whose cells give it to `read`, or that are given none.
#[test]
fn a_plan_of_other_cells_is_another_pools() {
    let pdk = pdk("gf180mcuD");
    let (bank, spice) = bank(&pdk);
    let of = |owner: Option<&str>| {
        let mut found = given(&pdk, &bank, &spice, vec![]);
        found.cells = owner.map(|owner| cells(&bank, &pdk, &[(owner, [0, 0, 350, 5000])]));
        Calibration::of(
            &found,
            pdk.clone(),
            bank.clone(),
            Some(Box::new(Hooks::typical("biased", bank.clone()))),
            2,
        )
        .unwrap()
    };
    let prepared = of(Some("R1"));
    let planned = Preparation {
        identity: prepared.identity.clone(),
        ..Default::default()
    };
    for read in [of(Some("R2")), of(None)] {
        assert_eq!(
            words(&written_of(&read, &spice, &planned).err().unwrap()),
            (
                "ValueError",
                "prepared measurements belong to another circuit or population"
            )
        );
    }
}

/// What `written` gives of `calibration` and `planned`, of no results.
fn written_of(
    calibration: &Calibration,
    spice: &str,
    planned: &Preparation,
) -> Result<SymmetryReadings, Fault> {
    written(
        calibration,
        &given(&calibration.pdk, &calibration.package, spice, vec![]),
        planned,
        &no_stages(),
    )
}

/// A pool of no stage, of a plan that simulated nothing.
fn no_stages() -> Stages {
    // SAFETY: no directory, which nothing writes.
    unsafe { Stages::new(Vec::new(), Vec::new(), Vec::new()) }.expect("no stages")
}

/// Replaces symmetry_readings_test.py's `ErrorOrderTest
/// .test_a_calibration_refused_before_the_netlist_is_parsed`: a bound
/// calibration that lacks a sample is refused, as the reduction refuses it;
/// and a plan of another pool, or not done, refused before it. The
/// extraction's typed result is of a netlist that the grammar read, which
/// the readings no longer parse.
#[test]
fn a_calibration_is_refused_as_the_reduction_refuses_it() {
    let pdk = pdk("gf180mcuD");
    let (bank, spice) = bank(&pdk);
    let plan = CalibrationPlan {
        identity_digest: identity_digest(
            &pdk,
            &bank,
            &crate::symmetry_testing::bound_extraction(&pdk, &bank, &spice),
            None,
        ),
        samples: 2,
        has_operating_point: true,
        calibrations: vec![Requested::default()],
        ..Default::default()
    };
    let batch = CalibrationBatch {
        plan_digest: plan_digest(&plan),
        batch_count: 1,
        ..Default::default()
    };
    let state = CalibrationState {
        phase: 3,
        plan: MessageField::some(plan.clone()),
        batch: MessageField::some(batch),
        ..Default::default()
    };
    let (calibration, planned) = terminal(&spice, &state);
    assert_eq!(
        words(&written_of(&calibration, &spice, &planned).err().unwrap()),
        ("ValueError", "missing calibration samples")
    );
    // A plan of another pool, and one not done, before the calibration.
    let (calibration, mut planned) = terminal(&spice, &state);
    planned.identity = "another".to_string();
    assert_eq!(
        words(&written_of(&calibration, &spice, &planned).err().unwrap()),
        (
            "ValueError",
            "prepared measurements belong to another circuit or population"
        )
    );
    let (calibration, mut planned) = terminal(&spice, &state);
    planned.invocations[0].complete = false;
    assert_eq!(
        words(&written_of(&calibration, &spice, &planned).err().unwrap()),
        (
            "ValueError",
            "a multistage measurement exceeded its allocated stages"
        )
    );
    let (calibration, mut planned) = terminal(&spice, &state);
    planned.invocations.clear();
    assert_eq!(
        words(&written_of(&calibration, &spice, &planned).err().unwrap()),
        (
            "ValueError",
            "prepared measurements have incomplete or duplicate invocation coverage"
        )
    );
}

/// Replaces symmetry_readings_test.py's `ErrorOrderTest
/// .test_the_intents_refused_before_the_netlist_is_parsed`: a circuit whose
/// symmetric pair is a device paired with itself is refused before the
/// readings are written; without the pair, they are.
#[test]
fn the_intents_are_refused_before_the_readings_are_written() {
    let pdk = pdk("gf180mcuD");
    let spice = "* ledare: extracted from the GDS with sha256 123\n\
                 .subckt dut a b\nR0 a b 4700\n.ends\n";
    let paired = Package {
        top: "dut".to_string(),
        modules: vec![crate::symmetry_testing::block(
            "dut",
            ["a", "b"]
                .map(|name| {
                    crate::symmetry_testing::port_of(
                        name,
                        circuit_rust_proto::ledare::port::Direction::INOUT,
                        circuit_rust_proto::ledare::port::Role::SIGNAL,
                    )
                })
                .to_vec(),
            &[],
            vec![],
            vec![],
            vec![circuit_rust_proto::ledare::Intent {
                kind: Some(circuit_rust_proto::ledare::intent::Kind::Symmetry(
                    Box::new(circuit_rust_proto::ledare::SymmetryPair {
                        a: "M1".to_string(),
                        b: "M1".to_string(),
                        ..Default::default()
                    }),
                )),
                ..Default::default()
            }],
        )],
        ..Default::default()
    };
    let mut unpaired = paired.clone();
    if let Some(circuit_rust_proto::ledare::module::Body::Netlist(netlist)) =
        &mut unpaired.modules[0].body
    {
        netlist.intents.clear();
    }
    for (package, refused) in [
        (
            &paired,
            Some(("SymmetryError", "dut: M1 is paired with itself")),
        ),
        (&unpaired, None),
    ] {
        let calibration = Calibration::new(
            &given(&pdk, package, spice, vec![]),
            pdk.clone(),
            package.clone(),
        )
        .unwrap();
        assert_eq!(calibration.ids(), Vec::<String>::new());
        let planned = Preparation {
            identity: calibration.identity.clone(),
            ..Default::default()
        };
        let found = written_of(&calibration, spice, &planned);
        match refused {
            Some((class, said)) => {
                let refused = found.err().unwrap();
                assert_eq!(words(&refused), (class, said));
            }
            None => assert!(found.is_ok()),
        }
    }
}

/// Replaces calibration_test.py's phase-2 reading (`_CalibrationBench
/// ._advance`): each sample's difference of its session's operating point,
/// a MOSFET's units' gate voltages', a resistor's units' relative
/// difference and mean, by the current of a 1 V source; a population that
/// isn't whole refused.
#[test]
fn each_samples_difference_is_read_of_its_session() {
    let pdk = pdk("gf180mcuD");
    let resistor = Device {
        name: "unit".to_string(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            cell: "ppolyf_u_1k".to_string(),
            device_class: "poly_high".to_string(),
            width_nm: 1000,
            length_nm: 6000,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let plan = CalibrationPlan {
        samples: 2,
        calibrations: vec![
            Requested {
                unit: MessageField::some(unit_of_member(&pdk, 2000)),
                amperes: 5e-6,
                ..Default::default()
            },
            Requested {
                passive: MessageField::some(resistor),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let unit = |g1: f64, g2: f64| vec![operating_point(&[("v(g1)", &[g1]), ("v(g2)", &[g2])])];
    // A source's current flows from p through it to n: out of the unit.
    let passive = |a: f64, b: f64| {
        vec![operating_point(&[
            ("i(V1)", &[-1.0 / a]),
            ("i(V2)", &[-1.0 / b]),
        ])]
    };
    let sessions = vec![
        unit(0.75, 0.5),
        unit(0.5, 0.75),
        passive(2000.0, 1000.0),
        passive(1000.0, 4000.0),
    ];
    let found = measured(&plan, &sessions).unwrap();
    let difference = |calibration_index, sample, volts, relative, value| Difference {
        calibration_index,
        sample,
        volts,
        relative,
        value,
        ..Default::default()
    };
    assert_eq!(
        found,
        CalibrationBatch {
            plan_digest: plan_digest(&plan),
            batch_count: 1,
            differences: vec![
                difference(0, 1, 0.25, 0.0, 0.0),
                difference(0, 2, -0.25, 0.0, 0.0),
                difference(1, 1, 0.0, 1.0, 1500.0),
                difference(1, 2, 0.0, -0.75, 2500.0),
            ],
            ..Default::default()
        }
    );
    assert_eq!(
        words(&measured(&plan, &sessions[..3]).err().unwrap()),
        ("ValueError", "incomplete calibration waveform population")
    );
    let mut many = sessions.clone();
    let second = many[1][0].clone();
    many[0].push(second);
    assert_eq!(
        words(&measured(&plan, &many).err().unwrap()),
        (
            "ValueError",
            "too many values to unpack (expected 1, got 2)"
        )
    );
}

/// The terminal state's sessions are read before the calibration is
/// reduced, as binding its bench read them: a session without its result
/// fails the readings in the pool's results' words.
#[test]
fn the_terminal_stages_sessions_are_read_first() {
    let (_, spice) = bank(&pdk("gf180mcuD"));
    let state = CalibrationState {
        phase: 3,
        ..Default::default()
    };
    let (calibration, mut planned) = terminal(&spice, &state);
    planned.invocations[0].history = vec![preparation_rust_proto::ledare::spec::Simulated {
        stage: 0,
        simulations: vec![0],
        ..Default::default()
    }];
    // Its stage simulated, but its session lost.
    let directory = std::env::var_os("TEST_TMPDIR")
        .map_or_else(std::env::temp_dir, std::path::PathBuf::from)
        .join("terminal_sessions");
    let _ = std::fs::remove_dir_all(&directory);
    let mut pool = stages_testing::Pool::new(&directory);
    pool.stage(
        stages_testing::simulations(&[(
            BENCH,
            Default::default(),
            stages_testing::simulation(&[stages_testing::op()], &[]),
        )]),
        vec![stages_testing::Session::default()],
    );
    std::fs::remove_dir_all(pool.directory("ordinary", 0).join("s0_0")).unwrap();
    let found = written(
        &calibration,
        &given(&calibration.pdk, &calibration.package, &spice, vec![]),
        &planned,
        &pool.stages(),
    );
    assert_eq!(
        words(&found.err().unwrap()),
        ("ValueError", "missing simulation result k0_0")
    );
}

/// A calibration whose nominal operating point aborted, as its session
/// records it, which the planner ended failed (prepared.rs's `plan_stage`):
/// the readings record the failure in ngspice's words in place of the
/// calibration, and are still written, the netlist read; the report's
/// reading of the calibration raises it, so that its action fails, as a
/// check that can't run does (proposals/done/looks.md, step 11).
#[test]
fn a_calibration_whose_simulation_failed_is_recorded_and_raised() {
    let (_, spice) = bank(&pdk("gf180mcuD"));
    let state = CalibrationState {
        phase: 1,
        ..Default::default()
    };
    let (calibration, mut planned) = terminal(&spice, &state);
    planned.invocations[0].failed = true;
    planned.invocations[0].stages = 1;
    planned.invocations[0].history = vec![preparation_rust_proto::ledare::spec::Simulated {
        stage: 0,
        simulations: vec![0],
        ..Default::default()
    }];
    let directory = std::env::var_os("TEST_TMPDIR")
        .map_or_else(std::env::temp_dir, std::path::PathBuf::from)
        .join("failed_calibration");
    let _ = std::fs::remove_dir_all(&directory);
    let mut pool = stages_testing::Pool::new(&directory);
    let words = "doAnalyses: OP:  Iteration limit reached; gmin stepping failed";
    pool.stage(
        stages_testing::simulations(&[(
            BENCH,
            Default::default(),
            stages_testing::simulation(&[stages_testing::op()], &[]),
        )]),
        vec![stages_testing::Session {
            plots: vec![None],
            failed: vec![stages_testing::Failing::aborted(0, words)],
            ..Default::default()
        }],
    );
    let found = written(
        &calibration,
        &given(&calibration.pdk, &calibration.package, &spice, vec![]),
        &planned,
        &pool.stages(),
    )
    .expect("the readings, written");
    assert_eq!(found.failed, format!("session k0_0: {words}"));
    assert!(!found.calibrated && !found.has_operating_point);
    assert!(found.sigmas.is_empty() && found.units.is_empty());
    assert!(found.netlist.is_set());
    let Err(raised) = signoff_symmetry::calibration::calibrated(&found) else {
        panic!("the report's reading of it, refused");
    };
    assert_eq!(
        (raised.class.as_str(), raised.words.as_str()),
        (
            "RuntimeError",
            format!("the symmetry check's calibration failed: session k0_0: {words}").as_str()
        )
    );
}
