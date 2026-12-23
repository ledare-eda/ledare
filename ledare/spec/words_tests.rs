// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The words of reports, each as reading.py wrote it: the cases that
//! reports_test.py, chosen_test.py and datasheet_test.py check through
//! reading.py, and the turns that they don't reach, Python's formats of
//! signed zeros, NaNs and infinities, its groups of tuples of floats, and
//! where it raised.

use buffa::{EnumValue, MessageField};
use measurement_rust_proto::ledare::{
    CollectionReduction, Every, EveryMember, NamedQuantity, Range, ReductionKind, Sampled,
};
use quantity_rust_proto::ledare::Quantity;
use spec_report_rust_proto::ledare::{
    CappedMeasurement, CappedTest, ChildForm, ChosenStress, LeftToLayout, SupplyCap, TestError,
    child_form,
};

use super::*;

fn quantity(value: f64, unit: &str) -> Quantity {
    Quantity {
        value: Some(value),
        unit: Some(unit.to_owned()),
        ..Default::default()
    }
}

fn condition() -> Condition {
    Condition {
        corner: "ss".to_owned(),
        temperature: MessageField::some(quantity(125.0, "degC")),
        vdd: MessageField::some(quantity(1.62, "V")),
        ..Default::default()
    }
}

fn limit(kind: Kind) -> Limit {
    Limit {
        kind: Some(kind),
        ..Default::default()
    }
}

fn measured(value: f64, unit: &str) -> Measurement {
    Measurement {
        test: "test_offset".to_owned(),
        label: "offset".to_owned(),
        value,
        unit: unit.to_owned(),
        limit: MessageField::some(limit(Kind::AtMost(0.02))),
        ..Default::default()
    }
}

#[test]
fn a_value_is_its_six_digits_with_its_unit() {
    assert_eq!(describe_value(&measured(0.016_896_3, "V")), "0.0168963 V");
    // A number's unit, none or "1", isn't written.
    assert_eq!(describe_value(&measured(0.025, "1")), "0.025");
    assert_eq!(describe_value(&measured(1234567.0, "")), "1.23457e+06");
    assert_eq!(describe_value(&measured(-0.0, "dB")), "-0 dB");
    let mut statistic = measured(0.0169, "V");
    statistic.sampled = MessageField::some(Sampled {
        estimate: 0.014_07,
        samples: 50,
        confidence: 0.95,
        ..Default::default()
    });
    statistic.every = MessageField::some(Every {
        key: "3".to_owned(),
        count: 8,
        ..Default::default()
    });
    assert_eq!(
        describe_value(&statistic),
        "0.0169 V (the 95% bound of 50 samples' estimate 0.01407 V; the worst of 8, at [3])"
    );
    // Populated `every.members` leaves the wording unchanged.
    statistic.every.as_option_mut().unwrap().members = vec![
        EveryMember {
            key: "0".to_owned(),
            value: 0.0,
            estimate: Some(0.0),
            ..Default::default()
        },
        EveryMember {
            key: "3".to_owned(),
            value: 0.0169,
            estimate: Some(0.014_07),
            ..Default::default()
        },
    ];
    assert_eq!(
        describe_value(&statistic),
        "0.0169 V (the 95% bound of 50 samples' estimate 0.01407 V; the worst of 8, at [3])"
    );
    // Collection reductions: greatest, least, peak_to_peak,
    // greatest_to_least_ratio, NaN, and empty key "".
    let mut reduced = measured(0.012, "V");
    reduced.collection_reduction = MessageField::some(CollectionReduction {
        kind: EnumValue::from(ReductionKind::GREATEST),
        count: 8,
        greatest: Some("3".to_owned()),
        ..Default::default()
    });
    assert_eq!(
        describe_value(&reduced),
        "0.012 V (the greatest of 8, at [3])"
    );
    reduced.collection_reduction = MessageField::some(CollectionReduction {
        kind: EnumValue::from(ReductionKind::LEAST),
        count: 4,
        least: Some(String::new()),
        ..Default::default()
    });
    assert_eq!(describe_value(&reduced), "0.012 V (the least of 4, at [])");
    reduced.collection_reduction = MessageField::some(CollectionReduction {
        kind: EnumValue::from(ReductionKind::PEAK_TO_PEAK),
        count: 6,
        greatest: Some("outb".to_owned()),
        least: Some("outa".to_owned()),
        ..Default::default()
    });
    assert_eq!(
        describe_value(&reduced),
        "0.012 V (the peak-to-peak of 6, [outa] to [outb])"
    );
    let mut ratio = measured(1.25, "A/A");
    ratio.collection_reduction = MessageField::some(CollectionReduction {
        kind: EnumValue::from(ReductionKind::GREATEST_TO_LEAST_RATIO),
        count: 4,
        greatest: Some("outc".to_owned()),
        least: Some("outa".to_owned()),
        ..Default::default()
    });
    assert_eq!(
        describe_value(&ratio),
        "1.25 A/A (the greatest-to-least ratio of 4, [outa] to [outc])"
    );
    let mut nan_reduced = measured(f64::NAN, "V");
    nan_reduced.collection_reduction = MessageField::some(CollectionReduction {
        kind: EnumValue::from(ReductionKind::PEAK_TO_PEAK),
        count: 3,
        nan: Some("2".to_owned()),
        ..Default::default()
    });
    assert_eq!(
        describe_value(&nan_reduced),
        "nan V (the peak-to-peak of 3, NaN at [2])"
    );
}

#[test]
fn a_margin_is_relative_or_in_its_limits_differences() {
    let mut offset = measured(0.015, "V");
    offset.relative_margin = 0.25;
    assert_eq!(describe_margin(&offset), Ok("+25.0%".to_owned()));
    offset.relative_margin = -0.0;
    assert_eq!(describe_margin(&offset), Ok("-0.0%".to_owned()));
    offset.relative_margin = f64::NAN;
    assert_eq!(describe_margin(&offset), Ok("+nan%".to_owned()));
    let mut gain = measured(40.0, "dB");
    gain.no_relative_margin = true;
    gain.margin = 10.0;
    assert_eq!(describe_margin(&gain), Ok("+10 dB".to_owned()));
    let mut hot = measured(125.0, "degC");
    hot.no_relative_margin = true;
    hot.margin = 40.0;
    assert_eq!(describe_margin(&hot), Ok("+40 K".to_owned()));
    // A unit that the registry doesn't read is the quantity's refusal.
    hot.unit = "volt".to_owned();
    assert_eq!(
        describe_margin(&hot),
        Err(Fault::Quantity(
            quantity::difference_unit("volt").expect_err("not a unit")
        ))
    );
}

#[test]
fn a_limit_is_its_bounds() {
    assert_eq!(describe_limit(&limit(Kind::AtLeast(-0.0))), ">= -0");
    assert_eq!(
        describe_limit(&limit(Kind::AtMost(f64::INFINITY))),
        "<= inf"
    );
    let range = Kind::Between(Box::new(Range {
        low: 1e-7,
        high: 2.5,
        ..Default::default()
    }));
    assert_eq!(describe_limit(&limit(range)), "in [1e-07, 2.5]");
    assert_eq!(describe_limit(&Limit::default()), "in [0, 0]");
}

#[test]
fn a_condition_is_its_corners_temperature_supply_and_dimensions() {
    let mut described = condition();
    assert_eq!(
        describe_condition(&described),
        Ok("ss, 125 °C, vdd 1.62 V".to_owned())
    );
    described.passive_corner = "hl".to_owned();
    described.temperature = MessageField::some(quantity(27.0, "degC"));
    described.swept = vec![
        NamedQuantity {
            name: "iin".to_owned(),
            quantity: MessageField::some(quantity(2e-05, "A")),
            ..Default::default()
        },
        NamedQuantity {
            name: "vcm".to_owned(),
            quantity: MessageField::some(quantity(0.5, "1")),
            ..Default::default()
        },
    ];
    described.sample = 7;
    assert_eq!(
        describe_condition(&described),
        Ok("ss, passives hl, 27 °C, vdd 1.62 V, iin=2e-05 A, vcm=0.5, sample 7".to_owned())
    );
    // Its temperature first, as quantity.py's `value_in` refused it.
    described.temperature = MessageField::some(Quantity::default());
    described.vdd = MessageField::some(Quantity::default());
    assert_eq!(
        describe_condition(&described),
        Err(Fault::Quantity(
            quantity::value_in(&Quantity::default(), "degC").expect_err("no value")
        ))
    );
}

