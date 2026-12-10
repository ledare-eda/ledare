// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Multi-frame resistor-image fixtures' fill strips (`Cell.strips`) and fill
//! symmetry on both PDKs (proposals/done/frame_fill.md, step 8):
//!
//! - `res` carries `twice_axis_y` and no `axis_x` (whether established from
//!   resistor row images alone or together with a middle `vss` rail);
//! - `side` carries neither `axis_x` nor `twice_axis_y`;
//! - strips span the drawn box from left edge to right edge;
//! - every fill square in `res`'s top-to-bottom mirrored band has its mirror
//!   image across `twice_axis_y`.

use std::collections::BTreeSet;
use std::path::PathBuf;

use buffa::Message;
use cell_rust_proto::ledare::{FillStrip, Library, cell};
use gds::{ElementKind, Structure};

const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

type Frame = (&'static str, bool, bool);

const FIXTURES: &[(&str, &[Frame])] = &[
    (
        "framed_images",
        &[("res", false, true), ("side", false, false)],
    ),
    (
        "framed_images_script",
        &[("res", false, true), ("side", false, false)],
    ),
    (
        "framed_rail",
        &[("res", false, true), ("side", false, false)],
    ),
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
    (library.structures.iter())
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("no cell {name}"))
}

fn squares(structure: &Structure) -> Vec<Square> {
    (structure.elements.iter())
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

fn strips(cells: &Library) -> (String, Vec<FillStrip>) {
    let top = (cells.cells.iter())
        .find(|c| c.name == cells.top)
        .expect("the top cell");
    let Some(cell::Body::Geometry(geometry)) = &top.body else {
        panic!("{} is drawn elsewhere", top.name);
    };
    (top.name.clone(), geometry.strips.clone())
}

fn unmirrored(
    strip: &FillStrip,
    fill: &BTreeSet<Square>,
    y0: i64,
    y1: i64,
) -> (Vec<String>, usize) {
    let y_band = strip.twice_axis_y.map(|a| {
        let v = (a - 2 * y0).min(2 * y1 - a);
        (a - v, a + v)
    });
    let upright = |(layer, (x0, y0, x1, y1)): &Square| -> Square {
        let a = strip.twice_axis_y.expect("an axis up and down");
        (*layer, (*x0, a - y1, *x1, a - y0))
    };
    let mut wrong = Vec::new();
    let mut held = 0;
    for square in fill {
        let (_, (x0, y0, x1, y1)) = square;
        if *x0 < strip.x0 || strip.x1 < *x1 {
            continue;
        }
        if !y_band.is_some_and(|(lo, hi)| lo <= 2 * y0 && 2 * y1 <= hi) {
            continue;
        }
        held += 1;
        let image = upright(square);
        if !fill.contains(&image) {
            wrong.push(format!(
                "{square:?} of the strip {} has no image {image:?}",
                strip.frame
            ));
        }
    }
    (wrong, held)
}

#[test]
fn resistor_image_frames_record_y_strips_and_mirror_fill() {
    let mut problems: Vec<String> = Vec::new();
    for (fixture, frames) in FIXTURES {
        for pdk in PDKS {
            let label = format!("{fixture} on {pdk}");
            let [cells_path] = &named(&format!("CELLS_{fixture}_{pdk}"))[..] else {
                panic!("{label}: one cells file");
            };
            let cells = Library::decode_from_slice(&std::fs::read(cells_path).expect("the cells"))
                .expect("cells");
            let (top, written) = strips(&cells);
            let found: Vec<(&str, bool, bool)> = (written.iter())
                .map(|s| {
                    (
                        s.frame.as_str(),
                        s.axis_x.is_some(),
                        s.twice_axis_y.is_some(),
                    )
                })
                .collect();
            if &found[..] != *frames {
                problems.push(format!("{label}: its strips are {found:?}, not {frames:?}"));
                continue;
            }
            let gds_paths = named(&format!("GDS_{fixture}_{pdk}"));
            let read = |drawn: bool| {
                let path = (gds_paths.iter())
                    .find(|p| p.to_string_lossy().ends_with("_drawn.gds") == drawn)
                    .unwrap_or_else(|| panic!("{label}: its GDS"));
                gds::read(&std::fs::read(path).expect("a GDS")).expect("GDS")
            };
            let drawn = read(true);
            let (x0, y0, x1, y1) = bounds(&squares(structure(&drawn, &top)));
            let spans = (written.first().map(|s| s.x0), written.last().map(|s| s.x1));
            if spans != (Some(x0), Some(x1)) {
                problems.push(format!(
                    "{label}: the strips span {spans:?}, the drawn box {x0}..{x1}"
                ));
            }
            let filled = read(false);
            let fill: BTreeSet<Square> = squares(structure(&filled, &format!("{top}_fill")))
                .into_iter()
                .collect();
            for strip in &written {
                if strip.twice_axis_y.is_none() {
                    continue;
                }
                let (wrong, held) = unmirrored(strip, &fill, y0, y1);
                problems.extend(wrong.into_iter().map(|w| format!("{label}: {w}")));
                if held == 0 {
                    problems.push(format!(
                        "{label}: the strip {} holds no mirrored fill",
                        strip.frame
                    ));
                }
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
