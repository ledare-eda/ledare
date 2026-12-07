// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Drawn two-PDK test for `mirror_y(columns = {a: b})` (docs/proposals/
//! frame_fill.md, step 7):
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
    let r = pin_rect(cells, net);
    (r.0, r.2)
}

/// The `(x0, y0, x1, y1)` rect of the unique top-cell pin on `net`, in nm.
fn pin_rect(cells: &Library, net: &str) -> (i64, i64, i64, i64) {
    let top = cells
        .cells
        .iter()
        .find(|c| c.name == cells.top)
        .expect("top cell");
    let Some(cell::Body::Geometry(geometry)) = &top.body else {
        panic!("{} has no geometry", top.name);
    };
    let pins: Vec<(i64, i64, i64, i64)> = geometry
        .pins
        .iter()
        .filter(|p| p.net == net)
        .map(|p| {
            let r = p.rect.as_option().expect("pin rect");
            (r.x0, r.y0, r.x1, r.y1)
        })
        .collect();
    assert_eq!(pins.len(), 1, "expected one pin for {net}, got {pins:?}");
    pins[0]
}

/// The `[x0, x1]` span of the tallest vertical `m3` trunk shape on `net` in
/// the top cell, in nm (ignoring wider via pads / finish notch-fill pieces).
fn m3_column_x(cells: &Library, net: &str) -> (i64, i64) {
    let top = cells
        .cells
        .iter()
        .find(|c| c.name == cells.top)
        .expect("top cell");
    let Some(cell::Body::Geometry(geometry)) = &top.body else {
        panic!("{} has no geometry", top.name);
    };
    let best = geometry
        .shapes
        .iter()
        .filter(|s| s.net == net && s.layer == "m3")
        .map(|s| {
            let r = s.rect.as_option().expect("shape rect");
            (r.x0, r.y0, r.x1, r.y1)
        })
        .filter(|(x0, y0, x1, y1)| (y1 - y0) > (x1 - x0))
        .max_by_key(|(_, y0, _, y1)| y1 - y0)
        .unwrap_or_else(|| panic!("expected a vertical m3 column shape for {net}"));
    (best.0, best.2)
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

#[test]
fn edge_only_matched_boundaries_keep_columns_at_one_x_on_both_pdks() {
    for pdk in PDKS {
        let cells = read_cells(&format!("CELLS_edge_only_{pdk}"));
        let outp = pin_x(&cells, "outp");
        let outn = pin_x(&cells, "outn");
        assert_eq!(
            outp, outn,
            "{pdk}: expected edge-only matched op_c.top and on_c.bottom at one x, \
             got outp={outp:?}, outn={outn:?}"
        );
    }
}

#[test]
fn free_mirror_y_about_track_anchors_axis_height_on_both_pdks() {
    for pdk in PDKS {
        let cells = read_cells(&format!("CELLS_about_track_{pdk}"));
        let outp = pin_rect(&cells, "outp");
        let inp = pin_rect(&cells, "inp");
        let outn = pin_rect(&cells, "outn");
        // Twice the y-midpoint of each pin: y0 + y1.
        let y2_outp = outp.1 + outp.3;
        let y2_inp = inp.1 + inp.3;
        let y2_outn = outn.1 + outn.3;
        assert_eq!(
            y2_outp + y2_outn,
            2 * y2_inp,
            "{pdk}: expected `ta` (y2={y2_outp}) and `tc` (y2={y2_outn}) mirrored exactly \
             about `t_inp` (y2={y2_inp})"
        );
        // `op_c` and `on_c` also stay at one x on m3 despite the one-sided vss spacing.
        assert_eq!(
            m3_column_x(&cells, "outp"),
            m3_column_x(&cells, "outn"),
            "{pdk}: expected `op_c` and `on_c` m3 columns at one x"
        );
    }
}