#[test]
fn a_groups_condition_says_the_axes_that_it_lacks_after_the_rest() {
    // A group of a reduction over conditions records the axes that it
    // keeps alone.
    let mut described = condition();
    described.temperature = MessageField::none();
    assert_eq!(
        describe_condition(&described),
        Ok("ss, vdd 1.62 V, over temperature".to_owned())
    );
    described.vdd = MessageField::none();
    described.passive_corner = "tt".to_owned();
    assert_eq!(
        describe_condition(&described),
        Ok("ss, passives tt, over temperature and supply".to_owned())
    );
    let whole = Condition::default();
    assert_eq!(
        describe_condition(&whole),
        Ok("over corner, temperature and supply".to_owned())
    );
}

fn capped(test: &str, stated: &[f64]) -> CappedTest {
    CappedTest {
        test: test.to_owned(),
        stated: stated.to_vec(),
        ..Default::default()
    }
}

fn capped_report(tests: Vec<CappedTest>) -> SpecReport {
    SpecReport {
        pdk: "sky130A".to_owned(),
        supply_cap: MessageField::some(SupplyCap {
            device_class: "core".to_owned(),
            nominal: 1.8,
            highest: 1.95,
            scale: 1.083_333_333,
            kind: EnumValue::from(voltage_figures::Kind::MODEL_VALIDITY),
            source: "the models' bins".to_owned(),
            capped: tests,
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn a_cap_groups_its_tests_by_the_scales_that_they_state() {
    assert_eq!(describe_supply_cap(&SpecReport::default()), Ok(None));
    let report = capped_report(vec![
        capped("test_delay", &[1.1]),
        capped("test_levels", &[1.1]),
        capped("test_power", &[1.1, 1.2]),
    ]);
    assert_eq!(
        describe_supply_cap(&report),
        Ok(Some(
            "On sky130A, a supply above 1.95 V, 1.083 of the core devices' nominal 1.8 V, is \
             capped there, the highest that sky130A's voltage figures allow them, where its \
             models of them are valid (the models' bins): delay and levels state 1.1 of \
             nominal; power states 1.1 and 1.2 of nominal."
                .to_owned()
        ))
    );
    // As a dict of tuples of floats groups them: -0.0 with 0.0, whose
    // first's scales it writes, and a NaN with none; of another kind than
    // the two that it names, the figures.
    let mut report = capped_report(vec![
        capped("test_a", &[-0.0]),
        capped("b", &[0.0]),
        capped("test_c", &[f64::NAN]),
        capped("test_d", &[f64::NAN]),
    ]);
    report.supply_cap.as_option_mut().expect("a cap").kind = EnumValue::from(7);
    assert_eq!(
        describe_supply_cap(&report),
        Ok(Some(
            "On sky130A, a supply above 1.95 V, 1.083 of the core devices' nominal 1.8 V, is \
             capped there, the highest that sky130A's voltage figures allow them, its figures \
             for them (the models' bins): a and b state -0 of nominal; c states nan of \
             nominal; d states nan of nominal."
                .to_owned()
        ))
    );
    // A test that states no scale has no last one: Python's IndexError.
    let report = capped_report(vec![capped("test_delay", &[])]);
    assert_eq!(describe_supply_cap(&report), Err(Fault::Index));
}

/// The reports of a block on a PDK, before and after layout, merged: each
/// capped test once, where first named, so that a test that only the check
/// after layout runs, as it needs the drawn layout, is said with the
/// others, in one sentence of the PDK; none of a report without a cap.
#[test]
fn the_caps_of_a_pdks_reports_are_one() {
    let before = capped_report(vec![capped("test_delay", &[1.1])]);
    let mut after = capped_report(vec![
        capped("test_delay", &[1.1]),
        capped("test_gradient", &[1.2]),
    ]);
    after.netlist = Netlist::EXTRACTED.into();
    let merged = merged_supply_cap([&before, &after]).expect("a cap");
    assert_eq!(
        merged
            .capped
            .iter()
            .map(|test| test.test.as_str())
            .collect::<Vec<_>>(),
        ["test_delay", "test_gradient"]
    );
    assert_eq!(merged.highest, 1.95);
    assert_eq!(merged_supply_cap([&SpecReport::default()]), None);
    let mut other = capped_report(vec![capped("test_delay", &[1.1])]);
    other.pdk = "gf180mcuD".to_owned();
    assert_eq!(
        describe_supply_caps(&[before, after, other, SpecReport::default()]),
        Ok(vec![
            "On sky130A, a supply above 1.95 V, 1.083 of the core devices' nominal 1.8 V, is \
             capped there, the highest that sky130A's voltage figures allow them, where its \
             models of them are valid (the models' bins): delay states 1.1 of nominal; \
             gradient states 1.2 of nominal."
                .to_owned(),
            "On gf180mcuD, a supply above 1.95 V, 1.083 of the core devices' nominal 1.8 V, is \
             capped there, the highest that gf180mcuD's voltage figures allow them, where its \
             models of them are valid (the models' bins): delay states 1.1 of nominal."
                .to_owned(),
        ])
    );
}

fn capped_measurement(instance: &str, tests: &[&str], stated: f64) -> CappedMeasurement {
    CappedMeasurement {
        instance: instance.to_owned(),
        tests: tests.iter().map(|t| (*t).to_owned()).collect(),
        stated,
        ..Default::default()
    }
}

#[test]
fn a_cap_describes_and_merges_capped_measurement_instances() {
    let mut only_measurement = capped_report(vec![]);
    only_measurement
        .supply_cap
        .as_option_mut()
        .expect("a cap")
        .capped_measurements = vec![capped_measurement("gain_high", &["test_response"], 1.2)];
    assert_eq!(
        describe_supply_cap(&only_measurement),
        Ok(Some(
            "On sky130A, a supply above 1.95 V, 1.083 of the core devices' nominal 1.8 V, is \
             capped there, the highest that sky130A's voltage figures allow them, where its \
             models of them are valid (the models' bins): measurement gain_high (in response) \
             states 1.2 of nominal."
                .to_owned()
        ))
    );
    let mut before = capped_report(vec![capped("test_delay", &[1.1])]);
    before
        .supply_cap
        .as_option_mut()
        .expect("a cap")
        .capped_measurements = vec![capped_measurement("gain_high", &["test_response"], 1.2)];
    let mut after = capped_report(vec![capped("test_delay", &[1.1])]);
    after.netlist = Netlist::EXTRACTED.into();
    after
        .supply_cap
        .as_option_mut()
        .expect("a cap")
        .capped_measurements = vec![
        capped_measurement("gain_high", &["test_response", "test_slopes"], 1.2),
        capped_measurement("grad_high", &["test_slopes"], 1.25),
    ];
    let merged = merged_supply_cap([&before, &after]).expect("a cap");
    assert_eq!(merged.capped_measurements.len(), 2);
    assert_eq!(merged.capped_measurements[0].instance, "gain_high");
    assert_eq!(
        merged.capped_measurements[0].tests,
        ["test_response", "test_slopes"]
    );
    assert_eq!(merged.capped_measurements[1].instance, "grad_high");
    assert_eq!(
        describe_supply_caps(&[before, after]),
        Ok(vec![
            "On sky130A, a supply above 1.95 V, 1.083 of the core devices' nominal 1.8 V, is \
             capped there, the highest that sky130A's voltage figures allow them, where its \
             models of them are valid (the models' bins): delay states 1.1 of nominal; \
             measurement gain_high (in response and slopes) states 1.2 of nominal; measurement \
             grad_high (in slopes) states 1.25 of nominal."
                .to_owned()
        ])
    );
}

fn chosen(estimate: &str) -> ChosenMismatch {
    ChosenMismatch {
        estimate: estimate.to_owned(),
        phrase: "resistor mismatch".to_owned(),
        firmness: "Ledare's estimate".to_owned(),
        estimated: "Ledare's estimated".to_owned(),
        basis: "another PDK's figure".to_owned(),
        source: "SKY130's res_high_po".to_owned(),
        missing: "gf180mcuD publishes none".to_owned(),
        device_class: "poly_high".to_owned(),
        cell: "ppolyf_u_1k".to_owned(),
        coefficient_percent_um: 3.47,
        tests: vec!["test_offset".to_owned(), "test_gain".to_owned()],
        ..Default::default()
    }
}

#[test]
fn a_mismatch_rests_as_far_as_its_estimate_is_trusted() {
    let mut mismatch = chosen("estimated_resistor_mismatch");
    assert_eq!(
        resting(&mismatch),
        "with the PDK package's estimated resistor mismatch"
    );
    mismatch.own_percent_um = 2.5;
    assert_eq!(
        resting(&mismatch),
        "with the block's own resistor mismatch, in place of the PDK package's estimate"
    );
    mismatch.declined = true;
    assert_eq!(
        resting(&mismatch),
        "without the PDK package's estimated resistor mismatch"
    );
    assert_eq!(
        resting(&chosen("")),
        "with the `poly_high` mismatch that Ledare reads from the PDK's documented matching"
    );
}

fn reasons(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
        .collect()
}

#[test]
fn a_chosen_mismatch_says_whose_call_it_is() {
    let estimate = "estimated_resistor_mismatch";
    let mut declined = chosen(estimate);
    declined.declined = true;
    let mut overridden = chosen(estimate);
    overridden.own_percent_um = 2.5;
    overridden.tests.clear();
    let report = SpecReport {
        pdk: "gf180mcuD".to_owned(),
        chosen: vec![chosen(""), chosen(estimate), declined, overridden],
        ..Default::default()
    };
    let why = reasons(&[(estimate, "the block's own")]);
    assert_eq!(
        describe_chosen(&report, &why, &HashSet::new()),
        [
            "On gf180mcuD, the Monte Carlo tests' samples vary `poly_high` by the mismatch \
             that Ledare reads from the PDK's documented matching, 3.47 % µm, as the PDK's \
             models draw none: offset and gain.",
            "On gf180mcuD, the Monte Carlo tests' samples vary `poly_high` by the PDK package's \
             estimated resistor mismatch, 3.47 % µm (another PDK's figure: SKY130's \
             res_high_po), as gf180mcuD publishes none: offset and gain.",
            "On gf180mcuD, the Monte Carlo tests' samples leave `poly_high` at nominal, \
             declining the PDK package's estimated resistor mismatch, 3.47 % µm (another PDK's \
             figure: SKY130's res_high_po): offset and gain. Its exceptions file declines it: \
             the block's own.",
            "On gf180mcuD, nothing rests on the PDK package's estimated resistor mismatch, in \
             place of which its exceptions file gives 2.5 % µm: no Monte Carlo test's samples \
             have a unit of `poly_high`. Its exceptions file gives that figure: the block's own.",
        ]
    );
    // A sweep's file's call, which gives no reason.
    let swept: HashSet<String> = [estimate.to_owned()].into();
    assert_eq!(
        describe_chosen(&report, &why, &swept)[3],
        "On gf180mcuD, nothing rests on the PDK package's estimated resistor mismatch, in place \
         of which the sweep's file gives 2.5 % µm: no Monte Carlo test's samples have a unit of \
         `poly_high`. The sweep's file gives that figure."
    );
}

fn stress(fingers: i32) -> ChosenStress {
    ChosenStress {
        estimate: "estimated_diffusion_stress".to_owned(),
        phrase: "diffusion's stress".to_owned(),
        firmness: "Ledare's rough estimate".to_owned(),
        estimated: "Ledare's roughly estimated".to_owned(),
        basis: "another PDK's figure".to_owned(),
        source: "SKY130's coefficients".to_owned(),
        missing: "gf180mcuD publishes none".to_owned(),
        fingers,
        ..Default::default()
    }
}

#[test]
fn a_stress_counts_its_fingers_or_not() {
    let mut scaled = stress(1);
    scaled.own_scale = 0.5;
    let mut declined = stress(0);
    declined.declined = true;
    let report = SpecReport {
        pdk: "gf180mcuD".to_owned(),
        stressed: vec![stress(6), scaled, declined],
        ..Default::default()
    };
    let none = HashMap::new();
    assert_eq!(
        describe_stressed(&report, &none, &HashSet::new(), true),
        [
            "On gf180mcuD, after layout, 6 extracted fingers take the PDK package's rough \
             estimate of the diffusion's stress (another PDK's figure: SKY130's coefficients), \
             as gf180mcuD publishes none.",
            "On gf180mcuD, after layout, 1 extracted finger takes the block's own diffusion's \
             stress, 0.5 times the coefficients of the PDK package's rough estimate (another \
             PDK's figure: SKY130's coefficients). Its exceptions file gives that scale.",
            "On gf180mcuD, nothing rests on the PDK package's roughly estimated diffusion's \
             stress, which its exceptions file declines: no extracted finger is of its classes. \
             Its exceptions file declines it.",
        ]
    );
    assert_eq!(
        describe_stressed(&report, &none, &HashSet::new(), false)[1],
        "On gf180mcuD, after layout, its extracted fingers take the block's own diffusion's \
         stress, 0.5 times the coefficients of the PDK package's rough estimate (another PDK's \
         figure: SKY130's coefficients). Its exceptions file gives that scale."
    );
}

#[test]
fn what_an_estimate_takes_that_fails() {
    let mut read = stress(4);
    read.scales = vec![1.0, 0.5, -0.0];
    read.sessions = 2;
    read.read_back_sessions = 5;
    read.read_back_scales = vec![f64::NAN];
    read.read_back_problems = vec!["m1 has no delvto".to_owned()];
    read.instances = 3;
    read.scaled = 4;
    let mut declined = stress(0);
    declined.declined = true;
    declined.own_scale = 1.0;
    let mut own = chosen("estimated_resistor_mismatch");
    own.own_percent_um = 3.47;
    let report = SpecReport {
        pdk: "gf180mcuD".to_owned(),
        stressed: vec![read, declined],
        chosen: vec![chosen(""), own],
        ..Default::default()
    };
    assert_eq!(
        estimate_problems(&report),
        [
            "the check's sessions on gf180mcuD simulate extracted MOSFETs at \
             estimated_diffusion_stress's scale 0.5, -0, where the block's choice gives 1",
            "-3 of the check's 2 sessions on gf180mcuD that simulate extracted MOSFETs read \
             nothing back of what ngspice simulated of estimated_diffusion_stress, which is \
             what holds it (ledare/sim/readback.py)",
            "ngspice didn't simulate estimated_diffusion_stress as the check's netlist on \
             gf180mcuD states it: m1 has no delvto",
            "ngspice simulated the check's extracted fingers on gf180mcuD at \
             estimated_diffusion_stress's scale nan, where the block's choice gives 1",
            "ngspice shifted none of the check's 4 extracted fingers on gf180mcuD by \
             estimated_diffusion_stress: none has sa and sb as ngspice has them",
            "-1 of the extracted MOSFET instances that the check's 2 sessions on gf180mcuD \
             simulate carry no scale of estimated_diffusion_stress, which the PDK's \
             subcircuits take as 0",
            "its exceptions file declines estimated_diffusion_stress (estimate_decline), but \
             nothing in the block rests on it on gf180mcuD: no extracted finger is of its \
             classes; remove it",
            "its exceptions file declines estimated_diffusion_stress (estimate_decline), which \
             is the PDK package's rough estimate's own scale; remove it",
            "its exceptions file gives 3.47 % µm for estimated_resistor_mismatch on gf180mcuD \
             (estimate_override), which is the PDK package's estimate's own figure; remove it",
        ]
    );
}

fn report(netlist: Netlist) -> SpecReport {
    let mut failed = measured(0.025, "V");
    failed.condition = MessageField::some(condition());
    let mut passed = measured(0.01, "V");
    passed.passed = true;
    passed.relative_margin = 0.5;
    let mut level = measured(40.0, "dB");
    level.test = "test_gain".to_owned();
    level.label = "gain".to_owned();
    level.limit = MessageField::some(limit(Kind::AtLeast(30.0)));
    level.passed = true;
    level.no_relative_margin = true;
    level.margin = 10.0;
    SpecReport {
        block: "//blocks/ota:ota".to_owned(),
        pdk: "sky130A".to_owned(),
        module: "ota_0123".to_owned(),
        netlist: netlist.into(),
        expectations: vec![
            ExpectationSummary {
                test: "test_gain".to_owned(),
                label: "gain".to_owned(),
                passed: true,
                evaluations: 1,
                worst: MessageField::some(level.clone()),
                ..Default::default()
            },
            ExpectationSummary {
                test: "test_offset".to_owned(),
                label: "offset".to_owned(),
                evaluations: 2,
                failures: 1,
                worst: MessageField::some(failed.clone()),
                ..Default::default()
            },
        ],
        measurements: vec![level, failed, passed],
        errors: vec![
            TestError {
                test: "determinism".to_owned(),
                message: "Traceback\r\nValueError: another circuit\n".to_owned(),
                ..Default::default()
            },
            TestError {
                test: "test_slew".to_owned(),
                condition: MessageField::some(condition()),
                message: String::new(),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

#[test]
fn what_fails_is_each_failed_measurement_then_each_error() {
    assert_eq!(
        failures(&report(Netlist::SCHEMATIC)),
        Ok(vec![
            "test_offset [ss, 125 °C, vdd 1.62 V] offset = 0.025 V, limit <= 0.02".to_owned(),
            "determinism: Traceback\r\nValueError: another circuit\n".to_owned(),
            "test_slew [ss, 125 °C, vdd 1.62 V]: ".to_owned(),
        ])
    );
}

fn listed(entries: &[((&str, &str), &str)]) -> Listed {
    entries
        .iter()
        .map(|((test, label), why)| (((*test).to_owned(), (*label).to_owned()), (*why).to_owned()))
        .collect()
}

#[test]
fn problems_take_the_targets_entries_after_layout() {
    // Before layout, no entry.
    let entries = listed(&[(("test_z", "z"), "why"), (("test_offset", "offset"), "why")]);
    assert_eq!(
        problems(&report(Netlist::SCHEMATIC), &entries, &[]),
        Ok(vec![
            "the spec before layout takes no entries, but the target lists offset: offset, z: \
             z for it"
                .to_owned()
        ])
    );
    // After it, an entry that names no expectation, and one that passes.
    let entries = listed(&[(("test_z", "z"), "why"), (("test_gain", "gain"), "why")]);
    assert_eq!(
        problems(&report(Netlist::EXTRACTED), &entries, &[]),
        Ok(vec![
            "test_offset [ss, 125 °C, vdd 1.62 V] offset = 0.025 V, limit <= 0.02".to_owned(),
            "determinism: Traceback\r\nValueError: another circuit\n".to_owned(),
            "test_slew [ss, 125 °C, vdd 1.62 V]: ".to_owned(),
            "offset: offset falls short at 1 of 2 condition(s), which the target's exceptions file \
             doesn't list for postlayout on sky130A"
                .to_owned(),
            "the target's exceptions file lists gain: gain for postlayout, which meets its limit at all its \
             1 condition(s): remove it from the list"
                .to_owned(),
            "the target's exceptions file lists z: z for postlayout, which names no expectation of the \
             spec's after layout: they are gain: gain, offset: offset"
                .to_owned(),
        ])
    );
    // A listed shortfall, and the tests that the test selects.
    let entries = listed(&[(("test_offset", "offset"), "why"), (("test_z", "z"), "why")]);
    let mut extracted = report(Netlist::EXTRACTED);
    extracted.errors.clear();
    extracted.expectations.clear();
    assert_eq!(
        problems(&extracted, &entries, &["test_z".to_owned()]),
        Ok(vec![
            "the target's exceptions file lists z: z for postlayout, which names no expectation of the \
             spec's after layout: they are none"
                .to_owned()
        ])
    );
}

#[test]
fn run_only_leaves_the_entries_of_the_tests_that_it_leaves_out_unjudged() {
    // After layout, of a check that the marks narrow to test_gain and
    // test_offset, an entry of test_slew, which they leave out, has no
    // summary, which is neither met nor stale; an entry that names no test
    // is stale still.
    let mut narrowed = report(Netlist::EXTRACTED);
    narrowed.errors.clear();
    narrowed.measurements.retain(|m| m.passed);
    narrowed.expectations[1].failures = 0;
    narrowed.expectations[1].passed = true;
    narrowed.run_only = MessageField::some(spec_report_rust_proto::ledare::RunOnly {
        kept: vec!["test_gain".to_owned(), "test_offset".to_owned()],
        left_out: vec!["test_slew".to_owned()],
        ..Default::default()
    });
    let entries = listed(&[(("test_slew", "slew"), "why"), (("test_z", "z"), "why")]);
    assert_eq!(
        problems(&narrowed, &entries, &[]),
        Ok(vec![
            "the target's exceptions file lists z: z for postlayout, which names no expectation of the \
             spec's after layout: they are gain: gain, offset: offset"
                .to_owned()
        ])
    );
}

#[test]
fn a_narrowed_check_can_say_nothing_of_a_declined_mismatch_estimates_tests() {
    let declined = ChosenMismatch {
        estimate: "estimated_resistor_mismatch".to_owned(),
        declined: true,
        device_class: "poly_high".to_owned(),
        cell: "ppolyf_u_1k".to_owned(),
        ..Default::default()
    };
    let mut whole = report(Netlist::SCHEMATIC);
    whole.chosen = vec![declined];
    let unused = "its exceptions file declines estimated_resistor_mismatch (estimate_decline), \
                  but nothing in the block rests on it on sky130A: no Monte Carlo test's samples \
                  have a unit of `poly_high` (ppolyf_u_1k); remove it";
    assert_eq!(estimate_problems(&whole), [unused]);
    // The tests that rest on it may be those that the marks leave out.
    let mut narrowed = whole.clone();
    narrowed.run_only = MessageField::some(spec_report_rust_proto::ledare::RunOnly {
        kept: vec!["test_gain".to_owned()],
        left_out: vec!["test_offset".to_owned()],
        ..Default::default()
    });
    assert_eq!(estimate_problems(&narrowed), Vec::<String>::new());
    // Marks of every test leave none out, so it says so still.
    narrowed.run_only = MessageField::some(spec_report_rust_proto::ledare::RunOnly {
        kept: vec!["test_gain".to_owned(), "test_offset".to_owned()],
        ..Default::default()
    });
    assert_eq!(estimate_problems(&narrowed), [unused]);
}

#[test]
fn the_summary_is_printed_line_by_line() {
    let mut lines = Vec::new();
    let entries = listed(&[(("test_offset", "offset"), "")]);
    let printed = print_summary(
        &report(Netlist::EXTRACTED),
        &entries,
        &HashMap::new(),
        &mut |line| lines.push(line),
    );
    assert_eq!(printed, Ok(()));
    assert_eq!(
        lines,
        [
            "Spec report for //blocks/ota:ota on sky130A (ota_0123), after layout:",
            "  PASS test_gain/gain: worst 40 dB (>= 30, margin +10 dB) over 1 conditions",
            "  FAIL test_offset/offset: worst 0.025 V (<= 0.02, margin +0.0%) over 2 \
             conditions; known: ",
            "  ERROR determinism: ValueError: another circuit",
            "  ERROR test_slew: ",
        ]
    );
    // An expectation-scoped error names its label in both the summary and
    // failures list, while test-wide errors keep naming only the test.
    let mut labelled = report(Netlist::SCHEMATIC);
    labelled.errors.push(TestError {
        test: "test_transitions".to_owned(),
        condition: MessageField::some(condition()),
        message: "spec:129:27: inl isn't set".to_owned(),
        label: "inl".to_owned(),
        expectation: Some(3),
        ..Default::default()
    });
    let mut labelled_lines = Vec::new();
    print_summary(&labelled, &Listed::new(), &HashMap::new(), &mut |line| {
        labelled_lines.push(line)
    })
    .expect("prints");
    assert_eq!(
        labelled_lines.last().map(String::as_str),
        Some("  ERROR test_transitions/inl: spec:129:27: inl isn't set")
    );
    assert_eq!(
        failures(&labelled)
            .expect("failures")
            .last()
            .map(String::as_str),
        Some("test_transitions/inl [ss, 125 °C, vdd 1.62 V]: spec:129:27: inl isn't set")
    );
    // What it printed before a line that fails stays printed.
    let mut lines = Vec::new();
    let mut failing = report(Netlist::SCHEMATIC);
    failing.expectations[0]
        .worst
        .as_option_mut()
        .expect("a worst")
        .unit = "volt".to_owned();
    let printed = print_summary(&failing, &Listed::new(), &HashMap::new(), &mut |line| {
        lines.push(line)
    });
    assert!(matches!(printed, Err(Fault::Quantity(_))));
    assert_eq!(
        lines,
        ["Spec report for //blocks/ota:ota on sky130A (ota_0123), before layout:"]
    );
}

#[test]
fn a_groups_expectation_says_its_reductions_back_in_words() {
    use measurement_rust_proto::ledare::{ConditionMember, ConditionReduction, Group};
    let member = |conditions: i32, reads: &[i32]| ConditionMember {
        conditions: vec![conditions],
        reads: reads.to_vec(),
        ..Default::default()
    };
    // A spread over the supply at each corner, read by the widest over the
    // corners, which the expectation reads itself: its first record.
    let group = Group {
        reductions: vec![
            ConditionReduction {
                kind: EnumValue::from(ReductionKind::GREATEST),
                derived: "widest".to_owned(),
                over: vec!["corner".to_owned()],
                members: vec![member(0, &[1]), member(2, &[2])],
                ..Default::default()
            },
            ConditionReduction {
                kind: EnumValue::from(ReductionKind::PEAK_TO_PEAK),
                derived: "spread".to_owned(),
                over: vec!["supply".to_owned()],
                per: vec!["corner".to_owned()],
                members: vec![member(0, &[]), member(1, &[])],
                ..Default::default()
            },
            ConditionReduction {
                kind: EnumValue::from(ReductionKind::PEAK_TO_PEAK),
                derived: "spread".to_owned(),
                over: vec!["supply".to_owned()],
                per: vec!["corner".to_owned()],
                members: vec![member(2, &[]), member(3, &[])],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    assert_eq!(
        describe_group(&group, 1),
        [
            "of the whole test (1 group)",
            "widest, the greatest over 2 points of corner, of spread, the peak-to-peak over 2 \
             points of supply"
        ]
    );
    let kept = Group {
        kept: vec!["passive_corner".to_owned(), "supply".to_owned()],
        reductions: vec![ConditionReduction {
            over: vec!["corner".to_owned(), "temperature".to_owned()],
            members: vec![member(0, &[]); 3],
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        describe_group(&kept, 15),
        [
            "at each passive corner and supply (15 groups)",
            "the peak-to-peak over 3 points of corner and temperature"
        ]
    );
    // Of a reduction of each sample, which a statistic reads, the record
    // keeps no member: the axes that it collapses alone.
    let sampled = Group {
        kept: vec!["corner".to_owned()],
        reductions: vec![ConditionReduction {
            kind: EnumValue::from(ReductionKind::PEAK_TO_PEAK),
            derived: "drift".to_owned(),
            over: vec!["temperature".to_owned()],
            per: vec!["corner".to_owned()],
            each_sample: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        describe_group(&sampled, 1),
        [
            "at each corner (1 group)",
            "drift, of each sample the peak-to-peak over temperature"
        ]
    );
    // A spread by ratio is a reduction of its own kind.
    let ratio = Group {
        kept: vec!["corner".to_owned(), "supply".to_owned()],
        reductions: vec![ConditionReduction {
            kind: EnumValue::from(ReductionKind::GREATEST_TO_LEAST_RATIO),
            over: vec!["temperature".to_owned()],
            per: vec!["corner".to_owned(), "supply".to_owned()],
            members: vec![member(0, &[]); 3],
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        describe_group(&ratio, 2),
        [
            "at each corner and supply (2 groups)",
            "the greatest-to-least ratio over 3 points of temperature"
        ]
    );
    // The spec test's summary says it in place of its conditions' count.
    let mut found = report(Netlist::SCHEMATIC);
    found.errors.clear();
    found.expectations.truncate(1);
    found.expectations[0].evaluations = 15;
    found.expectations[0]
        .worst
        .as_option_mut()
        .expect("a worst")
        .group = MessageField::some(kept);
    let mut lines = Vec::new();
    let printed = print_summary(&found, &Listed::new(), &HashMap::new(), &mut |line| {
        lines.push(line)
    });
    assert_eq!(printed, Ok(()));
    assert_eq!(
        lines[1],
        "  PASS test_gain/gain: worst 40 dB (>= 30, margin +10 dB) at each passive corner and \
         supply (15 groups): the peak-to-peak over 3 points of corner and temperature"
    );
}

#[test]
fn a_test_that_needs_the_drawn_layout_is_a_line_of_its_own() {
    let mut before = report(Netlist::SCHEMATIC);
    before.errors.clear();
    before.left_to_layout = vec![LeftToLayout {
        test: "test_area".to_owned(),
        labels: vec!["area".to_owned()],
        why: "it reads the drawn cell's size, layout().area or layout().width".to_owned(),
        ..Default::default()
    }];
    assert_eq!(
        describe_left_to_layout(&before),
        [
            "test_area needs the drawn layout, which a check before layout doesn't read: it \
             reads the drawn cell's size, layout().area or layout().width"
        ]
    );
    let mut lines = Vec::new();
    let printed = print_summary(&before, &Listed::new(), &HashMap::new(), &mut |line| {
        lines.push(line)
    });
    assert_eq!(printed, Ok(()));
    assert_eq!(
        lines.last().map(String::as_str),
        Some(
            "  UNCHECKED test_area needs the drawn layout, which a check before layout \
             doesn't read: it reads the drawn cell's size, layout().area or layout().width"
        )
    );
    // It fails nothing.
    before.measurements.retain(|m| m.passed);
    assert_eq!(problems(&before, &Listed::new(), &[]), Ok(Vec::new()));
}

#[test]
fn a_check_that_run_only_narrows_says_so_first_and_last() {
    let mut narrowed = report(Netlist::EXTRACTED);
    assert_eq!(describe_run_only(&narrowed), None);
    assert_eq!(run_only_verdict(&narrowed, true, &[]), None);
    narrowed.run_only = MessageField::some(spec_report_rust_proto::ledare::RunOnly {
        kept: vec!["test_rate".to_owned(), "test_rungs".to_owned()],
        left_out: vec![
            "test_lead".to_owned(),
            "test_levels".to_owned(),
            "test_start".to_owned(),
        ],
        ..Default::default()
    });
    assert_eq!(
        describe_run_only(&narrowed).as_deref(),
        Some(
            "run_only narrows the check to test_rate and test_rungs, 2 of its 5 tests; \
             test_lead, test_levels and test_start aren't run"
        )
    );
    // The spec test's summary says it under its heading.
    let mut lines = Vec::new();
    let printed = print_summary(&narrowed, &Listed::new(), &HashMap::new(), &mut |line| {
        lines.push(line)
    });
    assert_eq!(printed, Ok(()));
    assert_eq!(
        lines[1],
        "  run_only narrows the check to test_rate and test_rungs, 2 of its 5 tests; test_lead, \
         test_levels and test_start aren't run"
    );
    // And its last line, which fails it whatever the marked tests found.
    assert_eq!(
        run_only_verdict(&narrowed, true, &[]).as_deref(),
        Some(
            "Narrowed by run_only: 2 of the check's 5 tests ran, and they pass; the check fails \
             while the spec marks run_only: remove it to check the whole spec"
        )
    );
    assert!(
        run_only_verdict(&narrowed, false, &[])
            .is_some_and(|verdict| verdict.contains("and they fail, as above;"))
    );
    // Marks that leave nothing out still mark a reading.
    narrowed.run_only = MessageField::some(spec_report_rust_proto::ledare::RunOnly {
        kept: vec!["test_rate".to_owned()],
        ..Default::default()
    });
    assert_eq!(
        describe_run_only(&narrowed).as_deref(),
        Some("run_only marks the check's one test, test_rate")
    );
    assert!(
        run_only_verdict(&narrowed, false, &[]).is_some_and(|verdict| verdict.starts_with(
            "Narrowed by run_only: the check's one test ran, and it fails, as above;"
        ))
    );
    narrowed.run_only = MessageField::some(spec_report_rust_proto::ledare::RunOnly {
        kept: vec!["test_rate".to_owned(), "test_rungs".to_owned()],
        ..Default::default()
    });
    assert_eq!(
        describe_run_only(&narrowed).as_deref(),
        Some("run_only marks all 2 of the check's tests, test_rate and test_rungs")
    );
    // Of `--test`'s selection, its verdict of those that it judges.
    assert_eq!(
        run_only_verdict(&narrowed, true, &["test_rate".to_owned()]).as_deref(),
        Some(
            "Narrowed by run_only: all 2 of the check's tests ran, and of them --test judges \
             test_rate: it passes; the check fails while the spec marks run_only: remove it to \
             check the whole spec"
        )
    );
}

#[test]
fn a_narrowed_check_says_how_many_conditions_its_marks_conditions_ran() {
    use spec_report_rust_proto::ledare::{RunOnly, RunOnlyConditions};

    let ran = |test: &str, conditions: u32, ran: u32| RunOnlyConditions {
        test: test.to_owned(),
        conditions,
        ran,
        ..Default::default()
    };
    let mut narrowed = report(Netlist::EXTRACTED);
    narrowed.errors.clear();
    narrowed.run_only = MessageField::some(RunOnly {
        kept: vec!["test_gain".to_owned(), "test_offset".to_owned()],
        left_out: vec!["test_slew".to_owned()],
        conditions: vec![ran("test_gain", 1, 1), ran("test_offset", 30, 2)],
        ..Default::default()
    });
    assert_eq!(
        describe_run_only(&narrowed).as_deref(),
        Some(
            "run_only narrows the check to test_gain and test_offset, 2 of its 3 tests; \
             test_slew isn't run; it runs test_offset at 2 of its 30 conditions"
        )
    );
    assert!(
        run_only_verdict(&narrowed, false, &[]).is_some_and(|verdict| verdict.starts_with(
            "Narrowed by run_only: 2 of the check's 3 tests ran, at 3 of their 31 conditions, \
             and they fail, as above;"
        ))
    );
    // Each expectation of a narrowed test counts what it ran of its
    // conditions, as of after_layout's subset.
    let mut lines = Vec::new();
    let printed = print_summary(&narrowed, &Listed::new(), &HashMap::new(), &mut |line| {
        lines.push(line)
    });
    assert_eq!(printed, Ok(()));
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("  FAIL test_offset/offset:")
                && line.ends_with("over 2/30 conditions")),
        "{lines:?}"
    );
    // Of one test that ran, its conditions.
    narrowed.run_only = MessageField::some(RunOnly {
        kept: vec!["test_offset".to_owned()],
        left_out: vec!["test_gain".to_owned()],
        conditions: vec![ran("test_offset", 30, 2)],
        ..Default::default()
    });
    assert!(
        run_only_verdict(&narrowed, true, &[]).is_some_and(|verdict| verdict.starts_with(
            "Narrowed by run_only: 1 of the check's 2 tests ran, at 2 of its 30 conditions, and \
             it passes;"
        ))
    );
    // Marks that keep every condition say nothing of them.
    narrowed.run_only = MessageField::some(RunOnly {
        kept: vec!["test_offset".to_owned()],
        left_out: vec!["test_gain".to_owned()],
        conditions: vec![ran("test_offset", 2, 2)],
        ..Default::default()
    });
    assert!(!describe_run_only(&narrowed).unwrap().contains("conditions"));
    assert!(
        !run_only_verdict(&narrowed, true, &[])
            .unwrap()
            .contains("conditions")
    );
}

#[test]
fn after_layouts_subset_is_its_own_where_a_marks_conditions_narrow_it_further() {
    use spec_report_rust_proto::ledare::{PostlayoutSubset, RunOnly, RunOnlyConditions};

    let mut narrowed = report(Netlist::EXTRACTED);
    narrowed.postlayout_subsets = vec![PostlayoutSubset {
        test: "test_offset".to_owned(),
        full_conditions: 20,
        subset_conditions: 4,
        why: "extracted budget".to_owned(),
        ..Default::default()
    }];
    assert_eq!(
        describe_postlayout_subsets(&narrowed),
        [
            "test_offset ran a post-layout subset of 4 of 20 conditions, leaving 16 unchecked \
          after layout: extracted budget"
        ]
    );
    // Of after_layout's 4, the mark's 1: after_layout narrows it to 4, and
    // the mark's line says what ran, its expectations over 1 of the 20.
    narrowed.run_only = MessageField::some(RunOnly {
        kept: vec!["test_offset".to_owned()],
        left_out: vec!["test_gain".to_owned()],
        conditions: vec![RunOnlyConditions {
            test: "test_offset".to_owned(),
            conditions: 4,
            ran: 1,
            ..Default::default()
        }],
        ..Default::default()
    });
    assert_eq!(
        describe_postlayout_subsets(&narrowed),
        ["test_offset's after_layout narrows it to 4 of 20 conditions: extracted budget"]
    );
    assert!(
        describe_run_only(&narrowed)
            .is_some_and(|said| said.ends_with("it runs test_offset at 1 of its 4 conditions"))
    );
}

#[test]
fn a_narrowed_checks_last_line_counts_no_test_that_needs_the_drawn_layout_before_layout() {
    let mut before = report(Netlist::SCHEMATIC);
    before.left_to_layout = vec![LeftToLayout {
        test: "test_area".to_owned(),
        labels: vec!["area".to_owned()],
        why: "it reads the drawn cell's size, layout().area or layout().width".to_owned(),
        ..Default::default()
    }];
    // Of a marked test that waits, nothing ran, and nothing passes.
    before.run_only = MessageField::some(spec_report_rust_proto::ledare::RunOnly {
        kept: vec!["test_area".to_owned()],
        left_out: vec!["test_gain".to_owned(), "test_offset".to_owned()],
        ..Default::default()
    });
    assert_eq!(
        run_only_verdict(&before, true, &[]).as_deref(),
        Some(
            "Narrowed by run_only: none of the check's 3 tests ran; test_area needs the drawn \
             layout, which a check before layout doesn't read; the check fails while the spec \
             marks run_only: remove it to check the whole spec"
        )
    );
    // Of one that ran beside it, that one alone.
    before.run_only = MessageField::some(spec_report_rust_proto::ledare::RunOnly {
        kept: vec!["test_gain".to_owned(), "test_area".to_owned()],
        left_out: vec!["test_offset".to_owned()],
        ..Default::default()
    });
    assert_eq!(
        run_only_verdict(&before, false, &[]).as_deref(),
        Some(
            "Narrowed by run_only: 1 of the check's 3 tests ran, and it fails, as above; \
             test_area needs the drawn layout, which a check before layout doesn't read; the \
             check fails while the spec marks run_only: remove it to check the whole spec"
        )
    );
    // Of every test marked, one waiting, not all of them ran.
    before.run_only = MessageField::some(spec_report_rust_proto::ledare::RunOnly {
        kept: vec!["test_gain".to_owned(), "test_area".to_owned()],
        ..Default::default()
    });
    assert!(
        run_only_verdict(&before, true, &[]).is_some_and(|verdict| verdict.starts_with(
            "Narrowed by run_only: 1 of the check's 2 tests ran, and it passes; test_area \
             needs the drawn layout, which a check before layout doesn't read;"
        ))
    ); // Of a spec whose one test is marked and needs the drawn layout.
    before.run_only = MessageField::some(spec_report_rust_proto::ledare::RunOnly {
        kept: vec!["test_area".to_owned()],
        ..Default::default()
    });
    assert!(
        run_only_verdict(&before, true, &[]).is_some_and(|verdict| verdict.starts_with(
            "Narrowed by run_only: the check's one test didn't run; test_area needs the drawn \
             layout,"
        ))
    );
}

fn left_out(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(kind, why)| ((*kind).to_owned(), (*why).to_owned()))
        .collect()
}

#[test]
fn what_the_checks_leave_out_is_a_sentence_a_reason() {
    assert_eq!(
        describe_unsimulated(&left_out(&[("gradients", "slow"), ("monte_carlo", "slow")])),
        Ok(vec![
            "Its tests of Monte Carlo samples and under the gradients across the die aren't \
             simulated, as its BUILD.bazel lists: slow"
                .to_owned()
        ])
    );
    assert_eq!(
        describe_unsimulated(&left_out(&[("gradients", "a"), ("monte_carlo", "b")])),
        Ok(vec![
            "Its tests of Monte Carlo samples aren't simulated, as its BUILD.bazel lists: b"
                .to_owned(),
            "Its tests under the gradients across the die aren't simulated, as its \
             BUILD.bazel lists: a"
                .to_owned(),
        ])
    );
    assert_eq!(describe_unsimulated(&[]), Ok(vec![]));
    assert_eq!(
        describe_unsimulated(&left_out(&[("noise", "why")])),
        Err(Fault::Key("noise".to_owned()))
    );
}

#[test]
fn an_item_is_its_test_without_test_and_its_label() {
    assert_eq!(item("test_delay", "energy"), "delay: energy");
    assert_eq!(item("places", "x"), "places: x");
}

#[test]
fn child_stress_attributes_to_children_and_skips_parent_exception_checks() {
    let mut default_one = stress(4);
    default_one.children = vec!["//blocks/inverter:inverter".to_owned()];

    let mut scaled_two = stress(8);
    scaled_two.own_scale = 0.5;
    scaled_two.children = vec![
        "//blocks/buffer:inverter_x3".to_owned(),
        "//blocks/inverter:inverter".to_owned(),
    ];

    let mut declined_one = stress(2);
    declined_one.declined = true;
    declined_one.children = vec!["//blocks/inverter:inverter".to_owned()];

    let mut parent_reasons = HashMap::new();
    parent_reasons.insert(
        "estimated_diffusion_stress".to_owned(),
        "parent reason should not be used".to_owned(),
    );
    let report = SpecReport {
        pdk: "gf180mcuD".to_owned(),
        stressed: vec![default_one, scaled_two, declined_one],
        ..Default::default()
    };
    assert_eq!(
        describe_stressed(&report, &parent_reasons, &HashSet::new(), true),
        [
            "On gf180mcuD, in extracted child //blocks/inverter:inverter, 4 extracted fingers \
             take the PDK package's rough estimate of the diffusion's stress (another PDK's \
             figure: SKY130's coefficients), as gf180mcuD publishes none.",
            "On gf180mcuD, in extracted children //blocks/buffer:inverter_x3 and \
             //blocks/inverter:inverter, 8 extracted fingers take the children's own diffusion's \
             stress, 0.5 times the coefficients of the PDK package's rough estimate (another \
             PDK's figure: SKY130's coefficients). The exceptions files of \
             //blocks/buffer:inverter_x3 and //blocks/inverter:inverter give that scale.",
            "On gf180mcuD, in extracted child //blocks/inverter:inverter, 2 extracted fingers are \
             left without the PDK package's roughly estimated diffusion's stress (another PDK's \
             figure: SKY130's coefficients). //blocks/inverter:inverter's exceptions file \
             declines it.",
        ]
    );

    // Parent exception checks (0 fingers, own_scale == 1.0) are skipped when
    // `children` is set, while netlisted and read-back verification still runs.
    let mut child_choice = stress(0);
    child_choice.own_scale = 1.0;
    child_choice.children = vec!["//blocks/inverter:inverter".to_owned()];
    child_choice.sessions = 1;
    child_choice.instances = 4;
    child_choice.scaled = 4;
    child_choice.scales = vec![1.0];
    child_choice.read_back_sessions = 1;
    child_choice.read_back_instances = 4;
    child_choice.read_back_fingers = 4;
    child_choice.read_back_scales = vec![1.0];
    let ok = SpecReport {
        pdk: "gf180mcuD".to_owned(),
        stressed: vec![child_choice.clone()],
        ..Default::default()
    };
    assert_eq!(estimate_problems(&ok), Vec::<String>::new());

    let mut wrong_readback = child_choice;
    wrong_readback.fingers = 4;
    wrong_readback.own_scale = 0.5;
    wrong_readback.scales = vec![1.0];
    wrong_readback.read_back_scales = vec![1.0];
    let bad = SpecReport {
        pdk: "gf180mcuD".to_owned(),
        stressed: vec![wrong_readback],
        ..Default::default()
    };
    assert_eq!(
        estimate_problems(&bad),
        [
            "the check's sessions on gf180mcuD simulate extracted MOSFETs at \
             estimated_diffusion_stress's scale 1, where //blocks/inverter:inverter's choice \
             gives 0.5",
            "ngspice simulated the check's extracted fingers on gf180mcuD at \
             estimated_diffusion_stress's scale 1, where //blocks/inverter:inverter's choice \
             gives 0.5",
        ]
    );
}

#[test]
fn print_summary_includes_resting_lines_only_when_child_forms_present() {
    let mut plain = report(Netlist::SCHEMATIC);
    plain.errors.clear();
    plain.resting = vec![
        "without the stress of the diffusion's length, as its transistors have no sa or sb"
            .to_owned(),
    ];
    let mut plain_lines = Vec::new();
    print_summary(&plain, &Listed::new(), &HashMap::new(), &mut |line| {
        plain_lines.push(line)
    })
    .unwrap();
    assert!(!plain_lines.iter().any(|l| l.contains("without the stress")));

    let mut spliced = plain;
    spliced.child_forms = vec![ChildForm {
        field: "first".to_owned(),
        target: "//blocks/inverter:inverter".to_owned(),
        form: child_form::Form::EXTRACTED.into(),
        module: "inverter_0123_extracted".to_owned(),
        ..Default::default()
    }];
    spliced.resting = vec![
        "with first as extracted from its layout; the wiring between buffer's children isn't drawn"
            .to_owned(),
        "first: with the PDK package's rough estimate of the diffusion's stress".to_owned(),
    ];
    let mut spliced_lines = Vec::new();
    print_summary(&spliced, &Listed::new(), &HashMap::new(), &mut |line| {
        spliced_lines.push(line)
    })
    .unwrap();
    assert_eq!(
        spliced_lines[0..3],
        [
            "Spec report for //blocks/ota:ota on sky130A (ota_0123), before layout:",
            "  with first as extracted from its layout; the wiring between buffer's children isn't \
             drawn",
            "  first: with the PDK package's rough estimate of the diffusion's stress",
        ]
    );
}

#[test]
fn a_reduction_of_the_extracted_wiring_is_described_and_printed() {
    use spec_report_rust_proto::ledare::{Pex, pex::Level};

    let mut rep = report(Netlist::EXTRACTED);
    rep.errors.clear();
    assert_eq!(describe_pex(&rep), None);
    let mut said = |stated: Level, used: Level| {
        rep.pex = MessageField::some(Pex {
            stated: stated.into(),
            used: used.into(),
            extracted_nodes: 729,
            simulated_nodes: 35,
            ..Default::default()
        });
        describe_pex(&rep).unwrap()
    };
    assert_eq!(
        said(Level::REDUCED, Level::FULL),
        "The full extraction: `pex = \"reduced\"` found no smaller wiring worth using"
    );
    let reduced = said(Level::AGGRESSIVELY_REDUCED, Level::REDUCED);
    assert_eq!(
        reduced,
        "An approximation of the layout: its extracted wiring reduced, from 729 \
         nodes to 35, by `pex = \"aggressively_reduced\"`"
    );
    let mut lines = Vec::new();
    print_summary(&rep, &Listed::new(), &HashMap::new(), &mut |line| {
        lines.push(line)
    })
    .unwrap();
    assert_eq!(lines[1], format!("  {reduced}"));
    let level = Level::CAPACITANCE_ONLY;
    rep.pex.get_or_insert_default().stated = level.into();
    rep.pex.get_or_insert_default().used = level.into();
    assert_eq!(
        describe_pex(&rep).unwrap(),
        "An approximation of the layout: its extracted wiring reduced to capacitance alone, from \
         729 nodes to 35, by `pex = \"capacitance_only\"`"
    );
}

#[test]
fn the_blocks_whose_extractions_are_simulated_are_described() {
    use spec_report_rust_proto::ledare::{ChildForm, Pex, child_form::Form, pex::Level};

    let mut rep = report(Netlist::SCHEMATIC);
    assert_eq!(describe_extractions(&rep), None);
    let extracted = |field: &str, used: Option<Level>| ChildForm {
        field: field.to_owned(),
        target: format!("//{field}:{field}"),
        form: Form::EXTRACTED.into(),
        pex: used.map_or_else(MessageField::none, |used| {
            MessageField::some(Pex {
                used: used.into(),
                extracted_nodes: 729,
                simulated_nodes: 35,
                ..Default::default()
            })
        }),
        ..Default::default()
    };
    rep.child_forms = vec![
        extracted("cdac", Some(Level::REDUCED)),
        ChildForm {
            field: "comparator".to_owned(),
            form: Form::SCHEMATIC.into(),
            children: vec![
                extracted("preamp", None),
                extracted("pump", Some(Level::FULL)),
            ],
            ..Default::default()
        },
        ChildForm {
            unplaced: true,
            ..extracted("absent", None)
        },
    ];
    assert_eq!(
        describe_extractions(&rep).unwrap(),
        "Simulated with the extracted wiring of cdac (//cdac:cdac) reduced from 729 nodes to 35, \
         comparator/preamp (//preamp:preamp) in full and comparator/pump (//pump:pump) in full, \
         by `pex_overrides`; the rest is schematic"
    );
}

#[test]
fn postlayout_subsets_are_described_and_printed() {
    use spec_report_rust_proto::ledare::{PostlayoutSubset, SampleSubset};

    let mut rep = report(Netlist::EXTRACTED);
    rep.errors.clear();
    rep.expectations[1].evaluations = 25;
    rep.postlayout_subsets = vec![
        PostlayoutSubset {
            test: "test_offset".to_owned(),
            full_conditions: 225,
            subset_conditions: 25,
            samples: vec![],
            why: "225 extracted corners exceed the budget".to_owned(),
            ..Default::default()
        },
        PostlayoutSubset {
            test: "test_mc".to_owned(),
            full_conditions: 1,
            subset_conditions: 1,
            samples: vec![SampleSubset {
                measure: "spread".to_owned(),
                full_samples: 50,
                subset_samples: 20,
                ..Default::default()
            }],
            why: "50 extracted MC samples exceed the budget".to_owned(),
            ..Default::default()
        },
    ];
    assert_eq!(
        describe_postlayout_subsets(&rep),
        [
            "test_offset ran a post-layout subset of 25 of 225 conditions, leaving 200 unchecked \
             after layout: 225 extracted corners exceed the budget",
            "test_mc ran a post-layout subset of 20 of 50 Monte Carlo samples for spread: 50 \
             extracted MC samples exceed the budget",
        ]
    );
    let mut lines = Vec::new();
    print_summary(&rep, &Listed::new(), &HashMap::new(), &mut |line| {
        lines.push(line)
    })
    .unwrap();
    assert!(lines.iter().any(|l| l
        == "  test_offset ran a post-layout subset of 25 of 225 conditions, leaving 200 \
            unchecked after layout: 225 extracted corners exceed the budget"));
    assert!(
        lines.iter().any(|l| l.contains("over 25/225 conditions")),
        "{lines:?}"
    );
}

#[test]
fn a_groups_condition_is_said_by_its_record() {
    use measurement_rust_proto::ledare::{ConditionReduction, Group};
    let over = |axes: &[&str]| ConditionReduction {
        over: axes.iter().map(|a| (*a).to_owned()).collect(),
        ..Default::default()
    };
    // The comparator's spread over its input: no kept axis, and the
    // condition's nominal corner, temperature and supply, which every
    // condition of its test has, unsaid.
    let nominal = condition();
    let input = Group {
        reductions: vec![over(&["input"])],
        ..Default::default()
    };
    assert_eq!(
        describe_group_condition(&nominal, &input),
        Ok("over input".to_owned())
    );
    // A drift at each corner and supply, its kept axes by their values, a
    // block's own axis's values its swept ones, then each collapsed axis,
    // the condition's own first.
    let mut kept = condition();
    kept.temperature = MessageField::none();
    kept.swept = vec![NamedQuantity {
        name: "iin".to_owned(),
        quantity: MessageField::some(quantity(2e-05, "A")),
        ..Default::default()
    }];
    let drift = Group {
        kept: vec!["corner".to_owned(), "supply".to_owned(), "iin".to_owned()],
        reductions: vec![over(&["passive_corner"]), over(&["code", "temperature"])],
        ..Default::default()
    };
    assert_eq!(
        describe_group_condition(&kept, &drift),
        Ok("ss, vdd 1.62 V, iin=2e-05 A, over passive corner, temperature and code".to_owned())
    );
}

#[test]
fn a_label_held_at_groups_counts_its_groups_in_every_line() {
    use measurement_rust_proto::ledare::{ConditionReduction, Group};
    use spec_report_rust_proto::ledare::PostlayoutSubset;
    // The offset's spread over the temperature at each corner, after a
    // layout whose subset runs ss's group alone, 2 of the test's 4
    // conditions: one group, which falls short.
    let mut rep = report(Netlist::EXTRACTED);
    rep.errors.clear();
    let mut spread = rep.expectations[1]
        .worst
        .as_option()
        .expect("a worst")
        .clone();
    let mut kept = condition();
    kept.temperature = MessageField::none();
    spread.condition = MessageField::some(kept);
    spread.group = MessageField::some(Group {
        kept: vec!["corner".to_owned()],
        conditions: vec![2, 3],
        reductions: vec![ConditionReduction {
            over: vec!["temperature".to_owned()],
            per: vec!["corner".to_owned()],
            ..Default::default()
        }],
        ..Default::default()
    });
    rep.measurements = vec![spread.clone()];
    rep.expectations[1].worst = MessageField::some(spread.clone());
    rep.expectations[1].evaluations = 1;
    rep.expectations[1].failures = 1;
    rep.postlayout_subsets = vec![PostlayoutSubset {
        test: "test_offset".to_owned(),
        full_conditions: 4,
        subset_conditions: 2,
        why: "the slow corner alone after layout".to_owned(),
        ..Default::default()
    }];
    let mut lines = Vec::new();
    print_summary(&rep, &Listed::new(), &HashMap::new(), &mut |line| {
        lines.push(line)
    })
    .unwrap();
    // The subset's line says the conditions that it ran; the label's, its
    // group, never a fraction of the conditions.
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("  test_offset ran a post-layout subset of 2 of 4 conditions")),
        "{lines:?}"
    );
    let offset = lines
        .iter()
        .find(|l| l.contains("test_offset/offset"))
        .expect("the offset's line");
    assert!(
        offset.contains(") at each corner (1 group): ") && !offset.contains("conditions"),
        "{offset}"
    );
    // A gain held at conditions keeps its words.
    assert!(
        lines
            .iter()
            .any(|l| l.contains("test_gain/gain") && l.ends_with(" over 1 conditions")),
        "{lines:?}"
    );
    // Its shortfall, and an entry that lists a label that passes, in groups.
    let found = problems(&rep, &Listed::new(), &[]).unwrap();
    assert!(
        found
            .iter()
            .any(|p| p.starts_with("offset: offset falls short at 1 of 1 group(s), which")),
        "{found:?}"
    );
    rep.expectations[1].passed = true;
    rep.expectations[1].failures = 0;
    let found = problems(&rep, &listed(&[(("test_offset", "offset"), "why")]), &[]).unwrap();
    assert!(
        found
            .iter()
            .any(|p| p
                .ends_with("which meets its limit at all its 1 group(s): remove it from the list")),
        "{found:?}"
    );
}

#[test]
fn a_label_of_two_expectations_that_group_apart_says_each_grouping() {
    use measurement_rust_proto::ledare::{ConditionReduction, Group};
    // The offset's spread over the temperature at each corner and over the
    // corner at each temperature, under one label, each its own
    // expectation's, as the records name them.
    let mut rep = report(Netlist::SCHEMATIC);
    rep.errors.clear();
    let base = rep.expectations[1]
        .worst
        .as_option()
        .expect("a worst")
        .clone();
    let grouped = |expectation: i32, kept: &str, over: &str, conditions: Vec<i32>| {
        let mut m = base.clone();
        m.group = MessageField::some(Group {
            kept: vec![kept.to_owned()],
            conditions,
            reductions: vec![ConditionReduction {
                over: vec![over.to_owned()],
                per: vec![kept.to_owned()],
                ..Default::default()
            }],
            expectation,
            ..Default::default()
        });
        m
    };
    rep.measurements = vec![
        grouped(0, "corner", "temperature", vec![0, 1]),
        grouped(0, "corner", "temperature", vec![2, 3]),
        grouped(1, "temperature", "corner", vec![0, 2]),
    ];
    rep.expectations[1].worst = MessageField::some(rep.measurements[0].clone());
    rep.expectations[1].evaluations = 3;
    let mut lines = Vec::new();
    print_summary(&rep, &Listed::new(), &HashMap::new(), &mut |line| {
        lines.push(line)
    })
    .unwrap();
    let offset = lines
        .iter()
        .find(|l| l.contains("test_offset/offset"))
        .expect("the offset's line");
    assert!(
        offset.contains(") several groupings: at each corner (2 groups): ")
            && offset.contains("; at each temperature (1 group): "),
        "{offset}"
    );
}

#[test]
fn a_geometric_statistics_value_says_that_its_estimate_is_geometric() {
    // A factor, 1.02, or a mean of logarithms reads otherwise as an
    // arithmetic statistic's (`Sampled.geometric`).
    let mut factor = measured(1.05, "1");
    factor.sampled = MessageField::some(Sampled {
        estimate: 1.02,
        samples: 30,
        confidence: 0.95,
        geometric: true,
        ..Default::default()
    });
    assert_eq!(
        describe_value(&factor),
        "1.05 (the 95% bound of 30 samples' geometric estimate 1.02)"
    );
    factor.sampled.as_option_mut().unwrap().geometric = false;
    assert_eq!(
        describe_value(&factor),
        "1.05 (the 95% bound of 30 samples' estimate 1.02)"
    );
}
