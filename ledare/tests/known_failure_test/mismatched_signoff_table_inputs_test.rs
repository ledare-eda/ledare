// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The Rust sign-off table's inputs of the mismatched block, as its crate
//! reads them from the file of arguments that `_signoff_table_arguments`
//! writes (ledare/ledare.bzl): that the file and the crate agree, every
//! report of a run of the PDK's list there and decoded, the spec's shards compiled to binary, the
//! runs' configurations, the matching configuration and the descriptor of
//! the block's process, KLayout's rules of DRC's files, and what the block
//! lists, with its reasons whole.

use signoff_table::arguments::read_command;
use signoff_table::inputs::{read_process, runfiles};

#[test]
fn the_crate_reads_the_blocks_inputs() {
    let find = runfiles();
    let arguments = std::env::var("ARGUMENTS").expect("ARGUMENTS is set");
    let argv = vec![
        "--target=//ledare/tests/known_failure_test:mismatched_signoff_table".to_string(),
        format!("@{arguments}"),
    ];
    let (_, block) = read_command(&argv, &find).expect("its arguments");
    assert_eq!(block.label, "//ledare/tests/known_failure_test:mismatched");
    assert!(block.layout && block.spec);
    assert_eq!(block.processes.len(), 1);
    let process = &block.processes[0];
    let inputs = read_process(&block, process, &find).expect("its inputs");
    assert!(
        !inputs.list.estimates.is_empty(),
        "the estimates of a check's figures"
    );
    assert_eq!(inputs.descriptor.name, process.pdk);
    assert!(
        !inputs.signoff_tool.unchecked.is_empty(),
        "the sign-off tool's configuration"
    );
    assert!(
        !inputs.drc_judge.hazards.is_empty(),
        "the DRC tool's judge configuration"
    );
    assert!(inputs.matching.sizes.is_set(), "the matching configuration");

    let reports = &inputs.reports;
    let drc = reports.drc.as_ref().expect("DRC's report");
    let cells = [
        reports.lvs.as_ref().map(|r| &r.cell),
        reports.signoff.as_ref().map(|r| &r.cell),
        reports.matching.as_ref().map(|r| &r.cell),
        reports.symmetry.as_ref().map(|r| &r.cell),
        reports.electromigration.as_ref().map(|r| &r.cell),
        reports.voltages.as_ref().map(|r| &r.cell),
        reports.resistor_currents.as_ref().map(|r| &r.cell),
        reports.poly_currents.as_ref().map(|r| &r.cell),
        reports.narrow_poly.as_ref().map(|r| &r.cell),
        reports.hot_carriers.as_ref().map(|r| &r.cell),
        reports.diode_bias.as_ref().map(|r| &r.cell),
    ];
    for (at, cell) in cells.iter().enumerate() {
        assert!(cell.is_some_and(|cell| !cell.is_empty()), "report {at}");
    }
    // gf180mcuD lists these as unimplemented: no run, no report, and the
    // table no line of them among the findings.
    assert!(reports.preferred_resistor_currents.is_none());
    assert!(reports.high_voltage_wells.is_none());
    assert_eq!(reports.signoff.as_ref().map(|r| &r.cell), Some(&drc.cell));
    assert!(!reports.drc_rules.is_empty(), "KLayout's rules");
    assert!(!reports.spec.is_empty() && !reports.postlayout.is_empty());
    for report in reports.spec.iter().chain(&reports.postlayout) {
        assert!(!report.module.is_empty(), "a spec shard of a module");
    }
    assert!(reports.circuit.as_ref().is_some_and(|c| !c.top.is_empty()));

    let listed = &inputs.listed;
    assert!(
        listed
            .why_unchecked("electromigration")
            .contains("with $ and | and ' in its reason"),
        "{}",
        listed.why_unchecked("electromigration")
    );
    assert!(
        listed
            .entries("matching")
            .contains("M2/M1: common_centroid")
    );
    assert!(listed.taken.declined.is_empty() && listed.taken.overridden.is_empty());
}
