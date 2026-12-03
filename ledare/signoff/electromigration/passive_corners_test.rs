// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The electromigration check treats the conditions that differ only in
//! their passive corner alike: its program, on the inverter's fixture at
//! one condition, relabelled to each passive corner, writes one report
//! (signoff/passive_corner_testing.rs), its limits chosen by the use's
//! temperature at each.

use passive_corner_reports::{Reads, alike, at_each_passive_corner, on_fixture, runfile};

#[test]
fn the_electromigration_check_treats_passive_corners_alike() {
    let check = on_fixture(
        runfile("ELECTROMIGRATION_PROGRAM"),
        "FIXTURES",
        ("inverter", "gf180mcuD"),
        Reads {
            cells: true,
            answers: Some(runfile("GF180MCUD_ELECTROMIGRATION_ANSWERS")),
            ..Reads::default()
        },
        "electromigration",
    );
    alike(
        "electromigration",
        &at_each_passive_corner::<electromigration_report_rust_proto::ledare::ElectromigrationReport>(
            &check,
        ),
    );
}
