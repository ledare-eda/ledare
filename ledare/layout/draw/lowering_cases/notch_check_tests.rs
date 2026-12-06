// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! notch_check_test.py's test (notch.rs's `built`): DRC and LVS, on each
//! PDK, of two-cut vias either side of an axis over a via between them,
//! whose notches the lowering fills, the cell finished by the drawing's
//! own finish, its GDS the one that the drawing writes. Each check runs as
//! the layouts' actions run it:
//! - DRC by the DRC package's program (drc_cases' `violations_of`);
//! - LVS's netlist written by the reference netlist's program
//!   (`//ledare/toolbox/lvs:reference_netlist`), of the circuit as the drawing drew
//!   it, with the flags, descriptor and simulator's configuration of
//!   layout.bzl's `_reference_netlist`
//!   action, as production writes every SPICE netlist by that one writer,
//!   whichever program drew the layout;
//! - LVS by its program (`//ledare/toolbox/lvs:lvs_program report`), with
//!   the flags of layout.bzl's `layout_lvs` action.
//!
//! Where the Python test held DRC to no violation and LVS to netlists and
//! properties that match, each holds the netlist and LVS's report whole,
//! and what DRC's report says of the mandatory rules whole (drc_cases'
//! `mandatory`) to a clean cell's on its PDK (`clean`), as the Python's
//! were at the base.

use std::path::{Path, PathBuf};
use std::process::Command;

use buffa::Message;
use drc_cases::{clean, mandatory, outputs, program, violations_of};
use lvs_report_rust_proto::ledare::LvsReport;
use rows_cases::notch::{PDKS, built};
use rows_cases::written;

/// The file of `variable`'s rlocation in the test's runfiles.
fn runfile(variable: &str) -> PathBuf {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let rlocation = std::env::var(variable).unwrap_or_else(|_| panic!("{variable}'s rlocation"));
    runfiles
        .rlocation(&rlocation)
        .unwrap_or_else(|| panic!("{variable}'s file in the runfiles"))
}

/// `program` run with `arguments`, which must succeed.
fn run(program: &Path, arguments: &[String]) {
    let ran = Command::new(program)
        .args(arguments)
        .output()
        .unwrap_or_else(|error| panic!("{}: {error}", program.display()));
    assert!(
        ran.status.success(),
        "{} {arguments:?}: {}",
        program.display(),
        String::from_utf8_lossy(&ran.stderr)
    );
}

/// The netlist that the Python test wrote of the block on `pdk` at the
/// base (the deck compiler's `subcircuits`), whole.
fn spice(pdk: &str) -> &'static str {
    match pdk {
        "gf180mcuD" => {
            ".subckt facing_pads_2bcbd6af5184 n m vss\nXR0 n m vss ppolyf_u_1k r_width=1u \
             r_length=6u m=1\n.ends facing_pads_2bcbd6af5184\n"
        }
        "sky130A" => {
            ".subckt facing_pads_28166b2e903e n m vss\nXR0 n m vss \
             sky130_fd_pr__res_high_po_0p35 l=6 m=1 mult=1\n.ends facing_pads_28166b2e903e\n"
        }
        _ => panic!("a PDK of the test's: {pdk}"),
    }
}

/// LVS's report on `pdk` as the Python test's was at the base, whole: the
/// netlists and the properties matching, of the GDS of the Python's hash,
/// which the drawing's GDS holds byte for byte.
fn lvs(pdk: &str) -> LvsReport {
    let (cell, gds) = match pdk {
        "gf180mcuD" => (
            "facing_pads_2bcbd6af5184",
            "69c5f39c2fa7f00346ce8fe49e318a774c4660e4740679988352a0944e5d3e7d",
        ),
        "sky130A" => (
            "facing_pads_28166b2e903e",
            "9a67e68bd09273ccf13c55a2242b48ee42c3124f65863c66a4a1cc8dfed3e43e",
        ),
        _ => panic!("a PDK of the test's: {pdk}"),
    };
    LvsReport {
        cell: cell.into(),
        pdk: pdk.into(),
        netlists_match: true,
        properties_match: true,
        result: "Circuits match uniquely.".into(),
        gds_sha256: gds.into(),
        ..Default::default()
    }
}

#[test]
fn the_filled_notches_pass_drc_and_lvs() {
    for pdk in PDKS {
        let (case, checked) = built(pdk);
        let tech = &case.placed.inputs.tech;
        let directory = outputs(pdk);
        let gds = written(&checked, "--gds");
        assert_eq!(
            mandatory(violations_of(tech, gds, "drc", &program(), &directory)),
            clean(pdk, &case.placed.inputs.package.top),
            "{pdk}"
        );
        let at = directory.join("lvs");
        std::fs::create_dir_all(&at).expect("LVS's directory");
        let (drawing, circuit, netlist) = (
            at.join("layout.gds"),
            at.join("drawn_circuit.binpb"),
            at.join("schematic.spice"),
        );
        std::fs::write(&drawing, gds).expect("the GDS written");
        std::fs::write(&circuit, written(&checked, "--drawn-circuit"))
            .expect("the drawn circuit written");
        run(
            &runfile("REFERENCE_NETLIST"),
            &[
                format!("--circuit={}", circuit.display()),
                format!(
                    "--pdk-descriptor={}",
                    runfile(&pdk.to_uppercase()).display()
                ),
                format!(
                    "--spice-card-format={}",
                    runfile(&format!("{}_SPICE_CARD_FORMAT", pdk.to_uppercase())).display()
                ),
                format!("--spice={}", netlist.display()),
            ],
        );
        assert_eq!(
            std::fs::read_to_string(&netlist).expect("the netlist"),
            spice(pdk),
            "{pdk}"
        );
        let report = at.join("lvs_report.binpb");
        run(
            &runfile("LVS_PROGRAM"),
            &[
                "report".into(),
                format!("--gds={}", drawing.display()),
                format!("--spice={}", netlist.display()),
                format!(
                    "--pdk-manifest={}",
                    runfile(&format!("{}_MANIFEST", pdk.to_uppercase())).display()
                ),
                format!(
                    "--config={}",
                    runfile(&format!("{}_LVS_CONFIG", pdk.to_uppercase())).display()
                ),
                format!("--magic={}", runfile("MAGIC").display()),
                format!("--netgen={}", runfile("NETGEN").display()),
                format!("--report={}", report.display()),
                format!("--netgen_report={}", at.join("lvs.report").display()),
            ],
        );
        let found = LvsReport::decode_from_slice(&std::fs::read(&report).expect("the report"))
            .expect("the report read");
        assert_eq!(found, lvs(pdk), "{pdk}");
    }
}
