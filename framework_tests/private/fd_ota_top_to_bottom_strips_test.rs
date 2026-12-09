// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Frame fill strips and mirrored fill for `blocks/fd_ota`'s top-to-bottom
//! layout on both PDKs (`gf180mcuD` and `sky130A`):
//!
//! - the top cell places `bias` directly (its `vss` rail `ground_b` on the
//!   shared axis) beside seven `mirror_y`-only subcells (`input`, `loads`,
//!   `output`, `resistors`, `compensation`, `cmfb`, `cmfb_loads`) aligned on
//!   one horizontal axis with `align_axes(...)`;
//! - `Cell.strips` lists those eight frames left to right, with `bias`
//!   unmirrored (R3) and each of the other seven mirrored top to bottom about
//!   one shared horizontal axis (R2, no `axis_x`), contiguous across the drawn
//!   top cell's box;
//! - every fill rectangle inside each mirrored strip's symmetric y-band in
//!   `<top>_fill` has its exact vertical mirror image on the same GDS layer
//!   and datatype.
//!
//! Runfiles come from environment variables `CELLS_<pdk>` and `GDS_<pdk>`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use buffa::Message;
use cell_rust_proto::ledare::{FillStrip, Library, SubcellScope, cell};
use gds::{ElementKind, Structure};

const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

/// Expected strips left to right: `(frame_name, placed_subcell_path, mirrored_x, mirrored_y)`.
/// `bias` is drawn directly in the top cell (no subcell, unmirrored); the other
/// seven frames each place one `mirror_y`-only subcell aligned on one shared
/// horizontal axis.
const EXPECTED_STRIPS: &[(&str, Option<&str>, bool, bool)] = &[
    ("bias", None, false, false),
    ("input", Some("input_stage"), false, true),
    ("loads", Some("loads_stage"), false, true),
    ("output", Some("output_stage"), false, true),
    ("resistors", Some("resistors_stage"), false, true),
    ("compensation", Some("compensation_stage"), false, true),
    ("cmfb", Some("cmfb_stage"), false, true),
    ("cmfb_loads", Some("cmfb_loads_stage"), false, true),
];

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

fn unmirrored_y(
    strip: &FillStrip,
    box_y0: i64,
    box_y1: i64,
    fill: &BTreeSet<Square>,
) -> (Vec<String>, usize) {
    let a = strip.twice_axis_y.expect("a y axis");
    // Symmetric band about y = a / 2 inside [box_y0, box_y1]:
    // y in [max(box_y0, a - box_y1), min(box_y1, a - box_y0)].
    let lo = box_y0.max(a - box_y1);
    let hi = box_y1.min(a - box_y0);
    let mut wrong = Vec::new();
    let mut held = 0;
    for square in fill {
        let (layer_dt, (x0, y0, x1, y1)) = square;
        if *x0 < strip.x0 || strip.x1 < *x1 {
            continue;
        }
        if !(lo <= *y0 && *y1 <= hi) {
            continue;
        }
        held += 1;
        let image: Square = (*layer_dt, (*x0, a - y1, *x1, a - y0));
        if !fill.contains(&image) {
            wrong.push(format!(
                "{square:?} of strip {} has no vertical mirror image {image:?}",
                strip.frame
            ));
        }
    }
    (wrong, held)
}

#[test]
fn fd_ota_top_to_bottom_strips_and_mirrored_fill() {
    let mut problems: Vec<String> = Vec::new();
    for pdk in PDKS {
        let label = format!("fd_ota_top_to_bottom on {pdk}");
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
        let expected: Vec<(&str, bool, bool)> = EXPECTED_STRIPS
            .iter()
            .map(|&(frame, _, mx, my)| (frame, mx, my))
            .collect();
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
        if found != expected {
            problems.push(format!(
                "{label}: strips are {found:?}, expected {expected:?}"
            ));
            continue;
        }
        let subcells: BTreeMap<&str, &SubcellScope> = geometry
            .subcells
            .iter()
            .map(|sc| (sc.path.as_str(), sc))
            .collect();
        for (strip, &(_, subcell_path, _, mirrored_y)) in written.iter().zip(EXPECTED_STRIPS) {
            let Some(subcell_path) = subcell_path else {
                continue;
            };
            let Some(subcell) = subcells.get(subcell_path) else {
                problems.push(format!(
                    "{label}: missing placed subcell {subcell_path} for strip {}",
                    strip.frame
                ));
                continue;
            };
            if subcell.rotation != 0 || subcell.mirror {
                problems.push(format!(
                    "{label}: subcell {subcell_path} has rotation={}, mirror={}, expected 0/false",
                    subcell.rotation, subcell.mirror
                ));
            }
            if let Some(placed_box) = subcell.r#box.as_option() {
                let (px0, px1) = (subcell.x + placed_box.x0, subcell.x + placed_box.x1);
                if px0 < strip.x0 || px1 > strip.x1 {
                    problems.push(format!(
                        "{label}: placed subcell {subcell_path} x={px0}..{px1} extends outside strip {} ({}..{})",
                        strip.frame, strip.x0, strip.x1
                    ));
                }
                if mirrored_y {
                    let expected_twice_y = 2 * subcell.y + placed_box.y0 + placed_box.y1;
                    if strip.twice_axis_y != Some(expected_twice_y) {
                        problems.push(format!(
                            "{label}: strip {} twice_axis_y={:?} does not match placed subcell {subcell_path} 2*y+y0+y1={expected_twice_y}",
                            strip.frame, strip.twice_axis_y
                        ));
                    }
                }
            } else {
                problems.push(format!("{label}: subcell {subcell_path} has no box"));
            }
        }
        let heights: BTreeSet<i64> = written.iter().filter_map(|s| s.twice_axis_y).collect();
        if heights.len() != 1 {
            problems.push(format!(
                "{label}: mirrored frames do not share one axis height: {heights:?}"
            ));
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
        let (x0, y0, x1, y1) = bounds(&squares(structure(&drawn, &top.name)));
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
            let Some(a) = strip.twice_axis_y else {
                continue;
            };
            if !(2 * y0 < a && a < 2 * y1) {
                problems.push(format!(
                    "{label}: strip {} twice_axis_y={a} outside 2*({y0}..{y1})",
                    strip.frame
                ));
            }
            let (wrong, held) = unmirrored_y(strip, y0, y1, &fill);
            problems.extend(wrong.into_iter().map(|w| format!("{label}: {w}")));
            if held == 0 {
                problems.push(format!(
                    "{label}: mirrored strip {} holds no mirrored fill",
                    strip.frame
                ));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
