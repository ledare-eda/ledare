// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Every pool family's program refuses a readings file whose kind is
//! missing or another check's (readings.proto's `PoolReadings.kind`, the
//! hot carrier check's `HotCarriersReadings.kind`), as its tool's
//! `readings` can't stop a wrapper of the program that hides it
//! (proposals/done/pdk_packages.md, "Step 2's toolbox split", What is left to
//! decide, 2): each program, run as its action runs it on a fixture of its
//! check, of the fixture's readings with no kind, then with another
//! check's, fails with the words of `held_kind`, writing no report.

use std::path::PathBuf;

use buffa::Message;
use channel_readings_rust_proto::ledare::HotCarriersReadings;
use passive_corner_reports::{Check, Reads, on_fixture, runfile};
use readings_rust_proto::ledare::PoolReadings;

/// `check`'s fixture's readings with their kind `kind`.
fn of_kind(check: &Check, kind: &str) -> Vec<u8> {
    let bytes = std::fs::read(&check.readings).expect("the fixture's readings");
    if check.hot {
        let mut found = HotCarriersReadings::decode_from_slice(&bytes).expect("the readings");
        found.kind = kind.to_string();
        found.encode_to_vec()
    } else {
        let mut found = PoolReadings::decode_from_slice(&bytes).expect("the readings");
        found.kind = kind.to_string();
        found.encode_to_vec()
    }
}

/// Runs `check`'s program on its fixture's readings of `kind`: whether it
/// succeeded, and what it wrote to stderr.
fn ran(check: &Check, name: &str, kind: &str) -> (bool, String) {
    let input = check.scratch.join(format!("{name}.readings.binpb"));
    let output = check.scratch.join(format!("{name}.report.binpb"));
    std::fs::write(&input, of_kind(check, kind)).expect("the readings");
    let found = std::process::Command::new(&check.program)
        .args(&check.arguments)
        .arg(format!("--readings={}", input.display()))
        .arg(format!("--report={}", output.display()))
        .output()
        .expect("the check's program");
    assert!(
        found.status.success() || !output.exists(),
        "{name}: a failed program wrote a report"
    );
    (
        found.status.success(),
        String::from_utf8_lossy(&found.stderr).into_owned(),
    )
}

/// Holds `check`'s program, of the readings `own`, to refusing its
/// fixture's readings of no kind and of `other`'s.
fn refuses(check: &Check, own: &str, other: &str) {
    let (passed, words) = ran(check, "none", "");
    assert!(!passed, "{own}: readings of no kind passed");
    assert!(
        words.contains(&format!(
            "ValueError: the readings state no kind: the program reads the '{own}' check's \
             readings"
        )),
        "{own}: {words}"
    );
    let (passed, words) = ran(check, "other", other);
    assert!(!passed, "{own}: {other}'s readings passed");
    assert!(
        words.contains(&format!(
            "ValueError: the readings are the '{other}' check's, not the '{own}' check's that \
             the program reads"
        )),
        "{own}: {words}"
    );
}

/// The check of `program` on the fixture `case` of the generator whose
/// files `fixtures` gives, reading `reads`.
fn check(program: &str, fixtures: &str, case: (&str, &str), reads: Reads, name: &str) -> Check {
    on_fixture(runfile(program), fixtures, case, reads, name)
}

fn configs(variables: &[&str]) -> Vec<PathBuf> {
    variables.iter().map(|v| runfile(v)).collect()
}

#[test]
fn the_voltage_check_refuses_another_kind() {
    let found = check(
        "VOLTAGES_PROGRAM",
        "VOLTAGES_FIXTURES",
        ("simulated", "gf180mcuD"),
        Reads {
            pool_answers: Some(runfile("GF180MCUD_POOL_ANSWERS")),
            configs: configs(&["GF180MCUD_VOLTAGES_CONFIG"]),
            ..Reads::default()
        },
        "voltages",
    );
    refuses(&found, "voltages", "diode_bias");
}

