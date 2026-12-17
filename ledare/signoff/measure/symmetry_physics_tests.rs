// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The calibration's units simulated, as their pool simulates them:
//! operating_point_test.py's `UnitSigmaTest` and `PassiveUnitsTest`, each
//! unit's samples planned as the pool plans them (`samples_of`,
//! `plan_stage`), compiled as the ngspice simulator's compile program
//! compiles the stage (`batch_compile::compile_stage`), each session's
//! request simulated by its solve program on its set's copy of the PDK's
//! models, as a `LedareSimulate` action runs it, read as the next stage
//! reads them through the stage's index, each session held to what it read
//! back of the stress (`data_of`), measured (`measured`) and reduced
//! (`reduce`). Each session's time is printed, of 32 seeds.
//!
//! A statistic is held to what the test expects within the interval that
//! its samples' number gives at 99.9 % (ledare/spec/sampling_error.py's
//! `assert_sigma`): of 100 samples, a spread of the population between
//! the estimate's sqrt(99 / 151.934) and sqrt(99 / 59.128) times, the
//! chi-square distribution's quantiles of 99 degrees at 0.05 % and 99.95 %
//! (scipy's `chdtri(99, 0.0005)` and `chdtri(99, 0.9995)`); of another
//! estimate of 100 samples, their ratio between 1 / sqrt(1.95261) and
//! 1 / sqrt(0.51213), the F distribution's of 99 and 99 degrees
//! (`fdtri(99, 99, 0.9995)` and `fdtri(99, 99, 0.0005)`).

use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::Instant;

use buffa::{EnumValue, Message, MessageField};
use calibration_rust_proto::ledare::calibration_plan::Calibration as Requested;
use calibration_rust_proto::ledare::{CalibrationBatch, CalibrationPlan};
use circuit_rust_proto::ledare::{Device, Mosfet, Package, PdkCapacitor, Polarity, device};
use estimate_part_rust_proto::ledare::EstimatePart;
use preparation_rust_proto::ledare::spec::PreparedInvocation;
use quantity_rust_proto::ledare::Quantity;
use request_rust_proto::ledare::toolbox::ngspice::{SessionRequest, output};
use spec_decode::stages::Stages;

use crate::symmetry_plan::{Calibration, identity_digest, measured};
use crate::symmetry_readings::{Reduced, reduce};
use crate::symmetry_testing::{
    Fixed, block, config, given, package, pdk, poly, runfile, unit_of_member,
};
use signoff_prepared::Process;
use signoff_prepared::{Stage, data_of, plan_stage};

/// The chi-square quantiles of 99 degrees at 0.05 % and 99.95 %.
const CHI2_HIGH: f64 = 151.934_011_219_307_45;
const CHI2_LOW: f64 = 59.128_187_989_917_42;
/// The F distribution's quantiles of 99 and 99 degrees at 99.95 % and 0.05 %.
const F_HIGH: f64 = 1.952_611_538_640_571_4;
const F_LOW: f64 = 0.512_134_636_209_417_5;

/// The path of the runfile that the environment's `variable` names.
fn located(variable: &str) -> PathBuf {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).expect("the runfile's path");
    runfiles.rlocation(&path).expect("the runfile")
}

