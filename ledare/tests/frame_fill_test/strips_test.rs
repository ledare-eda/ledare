// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Each frame fill fixture's strips, as its drawing wrote them into its
//! cells (`Cell.strips`), and its fill, as the fill program wrote it into
//! its GDS, on both PDKs (proposals/done/frame_fill.md, step 2's acceptance):
//!
//! - the strips name the fixture's frames, left to right, each mirrored the
//!   ways that its rows and statements ask, and span the drawn box, the
//!   first from its left edge and the last to its right;
//! - the frames of a fixture whose ties stand level (`LEVEL`) are mirrored
//!   top to bottom about one height, however each establishes it;
//! - each mirrored strip holds fill in its mirrored parts, but those of
//!   frames too short for GF180MCU's rings (`UNFILLED`), and each of those
//!   parts is its own image under the part's transform: a square inside both
//!   bands has its three images, inside one band alone its image across that
//!   band's line, each on its own layer.
//!
//! The files are runfiles that the environment names, each fixture's on each
//! PDK: `CELLS_<fixture>_<pdk>`, its cells, and `GDS_<fixture>_<pdk>`, its
//! drawn GDS and its filled GDS, the drawn one named `*_drawn.gds`.

use std::collections::BTreeSet;
use std::path::PathBuf;

use buffa::Message;
use cell_rust_proto::ledare::{FillStrip, Library, cell};
use gds::{ElementKind, Structure};

/// The PDKs that every fixture is drawn on.
const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

/// A frame, by its name in the rows' declarations, with whether its strip is
/// mirrored left to right and top to bottom.
type Frame = (&'static str, bool, bool);

/// Each fixture, and each of its frames, left to right.
const FIXTURES: &[(&str, &[Frame])] = &[
    (
        "pairs_beside",
        &[("first", true, false), ("second", true, false)],
    ),
    (
        "axes_level",
        &[
            ("left", false, true),
            ("bias", false, false),
            ("right", false, true),
        ],
    ),
    ("heights", &[("short", false, true), ("tall", false, true)]),
    (
        "wiring_mirrored",
        &[("pair_frame", true, false), ("tail_frame", true, false)],
    ),
    (
        "capacitors_beside",
        &[("rail_u", false, true), ("c1", false, true)],
    ),
    (
        "rail_axis",
        &[("pair_frame", true, false), ("loads", false, true)],
    ),
    (
        "axis_script",
        &[("caps_a", false, true), ("caps_b", false, true)],
    ),
    (
        "edge_script",
        &[("caps_a", false, true), ("caps_b", false, true)],
    ),
    (
        "flat_half_turn_script",
        &[("left", false, true), ("side", false, false)],
    ),
    // Step 7's: frames side by side holding subcells, each subcell's pair
    // credited to its frame's axis, and a frame that relies on its
    // subcell's own axis height top to bottom.
    (
        "cells_pairs",
        &[("first", true, false), ("second", true, false)],
    ),
    (
        "cells_axis",
        &[("left", true, true), ("bias", false, false)],
    ),
    // Step 9's: frames holding `mirror_y`-only subcells (no `|`) beside an
    // unmirrored neighbour frame: each mirrored strip records `twice_axis_y`
    // and no `axis_x`.
    (
        "subcell_mirror_y_equivalent_diffusion",
        &[("left", false, true), ("bias", false, false)],
    ),
    (
        "subcell_mirror_y_mos",
        &[("left", false, true), ("bias", false, false)],
    ),
    (
        "subcell_mirror_y_caps",
        &[("left", false, true), ("side", false, false)],
    ),
    (
        "subcell_mirror_y_caps_script",
        &[("left", false, true), ("side", false, false)],
    ),
    (
        "subcell_mirror_y_both_axes_caps",
        &[("left", true, true), ("side", false, false)],
    ),
    (
        "subcell_mirror_y_nested_caps_script",
        &[("left", false, true), ("side", false, false)],
    ),
    (
        "subcell_mirror_y_res",
        &[("left", false, true), ("side", false, false)],
    ),
    // Step 11's: aligning frames side by side at their horizontal axes,
    // including subcells of different heights, different-net axis rails,
    // self-image passive rows, and procedural scripts.
    (
        "different_net_rails",
        &[("left", false, true), ("right", false, true)],
    ),
    (
        "self_image_cap_axis",
        &[("mos", false, true), ("caps", false, true)],
    ),
    (
        "subcells_axes_bottom",
        &[
            ("left", true, true),
            ("right", true, true),
            ("bias", false, false),
        ],
    ),
    (
        "subcells_axes_rail",
        &[
            ("left", true, true),
            ("right", true, true),
            ("bias", false, false),
        ],
    ),
    (
        "subcells_aligned_script",
        &[
            ("left", true, true),
            ("right", true, true),
            ("bias", false, false),
        ],
    ),
];

/// The fixtures whose frames' horizontal axes stand level, so that each frame
/// mirrored top to bottom is so about one height: `axes_level`'s by their
/// correspondences, `axis_script`'s by a tie and a correspondence,
/// `edge_script`'s by a tie and a free correspondence of the vss rail's end
/// at the right edge with itself, and step 11's fixtures aligned by
/// `align_axes` or procedural `align`.
const LEVEL: &[&str] = &[
    "axes_level",
    "axis_script",
    "edge_script",
    "different_net_rails",
    "self_image_cap_axis",
    "subcells_axes_bottom",
    "subcells_axes_rail",
    "subcells_aligned_script",
];

/// The mirrored strips that hold no square in their mirrored parts, each
/// fixture's on each PDK, by their frames: frames shorter than GF180MCU's
/// rings, which keep its dummy metal 6 um, its dummy COMP 4 um and its dummy
/// poly2 29.7 um inside the box, leave its generator no room in their bands
/// there; on sky130A each holds fill.
const UNFILLED: &[(&str, &str, &str)] = &[
    ("heights", "gf180mcuD", "short"),
    ("wiring_mirrored", "gf180mcuD", "pair_frame"),
    ("wiring_mirrored", "gf180mcuD", "tail_frame"),
    ("capacitors_beside", "gf180mcuD", "rail_u"),
    ("capacitors_beside", "gf180mcuD", "c1"),
    ("rail_axis", "gf180mcuD", "pair_frame"),
    ("rail_axis", "gf180mcuD", "loads"),
    ("subcell_mirror_y_both_axes_caps", "gf180mcuD", "left"),
];

/// A rectangle on a GDS layer and datatype, its corners in nm.
type Square = ((u16, u16), (i64, i64, i64, i64));

fn runfile(rlocation: &str) -> PathBuf {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    runfiles.rlocation(rlocation).expect("a runfile")
}

/// The runfiles that the environment variable `name` names, by spaces.
fn named(name: &str) -> Vec<PathBuf> {
    let found = std::env::var(name).unwrap_or_else(|_| panic!("{name} names no runfiles"));
    found.split_whitespace().map(runfile).collect()
}

/// The structure of `library` named `name`.
fn structure<'l>(library: &'l gds::Library, name: &str) -> &'l Structure {
    (library.structures.iter())
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("no cell {name}"))
}

