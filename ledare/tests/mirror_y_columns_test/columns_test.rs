// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Drawn two-PDK test for `mirror_y(columns = {a: b})` (docs/proposals/
//! frame_fill.md, step 10):
//!
//! - `paired` pairs `op_c` and `on_c` in `mirror_y(nets = schematic(),
//!   columns = {op_c: on_c})` without `most_gap`, holding `outp` and `outn`
//!   pins at identical x and passing the symmetry report with zero mismatches
//!   on both `gf180mcuD` and `sky130A`;
//! - `unpaired` omits `columns = {op_c: on_c}` on the identical schematic and
//!   spacing, placing `outp` strictly right of `outn` and producing symmetry
//!   mismatches on both PDKs.

use std::path::PathBuf;

use buffa::Message;
use cell_rust_proto::ledare::{Library, cell};
use symmetry_report_rust_proto::ledare::SymmetryReport;

const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

fn runfile(env: &str) -> PathBuf {
    let value = std::env::var(env).unwrap_or_else(|_| panic!("{env} unset"));
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    runfiles.rlocation(&value).expect("runfile exists")
}

fn read_cells(env: &str) -> Library {
    let bytes = std::fs::read(runfile(env)).expect("read cells.binpb");
    Library::decode_from_slice(&bytes).expect("decode Library")
}

fn read_report(env: &str) -> SymmetryReport {
    let bytes = std::fs::read(runfile(env)).expect("read symmetry_report");
    SymmetryReport::decode_from_slice(&bytes).expect("decode SymmetryReport")
}

/// The `[x0, x1]` span of the unique top-cell pin on `net`, in nm.
fn pin_x(cells: &Library, net: &str) -> (i64, i64) {
    let top = cells
        .cells
        .iter()
        .find(|c| c.name == cells.top)
        .expect("top cell");
    let Some(cell::Body::Geometry(geometry)) = &top.body else {
        panic!("{} has no geometry", top.name);
    };
    let pins: Vec<(i64, i64)> = geometry
        .pins
        .iter()
        .filter(|p| p.net == net)
        .map(|p| {
            let r = p.rect.as_option().expect("pin rect");
            (r.x0, r.x1)
        })
        .collect();
    assert_eq!(pins.len(), 1, "expected one pin for {net}, got {pins:?}");
    pins[0]
}

#[test]
fn paired_columns_stand_at_one_x_and_pass_symmetry_on_both_pdks() {
    for pdk in PDKS {
        let cells = read_cells(&format!("CELLS_paired_{pdk}"));
        let outp = pin_x(&cells, "outp");
        let outn = pin_x(&cells, "outn");
        assert_eq!(
            outp, outn,
            "{pdk}: expected paired op_c and on_c at one x, got outp={outp:?}, outn={outn:?}"
        );
        let report = read_report(&format!("REPORT_paired_{pdk}"));
        assert!(report.symmetric, "{pdk}: schematic has symmetric pairs");
        assert!(report.compared > 0, "{pdk}: expected parasitic comparisons");
        assert!(
            report.mismatches.is_empty(),
            "{pdk}: expected no symmetry mismatches, got {:?}",
            report.mismatches
        );
        assert!(
            report.unmirrored.is_empty(),
            "{pdk}: expected no unmirrored nets, got {:?}",
            report.unmirrored
        );
    }
}

#[test]
fn unpaired_columns_drift_apart_and_fail_symmetry_on_both_pdks() {
    for pdk in PDKS {
        let cells = read_cells(&format!("CELLS_unpaired_{pdk}"));
        let outp = pin_x(&cells, "outp");
        let outn = pin_x(&cells, "outn");
        assert!(
            outp.0 > outn.0 && outp.1 > outn.1,
            "{pdk}: expected unpaired op_c strictly right of on_c, got outp={outp:?}, outn={outn:?}"
        );
        let report = read_report(&format!("REPORT_unpaired_{pdk}"));
        assert!(report.symmetric, "{pdk}: schematic has symmetric pairs");
        assert!(report.compared > 0, "{pdk}: expected parasitic comparisons");
        assert!(
            !report.mismatches.is_empty(),
            "{pdk}: expected symmetry mismatches without columns = {{op_c: on_c}} \
             (outp={outp:?}, outn={outn:?}), got none"
        );
    }
}
