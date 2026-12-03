// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The hot carrier check treats the conditions that differ only in their
//! passive corner alike: its program, on the fixture `made_up` at one
//! condition, its pool's part and its channels relabelled to each passive
//! corner, writes one report (signoff/passive_corner_testing.rs).

use passive_corner_reports::{Check, Reads, alike, at_each_passive_corner, on_fixture, runfile};

#[test]
fn the_hot_carrier_check_treats_passive_corners_alike() {
    let check = Check {
        hot: true,
        ..on_fixture(
            runfile("HOT_CARRIERS_PROGRAM"),
            "FIXTURES",
            ("made_up", "gf180mcuD"),
            Reads {
                answers: Some(runfile("GF180MCUD_HOT_CARRIERS_ANSWERS")),
                pool_answers: Some(runfile("GF180MCUD_POOL_ANSWERS")),
                ..Reads::default()
            },
            "hot_carriers",
        )
    };
    alike(
        "hot_carriers",
        &at_each_passive_corner::<hot_carriers_report_rust_proto::ledare::HotCarriersReport>(
            &check,
        ),
    );
}