/// Each polygon of `structure`'s own, by its layer and datatype, as its
/// bounding box.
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

/// The box of `squares`.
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

/// The top cell of `cells` and its strips.
fn strips(cells: &Library) -> (String, Vec<FillStrip>) {
    let top = (cells.cells.iter())
        .find(|c| c.name == cells.top)
        .expect("the top cell");
    let Some(cell::Body::Geometry(geometry)) = &top.body else {
        panic!("{} is drawn elsewhere", top.name);
    };
    (top.name.clone(), geometry.strips.clone())
}

/// What is wrong with `fill`'s squares in `strip`'s mirrored parts, of a
/// cell whose drawn box spans `y0` to `y1` up and down: each square inside a
/// band without each image that its part takes; and how many squares its
/// mirrored parts hold.
fn unmirrored(
    strip: &FillStrip,
    fill: &BTreeSet<Square>,
    y0: i64,
    y1: i64,
) -> (Vec<String>, usize) {
    let x_band = strip.axis_x.map(|ax| {
        let h = (ax - strip.x0).min(strip.x1 - ax);
        (ax - h, ax + h)
    });
    // Doubled, as the axis is.
    let y_band = strip.twice_axis_y.map(|a| {
        let v = (a - 2 * y0).min(2 * y1 - a);
        (a - v, a + v)
    });
    let across = |(layer, (x0, y0, x1, y1)): &Square| -> Square {
        let ax = strip.axis_x.expect("an axis across");
        (*layer, (2 * ax - x1, *y0, 2 * ax - x0, *y1))
    };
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
        let in_x = x_band.is_some_and(|(lo, hi)| lo <= *x0 && *x1 <= hi);
        let in_y = y_band.is_some_and(|(lo, hi)| lo <= 2 * y0 && 2 * y1 <= hi);
        let images: Vec<Square> = match (in_x, in_y) {
            (true, true) => vec![across(square), upright(square), upright(&across(square))],
            (true, false) => vec![across(square)],
            (false, true) => vec![upright(square)],
            (false, false) => continue,
        };
        held += 1;
        for image in images {
            if !fill.contains(&image) {
                wrong.push(format!(
                    "{square:?} of the strip {} has no image {image:?}",
                    strip.frame
                ));
            }
        }
    }
    (wrong, held)
}

#[test]
fn each_fixtures_strips_are_its_frames_and_each_mirrored_part_is_its_own_image() {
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
            let heights: BTreeSet<i64> = written.iter().filter_map(|s| s.twice_axis_y).collect();
            if LEVEL.contains(fixture) && heights.len() != 1 {
                problems.push(format!(
                    "{label}: its frames are mirrored top to bottom about {heights:?} nm, twice \
                     over, not one height"
                ));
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
                if strip.axis_x.is_none() && strip.twice_axis_y.is_none() {
                    continue;
                }
                let (wrong, held) = unmirrored(strip, &fill, y0, y1);
                problems.extend(wrong.into_iter().map(|w| format!("{label}: {w}")));
                let unfilled = UNFILLED.contains(&(fixture, pdk, strip.frame.as_str()));
                match (held, unfilled) {
                    (0, false) => problems.push(format!(
                        "{label}: the strip {} holds no mirrored fill",
                        strip.frame
                    )),
                    (1.., true) => problems.push(format!(
                        "{label}: the strip {} holds mirrored fill, which UNFILLED says it doesn't",
                        strip.frame
                    )),
                    _ => {}
                }
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
