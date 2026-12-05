// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checks of the conformance suite's pool fixtures treat the
//! conditions that differ only in their passive corner alike: the voltage
//! check, the resistor current check and its guideline, the high-voltage
//! wells' check and the two poly checks, each run by its program on its
//! fixture's readings at one condition, relabelled to each passive corner,
//! write one report (passive_corner_testing.rs). The electromigration, the
//! diode bias and the hot carrier checks are held so in their own
//! packages, of their own fixtures.

use passive_corner_reports::{Reads, alike, at_each_passive_corner, on_fixture, runfile};

/// The conformance suite's generator's files, by their paths in the
/// runfiles.
const FIXTURES: &str = "CONFORMANCE_FIXTURES";

/// The answers of the pool's programs, `pdk`'s.
fn pool_answers(pdk: &str) -> Option<std::path::PathBuf> {
    Some(runfile(&format!("{}_POOL_ANSWERS", pdk.to_uppercase())))
}

#[test]
fn the_voltage_check_treats_passive_corners_alike() {
    let check = on_fixture(
        runfile("VOLTAGES_PROGRAM"),
        FIXTURES,
        ("voltage", "gf180mcuD"),
        Reads {
            pool_answers: pool_answers("gf180mcuD"),
            configs: vec![runfile("GF180MCUD_VOLTAGES_CONFIG")],
            ..Reads::default()
        },
        "voltages",
    );
    alike(
        "voltages",
        &at_each_passive_corner::<voltages_report_rust_proto::ledare::VoltagesReport>(&check),
    );
}

#[test]
fn the_resistor_current_checks_treat_passive_corners_alike() {
    // gf180mcuD answers the guideline unchecked, which reads nothing:
    // sky130A's.
    for (hazard, program, fixture, config) in [
        (
            "resistor_currents",
            "RESISTOR_CURRENTS_PROGRAM",
            ("resistors", "gf180mcuD"),
            "GF180MCUD_RESISTOR_CURRENTS_CONFIG",
        ),
        (
            "preferred_resistor_currents",
            "PREFERRED_RESISTOR_CURRENTS_PROGRAM",
            ("preferred_resistors", "sky130A"),
            "SKY130A_PREFERRED_RESISTOR_CURRENTS_CONFIG",
        ),
    ] {
        let check = on_fixture(
            runfile(program),
            FIXTURES,
            fixture,
            Reads {
                pool_answers: pool_answers(fixture.1),
                configs: vec![runfile(config)],
                ..Reads::default()
            },
            hazard,
        );
        alike(
            hazard,
            &at_each_passive_corner::<
                resistor_currents_report_rust_proto::ledare::ResistorCurrentsReport,
            >(&check),
        );
    }
}

#[test]
fn the_high_voltage_wells_check_treats_passive_corners_alike() {
    // gf180mcuD answers it unchecked, which reads nothing: sky130A's.
    let check = on_fixture(
        runfile("HIGH_VOLTAGE_WELLS_PROGRAM"),
        FIXTURES,
        ("high_voltage_well", "sky130A"),
        Reads {
            cells: true,
            pool_answers: pool_answers("sky130A"),
            configs: vec![runfile("SKY130A_HIGH_VOLTAGE_WELLS_CONFIG")],
            ..Reads::default()
        },
        "high_voltage_wells",
    );
    alike(
        "high_voltage_wells",
        &at_each_passive_corner::<
            high_voltage_wells_report_rust_proto::ledare::HighVoltageWellsReport,
        >(&check),
    );
}

#[test]
fn the_poly_checks_treat_passive_corners_alike() {
    for (hazard, program, answers) in [
        (
            "poly_currents",
            "POLY_CURRENTS_PROGRAM",
            "GF180MCUD_POLY_CURRENTS_ANSWERS",
        ),
        (
            "narrow_poly",
            "NARROW_POLY_PROGRAM",
            "GF180MCUD_NARROW_POLY_ANSWERS",
        ),
    ] {
        let check = on_fixture(
            runfile(program),
            FIXTURES,
            ("poly", "gf180mcuD"),
            Reads {
                cells: true,
                answers: Some(runfile(answers)),
                pool_answers: pool_answers("gf180mcuD"),
                ..Reads::default()
            },
            hazard,
        );
        alike(
            hazard,
            &at_each_passive_corner::<poly_currents_report_rust_proto::ledare::PolyCurrentsReport>(
                &check,
            ),
        );
    }
}