/// A directory of the test's own, `name`, made anew.
fn directory(name: &str) -> PathBuf {
    let found = std::env::var_os("TEST_TMPDIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join(name);
    let _ = std::fs::remove_dir_all(&found);
    std::fs::create_dir_all(&found).unwrap();
    found
}

/// What a unit's samples gave: each sample's difference, and the
/// calibration reduced.
struct Simulated {
    batch: CalibrationBatch,
    reduced: Reduced,
}

/// A unit's samples as the pool plans them: the PDK, the block, the
/// extraction's bytes, the plan, the stage of the samples, and Ledare's
/// estimates that its compile program is given.
struct Staged {
    pdk: Process,
    dut: Package,
    extraction: Vec<u8>,
    plan: CalibrationPlan,
    stage: Stage,
    estimates: Vec<EstimatePart>,
}

/// A pool of no stage, of a plan that simulated nothing.
fn no_stages() -> Stages {
    // SAFETY: no directory, which nothing writes.
    unsafe { Stages::new(Vec::new(), Vec::new(), Vec::new()) }.expect("no stages")
}

/// `samples` samples of the unit `item` on the PDK `name`, dealing
/// Ledare's estimates `estimates`, each a part's bytes, but those of
/// `declined`, planned as the pool plans them; the estimates that its
/// compile program is given, these and, of gf180mcuD, its estimate of each
/// finger's stress.
fn staged(
    name: &str,
    item: Requested,
    samples: u32,
    estimates: Vec<Vec<u8>>,
    declined: &[&str],
) -> Staged {
    let pdk = pdk(name);
    let dut: Package = package(vec![block("dut", vec![], &[], vec![], vec![], vec![])]);
    let mut calibration = Calibration::of(
        &given(&pdk, &dut, "", estimates.clone()),
        pdk.clone(),
        dut.clone(),
        None,
        samples,
    )
    .unwrap();
    // A unit's, which the block's own groups don't ask for, its estimates
    // as the loader reads them.
    calibration.declined = declined.iter().map(|d| d.to_string()).collect();
    calibration.needs_units = true;
    calibration.estimated = estimates
        .iter()
        .map(|part| estimates::parsed(name, part).unwrap())
        .collect();
    calibration.needs_operating_point = false;
    // A MOSFET's unit is of the typical DC state's operating point.
    let plan = CalibrationPlan {
        identity_digest: identity_digest(&pdk, &dut, &calibration.extraction, None),
        samples,
        has_operating_point: item.unit.is_set(),
        calibrations: vec![item],
        ..Default::default()
    };
    let next = calibration.samples_of(plan.clone()).unwrap();
    let stage = plan_stage(
        &Fixed(next),
        "identity",
        &calibration.taken().unwrap(),
        None,
        &no_stages(),
        3,
        0,
    )
    .unwrap();
    let mut parts: Vec<EstimatePart> = estimates
        .iter()
        .map(|part| estimates::parsed(name, part).unwrap())
        .collect();
    if name == "gf180mcuD" {
        parts.push(estimates::parsed(name, &runfile("GF180MCUD_STRESS_COEFFICIENTS")).unwrap());
    }
    Staged {
        pdk,
        dut,
        extraction: calibration.extraction.clone(),
        plan,
        stage,
        estimates: parts,
    }
}

/// The ngspice simulator's configuration of the PDK `name`, its compile
/// program given `estimates`.
fn compile_config(
    staged: &Staged,
    name: &str,
    estimates: Vec<EstimatePart>,
) -> batch_compile::PdkConfig {
    let cell_devices = sim_compile::deck::load_cell_devices(&runfile(&format!(
        "{}_CELL_DEVICES",
        name.to_uppercase()
    )))
    .unwrap();
    batch_compile::PdkConfig {
        pdk: staged.pdk.descriptor.clone(),
        simulation: config(name),
        cards: crate::symmetry_testing::cards(name),
        cell_devices,
        facts: Some(staged.pdk.facts.clone()),
        estimates,
    }
}

/// The solver's kernel run on `request`, a request's file, writing its
/// session's directory `directory`, its plots the files that the request
/// names, of the models under `models`, as a `LedareSimulate` action runs
/// it, with a deadline of 600 s.
fn kernel(request: &Path, directory: &Path, models: &Path) -> Output {
    let given = SessionRequest::decode_from_slice(&std::fs::read(request).unwrap()).unwrap();
    std::fs::create_dir_all(directory).unwrap();
    let plots: Vec<String> = given
        .outputs
        .iter()
        .filter(|found| found.kind.as_known() == Some(output::Kind::PLOT))
        .map(|found| format!("--plot={}", directory.join(&found.result).display()))
        .collect();
    std::process::Command::new(located("KERNEL"))
        .arg(format!("--request={}", request.display()))
        .arg(format!(
            "--output={}",
            directory.join(spec_decode::results::SESSION).display()
        ))
        .args(plots)
        .arg(format!("--model-root={}", models.display()))
        .arg("--timeout-s=600")
        .output()
        .unwrap()
}

/// What a unit's samples ran as: as it was planned (`staged`), and its
/// stages, through which they are read.
struct Ran {
    pdk: Process,
    dut: Package,
    extraction: Vec<u8>,
    plan: CalibrationPlan,
    invocation: PreparedInvocation,
    stages: Stages,
}

/// `staged`'s samples, compiled as the compile program compiles them, each
/// session's request simulated as the pool simulates it, on the models
/// that deal mismatch, in `here`.
fn ran(
    name: &str,
    item: Requested,
    samples: u32,
    estimates: Vec<Vec<u8>>,
    declined: &[&str],
    here: &str,
) -> Ran {
    let staged = staged(name, item, samples, estimates, declined);
    let config = compile_config(&staged, name, staged.estimates.clone());
    let output = batch_compile::compile_stage(&config, &staged.stage.simulations, 0, None).unwrap();
    // Each sample deals mismatch, of the models of that set.
    assert!(output.compiled.members.iter().all(|m| m.set == "mismatch"));
    let models = located(&format!("{}_MISMATCH_MODELS", name.to_uppercase()));
    let here = directory(here);
    let results: Vec<(String, PathBuf)> = ["ordinary", "mismatch"]
        .iter()
        .map(|set| (set.to_string(), here.join(format!("{set}_results"))))
        .collect();
    for (_, directory) in &results {
        std::fs::create_dir_all(directory).unwrap();
    }
    for (session, request) in &output.requests["mismatch"] {
        let path = here.join(format!("{session}.request.binpb"));
        std::fs::write(&path, request).unwrap();
        let started = Instant::now();
        let ran = kernel(&path, &results[1].1.join(session), &models);
        assert!(
            ran.status.success(),
            "the kernel of {session}: {}: {}",
            ran.status,
            String::from_utf8_lossy(&ran.stderr)
        );
        println!(
            "{name} {here:?}: session {session} of 32 seeds simulated in {:.2} s",
            started.elapsed().as_secs_f64()
        );
    }
    // SAFETY: the test's own directories, which nothing else writes while
    // it reads them.
    let stages = unsafe {
        Stages::new(
            vec![output.compiled],
            vec![staged.stage.simulations.clone()],
            results,
        )
    }
    .unwrap();
    Ran {
        pdk: staged.pdk,
        dut: staged.dut,
        extraction: staged.extraction,
        plan: staged.plan,
        invocation: staged.stage.plan.invocations[0].clone(),
        stages,
    }
}

/// `ran`'s samples, read as the next stage reads them, measured and
/// reduced.
fn simulated(
    name: &str,
    item: Requested,
    samples: u32,
    estimates: Vec<Vec<u8>>,
    declined: &[&str],
    here: &str,
) -> Simulated {
    let ran = ran(name, item, samples, estimates, declined, here);
    let sessions = data_of(&ran.invocation, &ran.stages, &ran.invocation.id).unwrap();
    let batch = measured(&ran.plan, &sessions).unwrap();
    let reduced = reduce(
        &ran.plan,
        std::slice::from_ref(&batch),
        &ran.pdk,
        &ran.dut,
        &ran.extraction,
        None,
    )
    .unwrap();
    Simulated { batch, reduced }
}

/// A spread's estimate of its samples, their number and its lower 95 %
/// bound, as spec.py's `sigma` gives them.
struct Statistic {
    estimate: f64,
    lower: f64,
    samples: i32,
}

/// The spread statistic of `values`, quantities of `unit`.
fn spread(values: impl Iterator<Item = f64>, unit: &str) -> Statistic {
    let samples: Vec<Quantity> = values
        .map(|value| Quantity {
            value: Some(value),
            unit: Some(unit.to_string()),
            ..Default::default()
        })
        .collect();
    let found = expectations::statistics::sigma(&samples).unwrap().0;
    Statistic {
        estimate: found.estimate,
        lower: found.lower,
        samples: found.samples,
    }
}

/// Fails unless the population's spread, of which `found` is the estimate
/// of `samples` samples, may be `expected` (sampling_error.py's
/// `assert_sigma` without `of`), of 100 samples.
fn assert_sigma(found: &Statistic, expected: f64) {
    assert_eq!(found.samples, 100);
    let (low, high) = (
        found.estimate * (99.0 / CHI2_HIGH).sqrt(),
        found.estimate * (99.0 / CHI2_LOW).sqrt(),
    );
    assert!(
        low <= expected && expected <= high,
        "{} puts the population's between {low} and {high}, which excludes {expected}",
        found.estimate
    );
}

/// A MOSFET unit of `pdk`'s core class of `polarity`, a 2 x 1 um finger.
fn mosfet(name: &str, polarity: Polarity) -> Mosfet {
    let pdk = pdk(name);
    let class = pdk
        .device_classes
        .iter()
        .find(|class| class.name == "core")
        .unwrap();
    let cell = if polarity == Polarity::NMOS {
        &class.nmos.cell
    } else {
        &class.pmos.cell
    };
    Mosfet {
        cell: cell.clone(),
        polarity: EnumValue::from(polarity),
        ..unit_of_member(&pdk, 2000)
    }
}

/// Replaces operating_point_test.py's
/// `UnitSigmaTest.test_the_current_mirrors_unit`: two of the current
/// mirror's units at 5 uA, over 100 samples on GF180MCU, are as far apart
/// at one sigma as proposals/done/matching.md's probe measured them over
/// 100 of ngspice's draws, 5.2 mV; the lower 95 % bound, which the drops'
/// limit takes, 0.8963 times the estimate.
#[test]
fn physics_the_current_mirrors_unit() {
    let found = simulated(
        "gf180mcuD",
        Requested {
            unit: MessageField::some(mosfet("gf180mcuD", Polarity::NMOS)),
            amperes: 5e-6,
            ..Default::default()
        },
        100,
        vec![],
        &[],
        "unit",
    );
    let statistic = spread(found.batch.differences.iter().map(|d| d.volts), "V");
    assert_eq!(statistic.samples, 100);
    let ratio = statistic.estimate / 5.2e-3;
    assert!(
        ratio / F_HIGH.sqrt() <= 1.0 && 1.0 <= ratio / F_LOW.sqrt(),
        "{}",
        statistic.estimate
    );
    assert!((statistic.lower / statistic.estimate - 0.8963).abs() <= 1e-4);
    assert_eq!(found.reduced.sigmas[0].1, statistic.lower);
}

/// Replaces calibration_test.py's `test_simulator_errors_fail_the_action`,
/// apart from a session without its result (symmetry_plan_tests.rs's
/// `a_session_without_its_result_fails_the_stage_after`): a session that
/// ngspice fails, here of models that aren't where its netlist includes
/// them, fails the solver's invocation, its exit status 1 with the
/// solver's words, which fail the stage's `LedareSimulate` action, and
/// writes no result for a stage after to read.
#[test]
fn physics_a_failed_solver_invocation_fails_its_action() {
    let staged = staged(
        "gf180mcuD",
        Requested {
            unit: MessageField::some(mosfet("gf180mcuD", Polarity::NMOS)),
            amperes: 5e-6,
            ..Default::default()
        },
        1,
        vec![],
        &[],
    );
    let here = directory("failed");
    let empty = here.join("no_models");
    std::fs::create_dir_all(&empty).unwrap();
    let config = compile_config(&staged, "gf180mcuD", staged.estimates.clone());
    let compiled =
        batch_compile::compile_stage(&config, &staged.stage.simulations, 0, None).unwrap();
    let requests = &compiled.requests["mismatch"];
    assert_eq!(requests.len(), 1);
    let (session, request) = requests.iter().next().unwrap();
    let path = here.join("request.binpb");
    std::fs::write(&path, request).unwrap();
    let result = here.join(session);
    let output = kernel(&path, &result, &empty);
    let said = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{said}");
    let included = empty.join("gf180mcuD/libs.tech/ngspice/design.ngspice");
    assert!(
        said.starts_with(&format!(
            "ngspice failed:\nError: Could not find include file {}\n",
            included.display()
        )),
        "{said}"
    );
    assert!(!result.join(spec_decode::results::SESSION).exists());
}

/// A gf180mcuD MOSFET's session, simulated with Ledare's estimate of each
/// finger's stress, is refused by its compile program where it isn't given
/// that estimate's coefficients, whose read-back it can't hold to them;
/// given them, its session reads back what its netlist states, which the
/// stage after reads.
#[test]
fn physics_a_session_read_without_its_stress_coefficients_is_refused() {
    let unit = || Requested {
        unit: MessageField::some(mosfet("gf180mcuD", Polarity::NMOS)),
        amperes: 5e-6,
        ..Default::default()
    };
    let staged = staged("gf180mcuD", unit(), 1, vec![], &[]);
    let config = compile_config(&staged, "gf180mcuD", Vec::new());
    let Err(batch_compile::BatchError::Usage(words)) =
        batch_compile::compile_stage(&config, &staged.stage.simulations, 0, None)
    else {
        panic!("compiled without the coefficients");
    };
    assert!(
        words.contains("no stress estimate coefficients were given"),
        "{words}"
    );
    let ran = ran("gf180mcuD", unit(), 1, vec![], &[], "coefficiented");
    assert!(data_of(&ran.invocation, &ran.stages, &ran.invocation.id).is_ok());
}

/// Replaces operating_point_test.py's `UnitSigmaTest.test_a_pmos_and_sky130`:
/// a PMOS unit, fed from its drain, and SKY130's subcircuits, over 16
/// samples: millivolts, as for the NMOS, an order of magnitude.
#[test]
fn physics_a_pmos_and_sky130() {
    for (name, polarity) in [("gf180mcuD", Polarity::PMOS), ("sky130A", Polarity::NMOS)] {
        let found = simulated(
            name,
            Requested {
                unit: MessageField::some(mosfet(name, polarity)),
                amperes: 5e-6,
                ..Default::default()
            },
            16,
            vec![],
            &[],
            &format!("unit_{name}"),
        );
        let estimate = spread(found.batch.differences.iter().map(|d| d.volts), "V").estimate;
        assert!(1e-3 < estimate && estimate < 20e-3, "{name}: {estimate}");
    }
}

/// A unit of `member`, a resistor or a capacitor (mirror.py's `unit_of`).
fn unit_of(member: &Device) -> Requested {
    Requested {
        passive: MessageField::some(signoff_symmetry::groups::unit_of(member)),
        ..Default::default()
    }
}

/// The relative differences' spread and the mean value of `found`.
fn passive(found: &Simulated) -> (Statistic, f64) {
    let statistic = spread(found.batch.differences.iter().map(|d| d.relative), "1");
    let (_, unit) = &found.reduced.units[0];
    assert_eq!(unit.spread, statistic.lower);
    (statistic, unit.value)
}

/// Replaces operating_point_test.py's
/// `PassiveUnitsTest.test_gf180mcuDs_poly_with_ledares_estimate`: two units
/// of the voltage divider's 1 x 6 um poly_high on GF180MCU, over 100
/// samples that deal Ledare's estimated resistor mismatch, 3.47 % um of the
/// body, are sqrt(2) x 3.47 % / sqrt(6) apart at one sigma, less the heads'
/// share, which don't vary: 170 of the unit's 6345 ohms. Declined, they
/// don't vary.
#[test]
fn physics_gf180mcuds_poly_with_ledares_estimate() {
    let pdk = pdk("gf180mcuD");
    let member = poly(&pdk, "R", ["a", "b", "body"], 6000);
    let estimates = vec![runfile("GF180MCUD_ESTIMATED_RESISTOR_MISMATCH")];
    let found = simulated(
        "gf180mcuD",
        unit_of(&member),
        100,
        estimates.clone(),
        &[],
        "poly",
    );
    let (statistic, value) = passive(&found);
    assert!((value - 6345.0).abs() <= 5.0, "{value}");
    assert_sigma(
        &statistic,
        2f64.sqrt() * 0.0347 / 6f64.sqrt() * 6175.0 / 6345.0,
    );
    let declined = simulated(
        "gf180mcuD",
        unit_of(&member),
        8,
        estimates,
        &["estimated_resistor_mismatch"],
        "declined",
    );
    assert_eq!(declined.reduced.units[0].1.spread, 0.0);
}

/// A MIM capacitor of the PDK `name`, `side` nm square, of `multiplier`.
fn mim(name: &str, side: i64, multiplier: i32) -> Device {
    let pdk = pdk(name);
    let class = pdk
        .capacitor_classes
        .iter()
        .find(|class| class.name == "mim")
        .unwrap();
    Device {
        name: "X".to_string(),
        kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
            a: "n_a".to_string(),
            b: "n_b".to_string(),
            cell: class.cell.clone(),
            device_class: "mim".to_string(),
            width_nm: side,
            length_nm: side,
            multiplier,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// Replaces operating_point_test.py's `PassiveUnitsTest.test_gf180mcuDs_mim`:
/// GF180MCU's MIM capacitor of 5 x 5 um, by the mismatch that Ledare reads
/// from GF's documented matching, 5.27 % um, sqrt(2) x 1.05 % apart.
#[test]
fn physics_gf180mcuds_mim() {
    let found = simulated(
        "gf180mcuD",
        unit_of(&mim("gf180mcuD", 5000, 4)),
        100,
        vec![],
        &[],
        "mim",
    );
    let (statistic, value) = passive(&found);
    assert!((value - 54.5e-15).abs() <= 1e-15, "{value}");
    assert_sigma(&statistic, 2f64.sqrt() * 0.0527 / 5.0);
}

/// Replaces operating_point_test.py's
/// `PassiveUnitsTest.test_sky130s_poly_by_its_models`: SKY130's 0.35 x 19
/// um res_high_po, as its models draw it: its head, 589.99 ohms, varies by
/// 8.5 %, its body, 19 x 1112.41 ohms, by 3.47 % um over the root of its
/// area, and two units' difference by sqrt(2) times the root of their
/// squares' sum over the whole.
#[test]
fn physics_sky130s_poly_by_its_models() {
    let pdk = pdk("sky130A");
    let member = poly(&pdk, "R", ["a", "b", "body"], 19000);
    let found = simulated("sky130A", unit_of(&member), 100, vec![], &[], "sky130_poly");
    let (statistic, value) = passive(&found);
    assert!((value - 21726.0).abs() <= 200.0, "{value}");
    let (head, body) = (589.99, 19.0 * 1112.41);
    let relative = (head * 0.085f64).hypot(body * 0.0347 / (0.35f64 * 19.0).sqrt()) / (head + body);
    assert_sigma(&statistic, 2f64.sqrt() * relative);
}

/// Replaces operating_point_test.py's
/// `PassiveUnitsTest.test_sky130s_mim_by_its_models`: SKY130's 3 x 3 um MIM
/// capacitor, as its models draw it: its value varies by 2.8 % um over the
/// root of its area, each side 3 um less m3_dw's 0.025 um, and two units'
/// difference by sqrt(2) times it; its value 2 fF/um^2 of the area and 0.19
/// fF/um of the perimeter.
#[test]
fn physics_sky130s_mim_by_its_models() {
    let found = simulated(
        "sky130A",
        unit_of(&mim("sky130A", 3000, 1)),
        100,
        vec![],
        &[],
        "sky130_mim",
    );
    let (statistic, value) = passive(&found);
    let side = 3.0 - 0.025;
    let expected = (2.0 * side * side + 0.19 * 4.0 * side) * 1e-15;
    assert!((value - expected).abs() <= 0.1e-15, "{value}");
    assert_sigma(&statistic, 2f64.sqrt() * 0.028 / side);
}
