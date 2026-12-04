// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The diode bias check treats the conditions that differ only in their
//! passive corner alike: its program, on the fixture `below` at one
//! condition, relabelled to each passive corner, writes one report
//! (signoff/passive_corner_testing.rs).

use passive_corner_reports::{Reads, alike, at_each_passive_corner, on_fixture, runfile};

#[test]
fn the_diode_bias_check_treats_passive_corners_alike() {
    let check = on_fixture(
        runfile("DIODE_BIAS_PROGRAM"),
        "FIXTURES",
        ("below", "gf180mcuD"),
        Reads {
            pool_answers: Some(runfile("GF180MCUD_POOL_ANSWERS")),
            configs: vec![
                runfile("GF180MCUD_DIODE_BIAS_CONFIG"),
                runfile("GF180MCUD_VOLTAGES_CONFIG"),
            ],
            ..Reads::default()
        },
        "diode_bias",
    );
    alike(
        "diode_bias",
        &at_each_passive_corner::<diode_bias_report_rust_proto::ledare::DiodeBiasReport>(&check),
    );
}