#[test]
fn the_diode_bias_check_refuses_another_kind() {
    let found = check(
        "DIODE_BIAS_PROGRAM",
        "DIODE_BIAS_FIXTURES",
        ("below", "gf180mcuD"),
        Reads {
            pool_answers: Some(runfile("GF180MCUD_POOL_ANSWERS")),
            configs: configs(&["GF180MCUD_DIODE_BIAS_CONFIG", "GF180MCUD_VOLTAGES_CONFIG"]),
            ..Reads::default()
        },
        "diode_bias",
    );
    refuses(&found, "diode_bias", "voltages");
}

#[test]
fn the_high_voltage_wells_check_refuses_another_kind() {
    let found = check(
        "HIGH_VOLTAGE_WELLS_PROGRAM",
        "HIGH_VOLTAGE_WELLS_FIXTURES",
        ("simulated", "sky130A"),
        Reads {
            cells: true,
            pool_answers: Some(runfile("SKY130A_POOL_ANSWERS")),
            configs: configs(&["SKY130A_HIGH_VOLTAGE_WELLS_CONFIG"]),
            ..Reads::default()
        },
        "high_voltage_wells",
    );
    refuses(&found, "high_voltage_wells", "voltages");
}

#[test]
fn the_resistor_current_checks_refuse_each_others_kind() {
    for (program, config, own, other) in [
        (
            "RESISTOR_CURRENTS_PROGRAM",
            "GF180MCUD_RESISTOR_CURRENTS_CONFIG",
            "resistor_currents",
            "preferred_resistor_currents",
        ),
        (
            "PREFERRED_RESISTOR_CURRENTS_PROGRAM",
            "GF180MCUD_RESISTOR_CURRENTS_CONFIG",
            "preferred_resistor_currents",
            "resistor_currents",
        ),
    ] {
        let found = check(
            program,
            "RESISTOR_CURRENTS_FIXTURES",
            ("simulated", "gf180mcuD"),
            Reads {
                pool_answers: Some(runfile("GF180MCUD_POOL_ANSWERS")),
                configs: configs(&[config]),
                ..Reads::default()
            },
            own,
        );
        refuses(&found, own, other);
    }
}

#[test]
fn the_hot_carrier_check_refuses_another_kind() {
    let found = Check {
        hot: true,
        ..check(
            "HOT_CARRIERS_PROGRAM",
            "HOT_CARRIERS_FIXTURES",
            ("made_up", "gf180mcuD"),
            Reads {
                pool_answers: Some(runfile("GF180MCUD_POOL_ANSWERS")),
                configs: configs(&["GF180MCUD_HOT_CARRIERS_CONFIG"]),
                ..Reads::default()
            },
            "hot_carriers",
        )
    };
    refuses(&found, "hot_carriers", "electromigration");
}

#[test]
fn the_electromigration_check_refuses_another_kind() {
    let found = check(
        "ELECTROMIGRATION_PROGRAM",
        "ELECTROMIGRATION_FIXTURES",
        ("inverter", "gf180mcuD"),
        Reads {
            cells: true,
            configs: configs(&["GF180MCUD_ELECTROMIGRATION_CONFIG"]),
            ..Reads::default()
        },
        "electromigration",
    );
    refuses(&found, "electromigration", "voltages");
}

#[test]
fn the_poly_checks_refuse_each_others_kind() {
    for (program, config, own, other) in [
        (
            "POLY_CURRENTS_PROGRAM",
            "GF180MCUD_POLY_CURRENTS_CONFIG",
            "poly_currents",
            "narrow_poly",
        ),
        (
            "NARROW_POLY_PROGRAM",
            "GF180MCUD_NARROW_POLY_CONFIG",
            "narrow_poly",
            "poly_currents",
        ),
    ] {
        let found = check(
            program,
            "CONFORMANCE_FIXTURES",
            ("poly", "gf180mcuD"),
            Reads {
                cells: true,
                pool_answers: Some(runfile("GF180MCUD_POOL_ANSWERS")),
                configs: configs(&[config]),
                ..Reads::default()
            },
            own,
        );
        refuses(&found, own, other);
    }
}
