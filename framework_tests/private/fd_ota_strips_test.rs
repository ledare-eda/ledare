// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Frame fill strips and mirrored fill for `blocks/fd_ota`'s left-to-right
//! layout on both PDKs (`gf180mcuD` and `sky130A`):
//!
//! - the top cell places one subcell per frame (`bias`, `input`, `output`,
//!   `compensation`, `cmfb`);
//! - `Cell.strips` lists those five frames left to right, with `bias`
//!   unmirrored (R3) and each of the other four mirrored left to right about
//!   its own vertical axis (R1), contiguous across the drawn top cell's box;
//! - each mirrored strip holds mirrored fill in `<top>_fill`, and every fill
//!   rectangle inside its symmetric x-band has its exact mirror image on the
//!   same GDS layer and datatype.
//!
//! Runfiles come from environment variables `CELLS_<pdk>` and `GDS_<pdk>`.

use std::collections::BTreeSet;
use std::path::PathBuf;

use buffa::Message;
use cell_rust_proto::ledare::{FillStrip, Library, cell};
use gds::{ElementKind, Structure};

const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

const EXPECTED_STRIPS: &[(&str, bool, bool)] = &[
    ("bias", false, false),
    ("input", true, false),
    ("output", true, false),
    ("compensation", true, false),
    ("cmfb", true, false),
];

/// Mirrored strips that hold no fill inside their symmetric band: `cmfb` is
/// the rightmost frame on `gf180mcuD`, where GF180MCU's fill rings (6 um
/// dummy metal, 4 um dummy COMP, 29.7 um dummy poly2 inside the cell box) and
/// the stage's own dense active/metal leave no room in its x-band; on
/// `sky130A` every mirrored strip holds fill.
const UNFILLED: &[(&str, &str)] = &[("gf180mcuD", "cmfb")];

type Square = ((u16, u16), (i64, i64, i64, i64));

fn runfile(rlocation: &str) -> PathBuf {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    runfiles.rlocation(rlocation).expect("a runfile")
}

fn named(name: &str) -> Vec<PathBuf> {
    let found = std::env::var(name).unwrap_or_else(|_| panic!("{name} names no runfiles"));
    found.split_whitespace().map(runfile).collect()
}

fn structure<'l>(library: &'l gds::Library, name: &str) -> &'l Structure {
    library
        .structures
        .iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("no cell {name}"))
}

fn squares(structure: &Structure) -> Vec<Square> {
    structure
        .elements
        .iter()
        .filter_map(|e| {
            let (layer, datatype, points) = match &e.kind {
                ElementKind::Boundary(b) => (b.layer, b.datatype, &b.points),
                ElementKind::Box(b) => (b.layer, b.box_type, &b.points),
                _ => return None,
            };
            let xs = points.iter().map(|p| i64::from(p.x));
            let ys = points.iter().map(|p| i64::from(p.y));
            Some((
                (layer, datatype),
                (xs.clone().min()?, ys.clone().min()?, xs.max()?, ys.max()?),
            ))
        })
        .collect()
}

fn bounds(squares: &[Square]) -> (i64, i64, i64, i64) {
    let mut found = (i64::MAX, i64::MAX, i64::MIN, i64::MIN);
    for (_, (x0, y0, x1, y1)) in squares {
        found = (
            found.0.min(*x0),
            found.1.min(*y0),
            found.2.max(*x1),
            found.3.max(*y1),
        );
    }
    found
}

fn unmirrored(strip: &FillStrip, fill: &BTreeSet<Square>) -> (Vec<String>, usize) {
    let ax = strip.axis_x.expect("an x axis");
    let h = (ax - strip.x0).min(strip.x1 - ax);
    let (lo, hi) = (ax - h, ax + h);
    let mut wrong = Vec::new();
    let mut held = 0;
    for square in fill {
        let (layer_dt, (x0, y0, x1, y1)) = square;
        if *x0 < strip.x0 || strip.x1 < *x1 {
            continue;
        }
        if !(lo <= *x0 && *x1 <= hi) {
            continue;
        }
        held += 1;
        let image: Square = (*layer_dt, (2 * ax - x1, *y0, 2 * ax - x0, *y1));
        if !fill.contains(&image) {
            wrong.push(format!(
                "{square:?} of strip {} has no mirror image {image:?}",
                strip.frame
            ));
        }
    }
    (wrong, held)
}

#[test]
fn fd_ota_strips_and_mirrored_fill() {
    let mut problems: Vec<String> = Vec::new();
    for pdk in PDKS {
        let label = format!("fd_ota on {pdk}");
        let [cells_path] = &named(&format!("CELLS_{pdk}"))[..] else {
            panic!("{label}: expected one cells file");
        };
        let cells = Library::decode_from_slice(&std::fs::read(cells_path).expect("cells bytes"))
            .expect("decode cells");
        let top = cells
            .cells
            .iter()
            .find(|c| c.name == cells.top)
            .expect("top cell");
        let Some(cell::Body::Geometry(geometry)) = &top.body else {
            panic!("{label}: top cell is not geometry");
        };
        let written = &geometry.strips;
        let found: Vec<(&str, bool, bool)> = written
            .iter()
            .map(|s| {
                (
                    s.frame.as_str(),
                    s.axis_x.is_some(),
                    s.twice_axis_y.is_some(),
                )
            })
            .collect();
        if &found[..] != EXPECTED_STRIPS {
            problems.push(format!(
                "{label}: strips are {found:?}, expected {EXPECTED_STRIPS:?}"
            ));
            continue;
        }
        for pair in written.windows(2) {
            if pair[0].x1 != pair[1].x0 {
                problems.push(format!(
                    "{label}: gap between strip {} (x1={}) and {} (x0={})",
                    pair[0].frame, pair[0].x1, pair[1].frame, pair[1].x0
                ));
            }
        }
        let gds_paths = named(&format!("GDS_{pdk}"));
        let read = |drawn: bool| {
            let path = gds_paths
                .iter()
                .find(|p| p.to_string_lossy().ends_with("_drawn.gds") == drawn)
                .unwrap_or_else(|| panic!("{label}: missing GDS (drawn={drawn})"));
            gds::read(&std::fs::read(path).expect("GDS bytes")).expect("decode GDS")
        };
        let drawn = read(true);
        let (x0, _, x1, _) = bounds(&squares(structure(&drawn, &top.name)));
        let spans = (written.first().map(|s| s.x0), written.last().map(|s| s.x1));
        if spans != (Some(x0), Some(x1)) {
            problems.push(format!(
                "{label}: strips span {spans:?}, drawn box spans {x0}..{x1}"
            ));
        }
        let filled = read(false);
        let fill: BTreeSet<Square> = squares(structure(&filled, &format!("{}_fill", top.name)))
            .into_iter()
            .collect();
        for strip in written {
            if strip.axis_x.is_none() {
                continue;
            }
            let (wrong, held) = unmirrored(strip, &fill);
            problems.extend(wrong.into_iter().map(|w| format!("{label}: {w}")));
            let unfilled = UNFILLED.contains(&(pdk, strip.frame.as_str()));
            match (held, unfilled) {
                (0, false) => problems.push(format!(
                    "{label}: mirrored strip {} holds no mirrored fill",
                    strip.frame
                )),
                (1.., true) => problems.push(format!(
                    "{label}: mirrored strip {} holds {held} fill squares, expected unfilled",
                    strip.frame
                )),
                _ => {}
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
