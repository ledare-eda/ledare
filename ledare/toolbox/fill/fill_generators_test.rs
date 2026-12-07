// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests the fill's program (fill.rs, fill_main.rs) on a PDK, with its own
//! generator, run as the layout's fill action runs it (fill_testing.rs): a
//! block's fill stands inside its ring and gets the PDK's marks over its
//! box; a mirrored fill is its own
//! image across the axis, and across the middle row too where the layout asks
//! for it (`Cell.top_to_bottom`); a mirrored fill keeps each boundary that it
//! measures from either side (`FillLayer.boundaries`) where the boundary's
//! image would hide it, and fills as before where the drawing is its own
//! image, in two shapes or one; a parent's fill keeps out of the blocks
//! that it places, whose stripped marks are gone; and a placed block's fill
//! gives way to the metal that its placers draw over it (pruned.rs): a
//! square that a middle level removes doesn't return at the top, gf180mcuD's
//! dummy COMP and poly2 stay whole under a parent's metal, or the fill
//! refuses, an off-centre mirrored block gives way in pairs in its band and
//! singly beyond, a cell whose every placement is pruned is written pruned
//! alone, in a GDS of one top cell, and a parent's wire takes a block's
//! squares on its own metal and on the metals beside it, the marks staying
//! whole. And of a layout of several frames that lists its strips
//! (`Cell.strips`): each strip's mirrored parts are their own images about
//! its lines, every square stands inside its strip, half the space from a
//! seam, none in a strip narrower than a square, none nearer a boundary that
//! crosses a seam than the fill keeps; strips that mirror nothing hold no
//! square across a seam; a well that no strip's fill reaches is no refusal of
//! it, nor one whose image only a flip that no part takes would bring near,
//! and one across a seam beside a mirrored strip is; an axis height off the
//! grid is refused, and one halfway between its points fills on it; a well
//! whose box alone spans a mirrored part fills; the count compares
//! two complete fills and names the frames; a cell that also asks for fill
//! mirrored across its middle row is refused; and a placed block gives way in
//! pairs under its placer's metal.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use fill_testing::{
    Box4, CountTools, Drawn, Plan, Rect, Strips, descriptor, fill_config, filled, filled_all,
    filled_and_counted, gds_layer as layer, holder, nm, nm_box, polygons, strip,
};
use pdk_rust_proto::ledare::{FillBoundary, Pdk};

/// The block's box, in µm: 80 wide about the axis, 60 tall.
const BOX: (f64, f64, f64, f64) = (-40.0, 0.0, 40.0, 60.0);
/// A wire on m1 left of the axis alone, and one on m2 below the middle row
/// alone.
const LEFT: (f64, f64, f64, f64) = (-30.0, 20.0, -20.0, 22.0);
const LOW: (f64, f64, f64, f64) = (5.0, 10.0, 25.0, 12.0);
/// The box of the boundaries' fixtures, in µm: room for every fill layer
/// inside its ring, gf180mcuD's dummy poly2 inside its 29.7 µm, about the
/// rectangles that the tests draw; its middle row at y = 70.
const BOUNDARY_BOX: (f64, f64, f64, f64) = (-90.0, 0.0, 90.0, 140.0);

/// A fill square: its layer, its datatype and its corners in nm.
type Key = (u16, u16, Box4);

fn rect((layer, datatype): (u16, u16), corners: Box4) -> Rect {
    Rect {
        layer,
        datatype,
        corners,
    }
}

/// The block: m1 at the corners of its box, `box_um`, LEFT on m1 and LOW
/// on m2.
fn block(pdk: &Pdk, name: &str, box_um: (f64, f64, f64, f64)) -> Drawn {
    let (m1, m2) = (layer(pdk, "m1"), layer(pdk, "m2"));
    let (x0, y0, x1, y1) = box_um;
    let mut rects: Vec<Rect> = [
        (x0, y0),
        (x0, y1 - 1.0),
        (x1 - 1.0, y0),
        (x1 - 1.0, y1 - 1.0),
    ]
    .into_iter()
    .map(|(x, y)| rect(m1, nm_box((x, y, x + 1.0, y + 1.0))))
    .collect();
    rects.push(rect(m1, nm_box(LEFT)));
    rects.push(rect(m2, nm_box(LOW)));
    Drawn {
        name: name.to_string(),
        rects,
        placed: Vec::new(),
        polygons: Vec::new(),
    }
}

/// The fill squares of a holder's polygons, on the fill's layers.
fn squares(pdk: &Pdk, found: &[Rect]) -> BTreeSet<Key> {
    let layers: BTreeSet<(u16, u16)> = (pdk.verification.fill.layers.iter())
        .map(|f| (f.gds.layer as u16, f.gds.datatype as u16))
        .collect();
    (found.iter())
        .filter(|r| layers.contains(&(r.layer, r.datatype)))
        .map(|r| (r.layer, r.datatype, r.corners))
        .collect()
}

fn image(key: Key, x: bool, y: bool) -> Key {
    let (layer, datatype, (mut x0, mut y0, mut x1, mut y1)) = key;
    let middle = nm(BOX.1 + BOX.3);
    if x {
        (x0, x1) = (-x1, -x0);
    }
    if y {
        (y0, y1) = (middle - y1, middle - y0);
    }
    (layer, datatype, (x0, y0, x1, y1))
}

fn plans(planned: &[(&str, Plan)]) -> BTreeMap<String, Plan> {
    (planned.iter())
        .map(|(name, plan)| ((*name).to_string(), plan.clone()))
        .collect()
}

/// `blk`'s holder's polygons, filled alone as `plan` says.
fn filled_alone(blk: Drawn, plan: Plan) -> Result<Vec<Rect>, String> {
    let library = filled(&[blk], "blk", &plans(&[("blk", plan)]))?;
    Ok(polygons(holder(&library, "blk")))
}

/// How far a square, `corners`, stands from the boundary of `rect`, in nm,
/// as a generator's sizing measures it, and whether inside it; 0 where it
/// crosses it.
fn to_boundary(corners: Box4, rect: Box4) -> (i64, bool) {
    let (sx0, sy0, sx1, sy1) = corners;
    let (x0, y0, x1, y1) = rect;
    if x0 <= sx0 && sx1 <= x1 && y0 <= sy0 && sy1 <= y1 {
        return ((sx0 - x0).min(x1 - sx1).min(sy0 - y0).min(y1 - sy1), true);
    }
    (
        (x0 - sx1).max(sx0 - x1).max(y0 - sy1).max(sy0 - y1).max(0),
        false,
    )
}

/// The fill of a block in BOUNDARY_BOX that draws `rects` on `boundary`'s
/// layer, as `plan` fills it, by each fill layer; the program's words where
/// it fails.
fn boundary_fill(
    pdk: &Pdk,
    boundary: &FillBoundary,
    rects: &[(f64, f64, f64, f64)],
    plan: &Plan,
) -> Result<HashMap<(u16, u16), BTreeSet<Box4>>, String> {
    let mut blk = block(pdk, "blk", BOUNDARY_BOX);
    let on = (boundary.gds.layer as u16, boundary.gds.datatype as u16);
    blk.rects.extend(rects.iter().map(|&r| rect(on, nm_box(r))));
    let mut found: HashMap<(u16, u16), BTreeSet<Box4>> = HashMap::new();
    for (layer, datatype, corners) in squares(pdk, &filled_alone(blk, plan.clone())?) {
        found.entry((layer, datatype)).or_default().insert(corners);
    }
    Ok(found)
}

#[test]
fn inside_its_ring_and_marked() {
    let pdk = descriptor();
    let spec = &pdk.verification.fill;
    let holder = filled_alone(block(&pdk, "blk", BOX), Plan::default()).expect("filled");
    let found = squares(&pdk, &holder);
    assert!(!found.is_empty());
    let edges: HashMap<(u16, u16), i64> = (spec.layers.iter())
        .map(|f| ((f.gds.layer as u16, f.gds.datatype as u16), f.edge_nm))
        .collect();
    let (x0, y0, x1, y1) = nm_box(BOX);
    for &(layer, datatype, (sx0, sy0, sx1, sy1)) in &found {
        let edge = edges[&(layer, datatype)];
        assert!(
            x0 + edge <= sx0 && sx1 <= x1 - edge && y0 + edge <= sy0 && sy1 <= y1 - edge,
            "{layer}/{datatype} square at ({sx0}, {sy0}) is within its ring"
        );
    }
    let marks: BTreeSet<(u16, u16)> = (holder.iter())
        .filter(|r| r.corners == nm_box(BOX))
        .map(|r| (r.layer, r.datatype))
        .collect();
    let expected: BTreeSet<(u16, u16)> = (spec.marks.iter())
        .map(|m| (m.gds.layer as u16, m.gds.datatype as u16))
        .collect();
    assert_eq!(marks, expected);
}

#[test]
fn mirrored() {
    // The fill is its own image across the axis, and none of it stands on
    // LEFT's image; across the middle row too where the plan says, none of
    // it on LOW's image either, and `--mirrored` records the polygon counts
    // against mirroring across the axis alone.
    let pdk = descriptor();
    let spec = &pdk.verification.fill;
    let mut by_plan = Vec::new();
    for across_middle in [false, true] {
        let plan = Plan {
            mirrored: true,
            across_middle,
        };
        let mut planned = BTreeMap::new();
        planned.insert("blk".to_string(), plan);
        let (library, _, mirrored) =
            filled_all(&[block(&pdk, "blk", BOX)], "blk", &planned).expect("filled");
        let found = squares(&pdk, &polygons(holder(&library, "blk")));
        assert!(!found.is_empty(), "across the middle: {across_middle}");
        let across_axis: BTreeSet<Key> = found.iter().map(|&k| image(k, true, false)).collect();
        assert_eq!(across_axis, found, "across the middle: {across_middle}");
        if across_middle {
            let across_row: BTreeSet<Key> = found.iter().map(|&k| image(k, false, true)).collect();
            assert_eq!(across_row, found);
        }
        let (m1, m2) = (layer(&pdk, "m1"), layer(&pdk, "m2"));
        let mut images = vec![(m1, nm_box((-LEFT.2, LEFT.1, -LEFT.0, LEFT.3)))];
        if across_middle {
            let middle = BOX.1 + BOX.3;
            images.push((m2, nm_box((LOW.0, middle - LOW.3, LOW.2, middle - LOW.1))));
        }
        let filled_as: HashMap<(u16, u16), (u16, u16)> = (spec.layers.iter())
            .map(|f| {
                (
                    (f.gds.layer as u16, f.gds.datatype as u16),
                    layer(&pdk, &f.layer),
                )
            })
            .collect();
        for &(drawn, (ix0, iy0, ix1, iy1)) in &images {
            for &(layer, datatype, (sx0, sy0, sx1, sy1)) in &found {
                if filled_as[&(layer, datatype)] != drawn {
                    continue;
                }
                assert!(
                    !(sx0 < ix1 && ix0 < sx1 && sy0 < iy1 && iy0 < sy1),
                    "a square at ({sx0}, {sy0}) stands on an image"
                );
            }
        }
        by_plan.push((found, mirrored));
    }
    let (axis_squares, axis_record) = &by_plan[0];
    assert!(!axis_record.across_middle && axis_record.layers.is_empty());
    let (mid_squares, mid_record) = &by_plan[1];
    assert!(mid_record.across_middle);
    let expected: Vec<(&str, u64, u64)> = spec
        .layers
        .iter()
        .filter_map(|f| {
            let on = (f.gds.layer as u16, f.gds.datatype as u16);
            let m = mid_squares
                .iter()
                .filter(|&&(l, d, _)| (l, d) == on)
                .count() as u64;
            let a = axis_squares
                .iter()
                .filter(|&&(l, d, _)| (l, d) == on)
                .count() as u64;
            (m > 0 || a > 0).then_some((f.layer.as_str(), m, a))
        })
        .collect();
    let recorded: Vec<(&str, u64, u64)> = mid_record
        .layers
        .iter()
        .map(|l| (l.layer.as_str(), l.across_middle, l.across_axis))
        .collect();
    assert_eq!(recorded, expected);
}

#[test]
fn mirrored_off_centre() {
    // A box that reaches further right of the axis than left, by more than
    // the generator's frame, as the Miller OTA's does: the images of what
    // stands right of the axis reach past the box's left edge, and no
    // square stands outside the box.
    let pdk = descriptor();
    let box_um = (-40.0, 0.0, 120.0, 60.0);
    let plan = Plan {
        mirrored: true,
        ..Plan::default()
    };
    let found = squares(
        &pdk,
        &filled_alone(block(&pdk, "blk", box_um), plan).expect("filled"),
    );
    assert!(!found.is_empty());
    let (x0, y0, x1, y1) = nm_box(box_um);
    for &(_, _, (sx0, sy0, sx1, sy1)) in &found {
        assert!(
            x0 <= sx0 && sx1 <= x1 && y0 <= sy0 && sy1 <= y1,
            "a square at ({sx0}, {sy0}) stands outside the box"
        );
    }
}

#[test]
fn a_hidden_boundary() {
    // A layer whose boundary a fill keeps from on either side, drawn across
    // the axis and not its own image there, so that its image across the
    // axis takes its boundary left of the axis inside it: no square nearer
    // to that boundary than the fill keeps, mirrored or not, as the
    // generator keeps it; some square near it; and, mirrored, every square
    // of the fill without the layer that stands clear of its boundary and of
    // its image's, which the fill keeps.
    let pdk = descriptor();
    let spec = &pdk.verification.fill;
    let crossing = (-10.0, 50.0, 40.0, 90.0);
    let image = (-40.0, 50.0, 10.0, 90.0);
    let drawn = nm_box(crossing);
    let boundaries: Vec<_> = (spec.layers.iter())
        .flat_map(|f| f.boundaries.iter().map(move |b| (f, b)))
        .collect();
    assert!(!boundaries.is_empty() || !spec.mirrored);
    for (fill_layer, boundary) in boundaries {
        for mirrored in [false, true] {
            let what = format!(
                "fill {}, boundary {}, mirrored {mirrored}",
                fill_layer.layer, boundary.name
            );
            let plan = Plan {
                mirrored,
                ..Plan::default()
            };
            let on = (fill_layer.gds.layer as u16, fill_layer.gds.datatype as u16);
            let found = boundary_fill(&pdk, boundary, &[crossing], &plan).expect("filled");
            let squares = found.get(&on).unwrap_or_else(|| panic!("{what}: no fill"));
            let mut near = Vec::new();
            let mut nearest: Option<i64> = None;
            for &corners in squares {
                let (gap, inside) = to_boundary(corners, drawn);
                let keeps = if inside {
                    boundary.inside_nm
                } else {
                    boundary.outside_nm
                };
                if gap < keeps {
                    near.push(corners);
                }
                nearest = Some(nearest.map_or(gap, |n| n.min(gap)));
            }
            assert_eq!(
                near,
                Vec::<Box4>::new(),
                "{what}: squares nearer than the fill keeps"
            );
            let nearest = nearest.unwrap_or_else(|| panic!("{what}: no fill"));
            assert!(nearest < 20000, "{what}: no square near the boundary");
            if !mirrored {
                continue;
            }
            let margin = boundary.outside_nm.max(boundary.inside_nm) + 6000;
            let without = boundary_fill(&pdk, boundary, &[], &plan).expect("filled");
            let clear: BTreeSet<Box4> = (without[&on].iter())
                .filter(|&&corners| {
                    [crossing, image]
                        .iter()
                        .all(|&r| to_boundary(corners, nm_box(r)).0 >= margin)
                })
                .copied()
                .collect();
            assert!(!clear.is_empty(), "{what}");
            assert!(
                clear.is_subset(squares),
                "{what}: squares clear of the boundaries lost"
            );
        }
    }
}

#[test]
fn a_compound_boundary() {
    // A layer whose boundary a fill keeps from, drawn as one rectangle that
    // is its own image across the axis and across the middle row, and again
    // as two that overlap across the axis, or across the middle row, each
    // reaching past it: the same fill, mirrored across the axis, and across
    // the middle row too, as the seams between the two are no boundary; and
    // some of it near the rectangle. Two that only touch at the axis, or at
    // the middle row, are refused by name: gdstk may cut such shapes into
    // polygons that keep to one side (mirrored.rs's `unsure`).
    let pdk = descriptor();
    let spec = &pdk.verification.fill;
    let whole = (-20.0, 50.0, 20.0, 90.0);
    let halves = [
        (
            false,
            vec![(-20.0, 50.0, 5.0, 90.0), (-5.0, 50.0, 20.0, 90.0)],
        ),
        (
            true,
            vec![(-20.0, 50.0, 20.0, 75.0), (-20.0, 65.0, 20.0, 90.0)],
        ),
    ];
    let touching = [
        (
            vec![(-20.0, 50.0, 0.0, 90.0), (0.0, 50.0, 20.0, 90.0)],
            "which ends at or left of the axis, joined to shapes across it",
        ),
        (
            vec![(-20.0, 50.0, 20.0, 70.0), (-20.0, 70.0, 20.0, 90.0)],
            "which ends at or below the middle row, joined to shapes across it",
        ),
    ];
    // Each boundary by its layer, the last of a layer's, as the Python's
    // dict of them held it.
    let mut by_layer: BTreeMap<(i32, i32), &FillBoundary> = BTreeMap::new();
    for f in &spec.layers {
        for b in &f.boundaries {
            by_layer.insert((b.gds.layer, b.gds.datatype), b);
        }
    }
    assert!(!by_layer.is_empty() || !spec.mirrored);
    for boundary in by_layer.values() {
        let kept: Vec<(u16, u16)> = (spec.layers.iter())
            .filter(|f| f.boundaries.iter().any(|b| b.gds == boundary.gds))
            .map(|f| (f.gds.layer as u16, f.gds.datatype as u16))
            .collect();
        for (k, (across_middle, split)) in halves.iter().enumerate() {
            let what = format!(
                "boundary {}, across the middle {across_middle}",
                boundary.name
            );
            let plan = Plan {
                mirrored: true,
                across_middle: *across_middle,
            };
            let one = boundary_fill(&pdk, boundary, &[whole], &plan).expect("filled");
            assert_eq!(
                boundary_fill(&pdk, boundary, split, &plan).expect("filled"),
                one,
                "{what}"
            );
            let (rects, refusal) = &touching[k];
            let words = boundary_fill(&pdk, boundary, rects, &plan)
                .expect_err(&format!("{what}: two that touch refused"));
            assert!(
                words.contains(refusal),
                "{what}: refused in the words {words:?}"
            );
            assert_eq!(
                words.contains("`mirror_y` without `within`"),
                *across_middle,
                "{what}: middle-row hint mismatch in {words:?}"
            );
            assert_eq!(
                words.contains("`top_to_bottom()`"),
                *across_middle,
                "{what}: top_to_bottom hint mismatch in {words:?}"
            );
            assert!(
                (kept.iter())
                    .flat_map(|on| one.get(on).into_iter().flatten())
                    .any(|&corners| to_boundary(corners, nm_box(whole)).0 < 20000),
                "{what}: no square near the rectangle"
            );
        }
    }
}

#[test]
fn middle_row_boundary_crossings_allowed_and_refused() {
    // Across the middle row on a measured boundary layer (`FillLayer.boundaries`),
    // with `across_middle = true`:
    // 1) A single rectangle crossing the middle row unevenly (-5 to +20 um
    //    about y = 70 um) fills;
    // 2) Two mirrored rectangles meeting at y = 70 um are refused;
    // 3) An L-shaped polygon staying strictly below y = 70 um fills;
    // 4) An L-shaped polygon reaching across y = 70 um is refused;
    // 5) Two joined rectangles reaching across y = 70 um where the lower ends
    //    below y = 70 um are refused;
    // 6) An L-shaped polygon starting 0.5 nm below an odd-height middle row
    //    (y = 70_002 nm vs middle row 70_002.5 nm) fills, because `unsure` tests
    //    `group.y0 + 1` (every positive-area polygon has top >= group.y0 + 1).
    let pdk = descriptor();
    let spec = &pdk.verification.fill;
    let Some(boundary) = spec.layers.iter().flat_map(|f| &f.boundaries).next() else {
        assert!(!spec.mirrored);
        return;
    };
    let on = (boundary.gds.layer as u16, boundary.gds.datatype as u16);
    let plan = Plan {
        mirrored: true,
        across_middle: true,
    };

    // 1) Single uneven rectangle: y = 65..90 um across middle row y = 70 um.
    let uneven = boundary_fill(&pdk, boundary, &[(-20.0, 65.0, 20.0, 90.0)], &plan)
        .expect("single uneven rectangle across the middle row is allowed");
    assert!(
        uneven.values().any(|s| !s.is_empty()),
        "uneven crossing rectangle still gets fill"
    );

    // 2) Two mirrored rectangles meeting at the middle row y = 70 um: refused
    //    even though the drawing is top-to-bottom symmetric.
    let meet_err = boundary_fill(
        &pdk,
        boundary,
        &[(-20.0, 50.0, 20.0, 70.0), (-20.0, 70.0, 20.0, 90.0)],
        &plan,
    )
    .expect_err("two mirrored rectangles meeting at the middle row are refused");
    assert!(
        meet_err.contains("which ends at or below the middle row, joined to shapes across it"),
        "unexpected refusal: {meet_err:?}"
    );
    assert!(
        meet_err.contains("`mirror_y` without `within`") && meet_err.contains("`top_to_bottom()`")
    );

    // 3) Non-rectangular L-shape strictly right of x = 0 and below y = 70 um:
    //    allowed (neither crosses the axis nor the middle row).
    let mut below_l = block(&pdk, "blk", BOUNDARY_BOX);
    below_l.polygons.push((
        on,
        vec![
            (5_000, 40_000),
            (25_000, 40_000),
            (25_000, 60_000),
            (15_000, 60_000),
            (15_000, 65_000),
            (5_000, 65_000),
        ],
    ));
    let below_ok = filled_alone(below_l, plan.clone())
        .expect("non-rectangular boundary staying below the middle row is allowed");
    assert!(!squares(&pdk, &below_ok).is_empty());

    // 4) Non-rectangular L-shape strictly right of x = 0 reaching across
    //    y = 70 um: refused across the middle row.
    let mut crossing_l = block(&pdk, "blk", BOUNDARY_BOX);
    crossing_l.polygons.push((
        on,
        vec![
            (5_000, 60_000),
            (25_000, 60_000),
            (25_000, 75_000),
            (15_000, 75_000),
            (15_000, 90_000),
            (5_000, 90_000),
        ],
    ));
    let l_err = filled_alone(crossing_l, plan.clone())
        .expect_err("non-rectangular polygon crossing the middle row is refused");
    assert!(
        l_err.contains("which isn't a rectangle, joined to shapes across the middle row"),
        "unexpected refusal: {l_err:?}"
    );
    assert!(l_err.contains("`mirror_y` without `within`") && l_err.contains("`top_to_bottom()`"));

    // 5) Lower rectangle ending below y = 70 um overlapping an upper crossing
    //    rectangle (both strictly right of x = 0): refused across the middle row.
    let lower_err = boundary_fill(
        &pdk,
        boundary,
        &[(5.0, 50.0, 20.0, 68.0), (10.0, 65.0, 25.0, 90.0)],
        &plan,
    )
    .expect_err("crossing group with a rectangle ending below the middle row is refused");
    assert!(
        lower_err.contains("which ends at or below the middle row, joined to shapes across it"),
        "unexpected refusal: {lower_err:?}"
    );
    assert!(
        lower_err.contains("`mirror_y` without `within`")
            && lower_err.contains("`top_to_bottom()`")
    );

    // 6) Non-rectangular L-shape strictly right of x = 0 starting 0.5 nm below
    //    the middle row (box y = 0..140_005 nm -> middle row 70_002.5 nm;
    //    L-shape y0 = 70_002 nm -> y0 + 1 = 70_003 nm > 70_002.5 nm): allowed.
    let odd_box = (-90.0, 0.0, 90.0, 140.005);
    let mut half_nm_l = block(&pdk, "blk", odd_box);
    half_nm_l.polygons.push((
        on,
        vec![
            (5_000, 70_002),
            (25_000, 70_002),
            (25_000, 80_000),
            (15_000, 80_000),
            (15_000, 90_000),
            (5_000, 90_000),
        ],
    ));
    let half_nm_ok = filled_alone(half_nm_l, plan)
        .expect("L-shape starting 0.5 nm below the middle row is allowed");
    assert!(!squares(&pdk, &half_nm_ok).is_empty());
}

#[test]
fn a_parent() {
    // A parent's own fill keeps out of the blocks that it places, on every
    // layer that they mark, and their stripped marks are gone, the parent's
    // kept.
    let pdk = descriptor();
    let spec = &pdk.verification.fill;
    let blk = block(&pdk, "blk", BOX);
    let top = Drawn {
        name: "top".to_string(),
        rects: vec![rect(layer(&pdk, "m3"), nm_box((-90.0, -40.0, 90.0, -39.0)))],
        placed: vec![
            ("blk".to_string(), -45000, 0),
            ("blk".to_string(), 45000, 0),
        ],
        polygons: Vec::new(),
    };
    let library = filled(
        &[top, blk],
        "top",
        &plans(&[("blk", Plan::default()), ("top", Plan::default())]),
    )
    .expect("filled");
    let parent = polygons(holder(&library, "top"));
    let own = squares(&pdk, &parent);
    assert!(!own.is_empty());
    let (x0, y0, x1, y1) = nm_box(BOX);
    for &(_, _, (sx0, sy0, sx1, sy1)) in &own {
        for dx in [-45000, 45000] {
            assert!(
                !(sx0 < x1 + dx && x0 + dx < sx1 && sy0 < y1 && y0 < sy1),
                "the parent's square at ({sx0}, {sy0}) stands in a block"
            );
        }
    }
    let stripped: BTreeSet<(u16, u16)> = (spec.marks.iter())
        .filter(|m| m.stripped)
        .map(|m| (m.gds.layer as u16, m.gds.datatype as u16))
        .collect();
    let child: BTreeSet<(u16, u16)> = (polygons(holder(&library, "blk")).iter())
        .map(|r| (r.layer, r.datatype))
        .collect();
    let parents: BTreeSet<(u16, u16)> = parent.iter().map(|r| (r.layer, r.datatype)).collect();
    assert!(child.is_disjoint(&stripped));
    assert!(stripped.is_subset(&parents));
}

/// The fill squares of the cell `name` of `library`.
fn fill_of(pdk: &Pdk, library: &gds::Library, name: &str) -> BTreeSet<Key> {
    squares(pdk, &polygons(fill_testing::cell(library, name)))
}

/// The fill cell that `library`'s top fill cell places at `(x, y)`,
/// unturned, of the cell `cell`: its name.
fn placed_fill(library: &gds::Library, top: &str, cell: &str, (x, y): (i64, i64)) -> String {
    let found: Vec<String> = (holder(library, top).elements.iter())
        .filter_map(|e| match &e.kind {
            gds::ElementKind::Reference(r)
                if r.transform.is_none()
                    && (i64::from(r.origin.x), i64::from(r.origin.y)) == (x, y)
                    && r.structure.starts_with(cell) =>
            {
                Some(r.structure.clone())
            }
            _ => None,
        })
        .collect();
    assert_eq!(found.len(), 1, "{cell} at ({x}, {y}): {found:?}");
    found[0].clone()
}

/// A wire, of the PDK's layer `layer`, across `box_um` from x0 to x1 at
/// y0 to y1 in µm, standing out of it by 5 µm.
fn across(pdk: &Pdk, layer: &str, (x0, y0, x1, y1): (f64, f64, f64, f64)) -> Rect {
    rect(
        fill_testing::gds_layer(pdk, layer),
        nm_box((x0 - 5.0, y0, x1 + 5.0, y1)),
    )
}

/// A wire, of the PDK's layer `layer`, down `box_um` from y0 to y1 at
/// x0 to x1 in µm, standing out of it by 5 µm.
fn down(pdk: &Pdk, layer: &str, (x0, y0, x1, y1): (f64, f64, f64, f64)) -> Rect {
    rect(
        fill_testing::gds_layer(pdk, layer),
        nm_box((x0, y0 - 5.0, x1, y1 + 5.0)),
    )
}

/// The squares of `squares` on the fill layer of the drawn layer `name`.
fn on_layer(pdk: &Pdk, squares: &BTreeSet<Key>, name: &str) -> BTreeSet<Key> {
    let gds: BTreeSet<(u16, u16)> = (pdk.verification.fill.layers.iter())
        .filter(|f| f.layer == name)
        .map(|f| (f.gds.layer as u16, f.gds.datatype as u16))
        .collect();
    (squares.iter())
        .filter(|(l, d, _)| gds.contains(&(*l, *d)))
        .copied()
        .collect()
}

/// The box of the nested fixtures, in µm: BOX's.
const NESTED: (f64, f64, f64, f64) = BOX;

/// How far the PDK's generator keeps its metal fill from a shape on the
/// same metal, in nm: on gf180mcuD 2 µm (DM.3), on sky130A 3 µm, as Ledare
/// keeps the style's coarser passes (`FillConfig.magic`).
fn reach() -> i64 {
    if fill_testing::pdk_name() == "gf180mcuD" {
        2000
    } else {
        3000
    }
}

#[test]
fn a_square_that_the_middle_level_removes_doesnt_return_at_the_top() {
    // Three levels: t places m, which places c, BOX's, whose fill
    // is c's own; m draws an m3 wire across c, and t an m3 wire across it
    // too, through m, nearer the top. c's fill where t places it holds no
    // square that its fill in m's own layout doesn't, and each level takes
    // some out.
    let pdk = descriptor();
    let c = block(&pdk, "c", NESTED);
    let low = across(&pdk, "m3", (-40.0, 24.0, 40.0, 25.0));
    let high = across(&pdk, "m3", (-40.0, 38.0, 40.0, 39.0));
    let m = Drawn {
        name: "m".to_string(),
        rects: vec![low],
        placed: vec![("c".to_string(), 0, 0)],
        polygons: Vec::new(),
    };
    let t = Drawn {
        name: "t".to_string(),
        rects: vec![high],
        placed: vec![("m".to_string(), 0, 0)],
        polygons: Vec::new(),
    };
    let every = plans(&[
        ("c", Plan::default()),
        ("m", Plan::default()),
        ("t", Plan::default()),
    ]);
    let (alone, _) = fill_testing::filled_with(
        std::slice::from_ref(&c),
        "c",
        &plans(&[("c", Plan::default())]),
    )
    .expect("c filled");
    let own = fill_of(&pdk, &alone, "c_fill");
    let (middle, middles) = fill_testing::filled_with(
        &[m.clone(), c.clone()],
        "m",
        &plans(&[("c", Plan::default()), ("m", Plan::default())]),
    )
    .expect("m filled");
    let (top, tops) = fill_testing::filled_with(&[t, m, c.clone()], "t", &every).expect("t filled");
    let in_middle = fill_of(&pdk, &middle, &middles.placements[0].fill_cell);
    let of_c: Vec<_> = (tops.placements.iter()).filter(|p| p.cell == "c").collect();
    assert_eq!(of_c.len(), 1);
    let names: Vec<&str> = of_c[0].path.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["X0", "X0"]);
    assert!(of_c[0].path.iter().all(|s| s.member.as_option().is_none()));
    let in_top = fill_of(&pdk, &top, &of_c[0].fill_cell);
    assert!(in_middle.is_subset(&own));
    assert!(
        in_top.is_subset(&in_middle),
        "{:?}",
        in_top.difference(&in_middle)
    );
    assert!(
        in_middle.len() < own.len(),
        "m's wire takes some of c's squares"
    );
    assert!(in_top.len() < in_middle.len(), "t's wire takes more");
    // The generator alone with wires in view: c drawn with them.
    let generated = |wires: &[Rect]| {
        let mut wired = c.clone();
        wired.rects.extend(wires.iter().map(|r| {
            let (x0, y0, x1, y1) = r.corners;
            let (bx0, _, bx1, _) = nm_box(NESTED);
            rect((r.layer, r.datatype), (x0.max(bx0), y0, x1.min(bx1), y1))
        }));
        let library =
            fill_testing::filled(&[wired], "c", &plans(&[("c", Plan::default())])).expect("filled");
        fill_of(&pdk, &library, "c_fill")
    };
    // With t's wire alone in view, the generator keeps squares of c's own
    // that m's wire took out: t's layout of c holds none of them, as each
    // level sees the metal of the levels below it and keeps no square that
    // the level below left out. No real generator gives back, with more
    // metal in view, a square of the block's own that it left out with less
    // (none in 1,266 pairs of a middle and a top wire tried over a block,
    // plain and mirrored, on either PDK), so a real fixture can't hold a
    // square that only the intersection at m's level keeps out;
    // fill_tests.rs's fake generator, which does give one back, holds that
    // intersection (`a_square_that_one_level_leaves_out_doesnt_return_at_the_next`).
    let above = generated(&[high]);
    let below: BTreeSet<Key> = (own.intersection(&above))
        .filter(|k| !in_middle.contains(k))
        .copied()
        .collect();
    assert!(!below.is_empty(), "t's wire alone takes what m's took");
    assert!(
        below.is_disjoint(&in_top),
        "{:?}",
        below.intersection(&in_top)
    );
    // With both in view, on sky130A, the generator places squares that m's
    // layout of c doesn't hold, which t's doesn't either.
    let more: BTreeSet<Key> = generated(&[low, high])
        .difference(&in_middle)
        .copied()
        .collect();
    if fill_testing::pdk_name() == "sky130A" {
        assert!(
            !more.is_empty(),
            "the generator places no square that m's layout hasn't"
        );
    }
    assert!(more.is_disjoint(&in_top));
}

#[test]
fn dummy_comp_and_poly2_stay_whole_under_a_parents_metal() {
    // gf180mcuD: a block large enough for dummy poly2 inside its 29.7 um
    // ring, under a parent's m3 and m4 wires: its metal fill near the wires
    // gives way, on their metals and the metals beside them, and its dummy
    // COMP and poly2, in pairs, stay as its own. A parent's m1 across it,
    // which the generator keeps dummy poly2 2 um from (DPF.12), is refused,
    // by the layer.
    let pdk = descriptor();
    if fill_testing::pdk_name() != "gf180mcuD" {
        return;
    }
    let box_um = (0.0, 0.0, 160.0, 140.0);
    let d = block(&pdk, "d", box_um);
    let parent = |rects: Vec<Rect>| Drawn {
        name: "p".to_string(),
        rects,
        placed: vec![("d".to_string(), 0, 0)],
        polygons: Vec::new(),
    };
    let planned = plans(&[("d", Plan::default()), ("p", Plan::default())]);
    let wires = vec![
        across(&pdk, "m3", (0.0, 70.0, 160.0, 71.0)),
        down(&pdk, "m4", (90.0, 0.0, 91.0, 140.0)),
    ];
    let (library, removed) =
        fill_testing::filled_with(&[parent(wires), d.clone()], "p", &planned).expect("filled");
    let (alone, _) = fill_testing::filled_with(
        std::slice::from_ref(&d),
        "d",
        &plans(&[("d", Plan::default())]),
    )
    .expect("d filled");
    let own = fill_of(&pdk, &alone, "d_fill");
    let placed = fill_of(&pdk, &library, &removed.placements[0].fill_cell);
    for layer in ["diff", "poly"] {
        let mine = on_layer(&pdk, &own, layer);
        assert!(!mine.is_empty(), "{layer}");
        assert_eq!(on_layer(&pdk, &placed, layer), mine, "{layer}");
    }
    let lost: BTreeMap<&str, u64> = (removed.placements[0].removed.iter())
        .map(|count| (count.layer.as_str(), count.polygons))
        .collect();
    for layer in ["m2", "m3", "m4", "m5"] {
        assert!(lost.get(layer).is_some_and(|&n| n > 0), "{layer}: {lost:?}");
    }
    assert!(
        !lost.contains_key("diff") && !lost.contains_key("poly"),
        "{lost:?}"
    );
    let refused = fill_testing::filled(
        &[
            parent(vec![across(&pdk, "m1", (0.0, 70.0, 160.0, 71.0))]),
            d,
        ],
        "p",
        &planned,
    )
    .expect_err("refused");
    assert!(
        refused.contains("d's poly fill, which the extraction doesn't read as a conductor"),
        "{refused}"
    );
}

#[test]
fn an_off_centre_mirrored_blocks_fill_gives_way_in_pairs_in_the_band_and_singly_beyond() {
    // A mirrored block off its centre, 40 um left of its axis and 120 right,
    // under a parent's m1 wire within the band that both halves share and
    // another beyond it, on a metal that the block draws on: in the band its
    // fill stays its own image, so the wire takes fill from both halves;
    // beyond it, only the squares near the wire go.
    let pdk = descriptor();
    let box_um = (-40.0, 0.0, 120.0, 60.0);
    let blk = block(&pdk, "blk", box_um);
    let plan = Plan {
        mirrored: true,
        ..Plan::default()
    };
    let in_band = down(&pdk, "m1", (20.0, 0.0, 21.0, 60.0));
    let beyond = down(&pdk, "m1", (80.0, 0.0, 81.0, 60.0));
    let parent = Drawn {
        name: "p".to_string(),
        rects: vec![in_band, beyond],
        placed: vec![("blk".to_string(), 0, 0)],
        polygons: Vec::new(),
    };
    let (alone, _) = fill_testing::filled_with(
        std::slice::from_ref(&blk),
        "blk",
        &plans(&[("blk", plan.clone())]),
    )
    .expect("blk filled");
    let own = fill_of(&pdk, &alone, "blk_fill");
    let (library, removed) = fill_testing::filled_with(
        &[parent, blk],
        "p",
        &plans(&[("blk", plan), ("p", Plan::default())]),
    )
    .expect("filled");
    let placed = fill_of(&pdk, &library, &removed.placements[0].fill_cell);
    assert!(placed.is_subset(&own));
    let (half, _, _, _) = nm_box((40.0, 0.0, 0.0, 0.0));
    let band = |squares: &BTreeSet<Key>| -> BTreeSet<Key> {
        (squares.iter())
            .filter(|(_, _, (x0, _, x1, _))| -half <= *x0 && *x1 <= half)
            .copied()
            .collect()
    };
    let banded = band(&placed);
    let imaged: BTreeSet<Key> = banded.iter().map(|&k| image(k, true, false)).collect();
    assert_eq!(imaged, banded, "the band's fill is its own image");
    // The wire in the band and its image take squares on m1; so does the
    // one beyond.
    let m1 = |squares: &BTreeSet<Key>| on_layer(&pdk, squares, "m1");
    let near = |squares: &BTreeSet<Key>, (x0, x1): (i64, i64)| -> usize {
        (m1(squares).iter())
            .filter(|(_, _, (sx0, _, sx1, _))| *sx1 > x0 - reach() && *sx0 < x1 + reach())
            .count()
    };
    for (what, span) in [
        ("the wire in the band", (20_000, 21_000)),
        ("its image", (-21_000, -20_000)),
        ("the wire beyond", (80_000, 81_000)),
    ] {
        assert!(near(&own, span) > 0, "{what}: no square near it to take");
        assert_eq!(near(&placed, span), 0, "{what}: squares kept near it");
    }
    // Beyond the band, the squares far from the wire there stay.
    let far: BTreeSet<Key> = (own.iter())
        .filter(|(_, _, (x0, _, x1, _))| *x0 > half + 10_000 && (*x1 < 70_000 || *x0 > 91_000))
        .copied()
        .collect();
    assert!(!far.is_empty());
    assert!(far.is_subset(&placed), "{:?}", far.difference(&placed));
}

#[test]
fn a_cell_whose_every_placement_is_pruned_is_one_top_cells() {
    // A block placed twice under a parent's m3 wire, at the same place in
    // its frame, and once more under another: none takes its whole fill,
    // so its `_fill` isn't written; the two first share one pruned fill
    // cell; no drawn cell but the top's places a fill cell; and the GDS
    // has one top cell.
    let pdk = descriptor();
    let blk = block(&pdk, "blk", NESTED);
    let parent = Drawn {
        name: "p".to_string(),
        rects: vec![
            across(&pdk, "m3", (-40.0, 30.0, 140.0, 31.0)),
            across(&pdk, "m3", (160.0, 45.0, 240.0, 46.0)),
        ],
        placed: vec![
            ("blk".to_string(), 0, 0),
            ("blk".to_string(), 100_000, 0),
            ("blk".to_string(), 200_000, 0),
        ],
        polygons: Vec::new(),
    };
    let (library, removed) = fill_testing::filled_with(
        &[parent, blk],
        "p",
        &plans(&[("blk", Plan::default()), ("p", Plan::default())]),
    )
    .expect("filled");
    let tops = library.tops();
    assert_eq!(tops.len(), 1);
    assert_eq!(tops[0].name, "p");
    let names: Vec<&str> = library.structures.iter().map(|s| s.name.as_str()).collect();
    assert!(!names.contains(&"blk_fill"), "{names:?}");
    let cells: Vec<&str> = (removed.placements.iter())
        .map(|p| p.fill_cell.as_str())
        .collect();
    assert_eq!(cells[0], cells[1]);
    assert_ne!(cells[0], cells[2]);
    for cell in &cells {
        assert!(
            cell.starts_with("blk_pruned_") && cell.ends_with("_fill"),
            "{cell}"
        );
        assert!(names.contains(cell));
    }
    assert_eq!(placed_fill(&library, "p", "blk", (100_000, 0)), cells[1]);
    for structure in &library.structures {
        let fills: Vec<&str> = (structure.elements.iter())
            .filter_map(|e| match &e.kind {
                gds::ElementKind::Reference(r) if r.structure.ends_with("_fill") => {
                    Some(r.structure.as_str())
                }
                _ => None,
            })
            .collect();
        match structure.name.as_str() {
            "p" => assert_eq!(fills, ["p_fill"]),
            "p_fill" => assert_eq!(fills, cells),
            _ => assert!(fills.is_empty(), "{}: {fills:?}", structure.name),
        }
    }
}

#[test]
fn a_wire_over_a_block_takes_its_squares_on_its_metal_and_beside_it() {
    // A parent's m3 wire over a block, as the buffer's tracks run over its
    // inverters: the placement's fill cell holds the block's own squares
    // less those that the wire takes on m3 and on the metals beside it, m2
    // and m4, and the block's own marks, m3's among them.
    let pdk = descriptor();
    let blk = block(&pdk, "blk", NESTED);
    let parent = Drawn {
        name: "p".to_string(),
        rects: vec![across(&pdk, "m3", (-40.0, 30.0, 40.0, 31.0))],
        placed: vec![("blk".to_string(), 0, 0)],
        polygons: Vec::new(),
    };
    let (alone, _) = fill_testing::filled_with(
        std::slice::from_ref(&blk),
        "blk",
        &plans(&[("blk", Plan::default())]),
    )
    .expect("blk filled");
    let (library, removed) = fill_testing::filled_with(
        &[parent, blk],
        "p",
        &plans(&[("blk", Plan::default()), ("p", Plan::default())]),
    )
    .expect("filled");
    let fill_cell = &removed.placements[0].fill_cell;
    assert_ne!(fill_cell, "blk_fill");
    let own = fill_of(&pdk, &alone, "blk_fill");
    let placed = fill_of(&pdk, &library, fill_cell);
    assert!(!on_layer(&pdk, &own, "m3").is_empty());
    assert!(placed.is_subset(&own));
    // The marks, but those stripped off every fill cell but the top's,
    // which the block's own layout, of which it is the top, keeps.
    let marks = |structure: &gds::Structure| -> BTreeSet<(u16, u16)> {
        let squares: BTreeSet<(u16, u16)> = (pdk.verification.fill.layers.iter())
            .map(|f| (f.gds.layer as u16, f.gds.datatype as u16))
            .chain(
                (pdk.verification.fill.marks.iter())
                    .filter(|m| m.stripped)
                    .map(|m| (m.gds.layer as u16, m.gds.datatype as u16)),
            )
            .collect();
        (polygons(structure).iter())
            .map(|r| (r.layer, r.datatype))
            .filter(|on| !squares.contains(on))
            .collect()
    };
    assert_eq!(
        marks(fill_testing::cell(&library, fill_cell)),
        marks(holder(&alone, "blk"))
    );
    let lost: BTreeMap<&str, u64> = (removed.placements[0].removed.iter())
        .map(|count| (count.layer.as_str(), count.polygons))
        .collect();
    for layer in ["m2", "m3", "m4"] {
        assert!(lost.get(layer).is_some_and(|&n| n > 0), "{layer}: {lost:?}");
    }
}

#[test]
fn a_parents_rectilinear_shape_gives_the_fill_that_it_gives_as_one_polygon() {
    // A parent's U of m3 over a block, one polygon, which the fill gives the
    // generator as the strips of its region: the placement's fill is the
    // block's own less what the generator leaves out of it with the U itself
    // drawn in the block, as one polygon, as the generator merges what
    // touches on a layer; and the U takes some squares.
    let pdk = descriptor();
    let blk = block(&pdk, "blk", NESTED);
    let u = [
        (-20.0, 10.0),
        (20.0, 10.0),
        (20.0, 50.0),
        (10.0, 50.0),
        (10.0, 20.0),
        (-10.0, 20.0),
        (-10.0, 50.0),
        (-20.0, 50.0),
    ]
    .map(|(x, y)| (nm(x), nm(y)));
    let m3 = fill_testing::gds_layer(&pdk, "m3");
    let parent = Drawn {
        name: "p".to_string(),
        polygons: vec![(m3, u.to_vec())],
        placed: vec![("blk".to_string(), 0, 0)],
        ..Drawn::default()
    };
    let (alone, _) = fill_testing::filled_with(
        std::slice::from_ref(&blk),
        "blk",
        &plans(&[("blk", Plan::default())]),
    )
    .expect("blk filled");
    let own = fill_of(&pdk, &alone, "blk_fill");
    let (library, removed) = fill_testing::filled_with(
        &[parent, blk.clone()],
        "p",
        &plans(&[("blk", Plan::default()), ("p", Plan::default())]),
    )
    .expect("filled");
    let placed = fill_of(&pdk, &library, &removed.placements[0].fill_cell);
    let mut drawn_in = blk;
    drawn_in.polygons.push((m3, u.to_vec()));
    let with_u = fill_of(
        &pdk,
        &fill_testing::filled(&[drawn_in], "blk", &plans(&[("blk", Plan::default())]))
            .expect("filled"),
        "blk_fill",
    );
    let expected: BTreeSet<Key> = own.intersection(&with_u).copied().collect();
    assert_eq!(placed, expected);
    assert!(placed.len() < own.len(), "the U takes no square");
}

#[test]
fn a_mirrored_blocks_frame_stays_under_a_placers_imaged_arm() {
    // The review's specimen: a mirrored block 400 um left of its axis and
    // 100 right, under a parent's m3 bar across the axis and an arm left of
    // it, joined to the bar or 1 um apart. Joined, the part is imaged whole,
    // the arm's image reaching 300 um right of the axis, past what the
    // block's own run fills; the pruning run keeps that run's frame, so
    // gf180mcuD's scripts, which fill to the frame, give the block's own
    // dummy diffusion, and the layout is filled, not refused.
    let pdk = descriptor();
    let plan = Plan {
        mirrored: true,
        ..Plan::default()
    };
    for gap in [1.0, 0.0] {
        let blk = block(&pdk, "blk", (-400.0, 0.0, 100.0, 100.0));
        let m3 = fill_testing::gds_layer(&pdk, "m3");
        let parent = Drawn {
            name: "p".to_string(),
            rects: vec![
                rect(m3, nm_box((-0.5, 50.0, 1.0, 52.0))),
                rect(m3, nm_box((-300.0, 50.0, -0.5 - gap, 52.0))),
            ],
            placed: vec![("blk".to_string(), 0, 0)],
            ..Drawn::default()
        };
        let (_, removed) = fill_testing::filled_with(
            &[parent, blk],
            "p",
            &plans(&[("blk", plan.clone()), ("p", Plan::default())]),
        )
        .unwrap_or_else(|words| panic!("gap {gap}: refused: {words}"));
        let lost: BTreeMap<&str, u64> = (removed.placements[0].removed.iter())
            .map(|count| (count.layer.as_str(), count.polygons))
            .collect();
        assert!(lost.contains_key("m3"), "gap {gap}: {lost:?}");
        assert!(!lost.contains_key("diff") && !lost.contains_key("poly"));
    }
}

#[test]
fn a_boundary_traced_twice_is_metal_that_the_fill_gives_way_to() {
    // A parent's m3 rectangle over a block, its boundary traced twice, as
    // KLayout and Magic read it: solid metal, so no square of m3 of the
    // placement stands on it, and some gave way.
    let pdk = descriptor();
    let blk = block(&pdk, "blk", NESTED);
    let once =
        [(-30.0, 25.0), (30.0, 25.0), (30.0, 31.0), (-30.0, 31.0)].map(|(x, y)| (nm(x), nm(y)));
    let twice: Vec<(i64, i64)> = once.iter().chain(&once).copied().collect();
    let m3 = fill_testing::gds_layer(&pdk, "m3");
    let parent = Drawn {
        name: "p".to_string(),
        polygons: vec![(m3, twice)],
        placed: vec![("blk".to_string(), 0, 0)],
        ..Drawn::default()
    };
    let (library, removed) = fill_testing::filled_with(
        &[parent, blk],
        "p",
        &plans(&[("blk", Plan::default()), ("p", Plan::default())]),
    )
    .expect("filled");
    let placed = fill_of(&pdk, &library, &removed.placements[0].fill_cell);
    let (x0, y0, x1, y1) = nm_box((-30.0, 25.0, 30.0, 31.0));
    let over: Vec<Key> = (on_layer(&pdk, &placed, "m3").into_iter())
        .filter(|(_, _, (sx0, sy0, sx1, sy1))| *sx0 < x1 && x0 < *sx1 && *sy0 < y1 && y0 < *sy1)
        .collect();
    assert_eq!(over, []);
    let lost: BTreeMap<&str, u64> = (removed.placements[0].removed.iter())
        .map(|count| (count.layer.as_str(), count.polygons))
        .collect();
    assert!(lost.get("m3").is_some_and(|&n| n > 0), "{lost:?}");
}

#[test]
fn a_boundary_wound_both_ways_cancels_no_other_shapes_metal() {
    // A parent's m3 boundary of two squares wound against each other, joined
    // by a bridge traced there and back, and a square of its own over the
    // one wound clockwise, either way round: both squares are metal, as
    // KLayout and Magic read them, so no square of m3 of the placement
    // stands on either, and some gave way.
    let pdk = descriptor();
    let m3 = fill_testing::gds_layer(&pdk, "m3");
    // In units of 1.5 um, from (-10, 25) um.
    let at = |(x, y): (i64, i64)| (-10_000 + 1500 * x, 25_000 + 1500 * y);
    let lobes = [
        (4, 0),
        (4, 4),
        (0, 4),
        (0, 0),
        (4, 0),
        (8, 0),
        (8, 4),
        (12, 4),
        (12, 0),
        (8, 0),
    ]
    .map(at);
    let right = [(8, 0), (12, 0), (12, 4), (8, 4)].map(at);
    for reversed in [false, true] {
        let mut boundary = lobes.to_vec();
        if reversed {
            boundary.reverse();
        }
        let parent = Drawn {
            name: "p".to_string(),
            polygons: vec![(m3, boundary), (m3, right.to_vec())],
            placed: vec![("blk".to_string(), 0, 0)],
            ..Drawn::default()
        };
        let (library, removed) = fill_testing::filled_with(
            &[parent, block(&pdk, "blk", NESTED)],
            "p",
            &plans(&[("blk", Plan::default()), ("p", Plan::default())]),
        )
        .expect("filled");
        let placed = fill_of(&pdk, &library, &removed.placements[0].fill_cell);
        for (x0, y0, x1, y1) in [at((0, 0)), at((8, 0))].map(|(x, y)| (x, y, x + 6000, y + 6000)) {
            let over: Vec<Key> = (on_layer(&pdk, &placed, "m3").into_iter())
                .filter(|(_, _, (sx0, sy0, sx1, sy1))| {
                    *sx0 < x1 && x0 < *sx1 && *sy0 < y1 && y0 < *sy1
                })
                .collect();
            assert_eq!(over, [], "reversed {reversed}, the square at ({x0}, {y0})");
        }
        let lost: BTreeMap<&str, u64> = (removed.placements[0].removed.iter())
            .map(|count| (count.layer.as_str(), count.polygons))
            .collect();
        assert!(lost.get("m3").is_some_and(|&n| n > 0), "{lost:?}");
    }
}

#[test]
fn counting_failure_does_not_block_the_filled_gds() {
    // 1) Exiting-1 comparison generator: degrades cleanly and deterministically
    //    (printing tool diagnostics to stderr before cleanup).
    // 2) Exiting-0 generator writing no output GDS: degrades cleanly.
    // 3) Output behind an unsearchable directory (`try_exists` EACCES): fatal.
    // 4) Generator ended by a signal (SIGTERM): fatal.
    // 5) Missing generator binary: fatal.
    // 6) Workdir removal error after a degraded run: reported on stderr
    //    without changing exit status 0.
    // 7) Unflagged layout: runs no generator even when tools are missing.
    // In every case `fill_program` still writes the valid filled GDS.
    let pdk = descriptor();
    let is_klayout = matches!(
        fill_config().generator,
        Some(config_rust_proto::ledare::toolbox::fill::fill_config::Generator::Klayout(_))
    );
    let expected_reason = if is_klayout {
        "KLayout exited unsuccessfully"
    } else {
        "Magic exited unsuccessfully"
    };
    let expected_absent_reason = if is_klayout {
        "KLayout wrote no output GDS"
    } else {
        "Magic wrote no output GDS"
    };
    let mut flagged = BTreeMap::new();
    flagged.insert(
        "blk".to_string(),
        Plan {
            mirrored: true,
            across_middle: true,
        },
    );

    // 1) Exiting-1 comparison generator: degrades cleanly and deterministically
    //    across repeated runs.
    let (library_1, _, mirrored_1) = filled_and_counted(
        &[block(&pdk, "blk", BOX)],
        "blk",
        &flagged,
        CountTools::ExitingFail,
    )
    .expect("fill_program still writes the GDS when comparison generator fails");
    let found = squares(&pdk, &polygons(holder(&library_1, "blk")));
    assert!(!found.is_empty());
    let first = mirrored_1.expect("counting action degrades cleanly on exiting-1 generator");
    assert!(first.record.across_middle);
    assert_eq!(first.record.comparison_error, expected_reason);
    assert!(
        first.stderr.contains("injected generator failure"),
        "generator log must be printed to stderr before cleanup: {:?}",
        first.stderr
    );
    let recorded_total: u64 = first.record.layers.iter().map(|l| l.across_middle).sum();
    assert_eq!(recorded_total, found.len() as u64);
    assert!(first.record.layers.iter().all(|l| l.across_axis == 0));

    let (_, _, mirrored_2) = filled_and_counted(
        &[block(&pdk, "blk", BOX)],
        "blk",
        &flagged,
        CountTools::ExitingFail,
    )
    .expect("second fill_program run writes the GDS");
    let second = mirrored_2.expect("second counting run degrades cleanly");
    assert_eq!(
        first.raw, second.raw,
        "degraded FillMirrored bytes must be deterministic across repeated runs"
    );

    // 2) Generator exiting 0 without writing output GDS: degrades cleanly.
    let (_, _, mirrored_absent) = filled_and_counted(
        &[block(&pdk, "blk", BOX)],
        "blk",
        &flagged,
        CountTools::AbsentOutput,
    )
    .expect("fill_program still writes the GDS when comparison writes nothing");
    let absent = mirrored_absent.expect("genuinely absent output degrades cleanly");
    assert!(absent.record.across_middle);
    assert_eq!(absent.record.comparison_error, expected_absent_reason);
    assert_eq!(
        absent
            .record
            .layers
            .iter()
            .map(|l| l.across_middle)
            .sum::<u64>(),
        found.len() as u64
    );

    // 3) Output behind a directory without search permission: `try_exists`
    //    returns an error and stays fatal (not downgraded as absent output).
    let (library_unreadable, _, mirrored_unreadable) = filled_and_counted(
        &[block(&pdk, "blk", BOX)],
        "blk",
        &flagged,
        CountTools::UnreadableOutput,
    )
    .expect("fill_program still writes the GDS");
    assert!(!squares(&pdk, &polygons(holder(&library_unreadable, "blk"))).is_empty());
    let unreadable_err =
        mirrored_unreadable.expect_err("unreadable output lookup must remain a fatal error");
    assert!(
        unreadable_err.contains("filled.gds"),
        "expected filled.gds lookup error, got: {unreadable_err:?}"
    );

    // 4) Generator terminated by a signal (SIGTERM): stays fatal so externally
    //    interrupted comparisons cannot be cached as degraded.
    let (library_sig, _, mirrored_sig) = filled_and_counted(
        &[block(&pdk, "blk", BOX)],
        "blk",
        &flagged,
        CountTools::Signalled,
    )
    .expect("fill_program still writes the GDS");
    assert!(!squares(&pdk, &polygons(holder(&library_sig, "blk"))).is_empty());
    let sig_err = mirrored_sig.expect_err("signalled generator must remain a fatal error");
    assert!(
        sig_err.contains("failed; see "),
        "expected tool failure diagnostic on signal, got: {sig_err:?}"
    );

    // 5) Missing generator binary: stays fatal in `fill_mirrored_program`
    //    (not downgraded), while `fill_program` still writes the GDS.
    let (library_missing, _, mirrored_missing) = filled_and_counted(
        &[block(&pdk, "blk", BOX)],
        "blk",
        &flagged,
        CountTools::Missing,
    )
    .expect("fill_program still writes the GDS when counting tools are missing");
    assert!(!squares(&pdk, &polygons(holder(&library_missing, "blk"))).is_empty());
    let missing_err =
        mirrored_missing.expect_err("missing generator binary must remain a fatal error");
    assert!(
        missing_err.contains("no-such-"),
        "expected missing tool diagnostic, got: {missing_err:?}"
    );

    // 6) Cleanup failure after a degraded run is reported on stderr without
    //    changing the 0 exit status or the deterministic record, even when
    //    stderr is connected to a broken pipe.
    let (_, _, mirrored_cleanup) = filled_and_counted(
        &[block(&pdk, "blk", BOX)],
        "blk",
        &flagged,
        CountTools::ExitingFailUnremovable,
    )
    .expect("fill_program still writes the GDS");
    let cleanup = mirrored_cleanup.expect("cleanup failure must not change degraded exit status");
    assert_eq!(cleanup.raw, first.raw);
    assert!(
        cleanup.stderr.contains("failed to remove "),
        "expected cleanup failure diagnostic on stderr, got: {:?}",
        cleanup.stderr
    );
    let (_, _, mirrored_epipe) = filled_and_counted(
        &[block(&pdk, "blk", BOX)],
        "blk",
        &flagged,
        CountTools::ExitingFailUnremovableBrokenPipe,
    )
    .expect("fill_program still writes the GDS");
    let epipe = mirrored_epipe.expect("broken stderr pipe must not change degraded exit status");
    assert_eq!(epipe.raw, first.raw);

    // 7) Unflagged layout: counting action runs no generator even when tools
    //    are missing.
    let mut unflagged = BTreeMap::new();
    unflagged.insert(
        "blk".to_string(),
        Plan {
            mirrored: true,
            across_middle: false,
        },
    );
    let (library_unflagged, _, mirrored_unflagged) = filled_and_counted(
        &[block(&pdk, "blk", BOX)],
        "blk",
        &unflagged,
        CountTools::Missing,
    )
    .expect("fill_program writes the GDS");
    assert!(!squares(&pdk, &polygons(holder(&library_unflagged, "blk"))).is_empty());
    let output = mirrored_unflagged.expect("unflagged count runs no generator");
    assert!(
        !output.record.across_middle
            && output.record.layers.is_empty()
            && output.record.comparison_error.is_empty()
    );
}

#[test]
fn flagged_parent_counts_only_its_own_fill_not_its_children() {
    // A flagged parent whose placed children keep their own fill:
    // 1) when the parent has room for its own fill, `FillMirrored` records
    //    only the parent's own squares (against the parent's axis-only run),
    //    excluding the children's squares;
    // 2) when the parent has no room for own fill while its placed child keeps
    //    many squares, `FillMirrored` records 0 own squares (empty `layers`),
    //    not the child's;
    // 3) when only a placed child is flagged and the parent is unflagged, the
    //    parent's `FillMirrored` is empty (`across_middle == false`).
    let pdk = descriptor();
    let spec = &pdk.verification.fill;
    let blk = block(&pdk, "blk", BOX);

    // Case 1: flagged parent with two placed children and room of its own.
    let top_with_room = Drawn {
        name: "top".to_string(),
        rects: vec![rect(layer(&pdk, "m3"), nm_box((-90.0, -40.0, 90.0, -39.0)))],
        placed: vec![
            ("blk".to_string(), -45000, 0),
            ("blk".to_string(), 45000, 0),
        ],
        polygons: Vec::new(),
    };
    let both_mid = plans(&[
        ("blk", Plan::default()),
        (
            "top",
            Plan {
                mirrored: true,
                across_middle: true,
            },
        ),
    ]);
    let both_axis = plans(&[
        ("blk", Plan::default()),
        (
            "top",
            Plan {
                mirrored: true,
                across_middle: false,
            },
        ),
    ]);
    let (mid_lib, _, mid_record) =
        filled_all(&[top_with_room.clone(), blk.clone()], "top", &both_mid)
            .expect("flagged parent filled");
    let (axis_lib, _, axis_record) =
        filled_all(&[top_with_room, blk.clone()], "top", &both_axis).expect("axis parent filled");
    assert!(mid_record.across_middle);
    assert!(!axis_record.across_middle && axis_record.layers.is_empty());
    let child_own = squares(&pdk, &polygons(holder(&mid_lib, "blk")));
    assert!(!child_own.is_empty(), "children keep their fill");
    let top_mid_own = squares(&pdk, &polygons(holder(&mid_lib, "top")));
    let top_axis_own = squares(&pdk, &polygons(holder(&axis_lib, "top")));
    assert!(!top_mid_own.is_empty(), "parent has own fill too");
    let expected: Vec<(&str, u64, u64)> = spec
        .layers
        .iter()
        .filter_map(|f| {
            let on = (f.gds.layer as u16, f.gds.datatype as u16);
            let m = top_mid_own
                .iter()
                .filter(|&&(l, d, _)| (l, d) == on)
                .count() as u64;
            let a = top_axis_own
                .iter()
                .filter(|&&(l, d, _)| (l, d) == on)
                .count() as u64;
            (m > 0 || a > 0).then_some((f.layer.as_str(), m, a))
        })
        .collect();
    let recorded: Vec<(&str, u64, u64)> = mid_record
        .layers
        .iter()
        .map(|l| (l.layer.as_str(), l.across_middle, l.across_axis))
        .collect();
    assert_eq!(recorded, expected);

    // Case 2: flagged parent tightly wrapping one child — 0 own squares while
    // the placed child keeps its fill.
    let tight_top = Drawn {
        name: "top".to_string(),
        rects: Vec::new(),
        placed: vec![("blk".to_string(), 0, 0)],
        polygons: Vec::new(),
    };
    let (tight_lib, _, tight_record) =
        filled_all(&[tight_top.clone(), blk.clone()], "top", &both_mid)
            .expect("tight flagged parent filled");
    assert!(
        !squares(&pdk, &polygons(holder(&tight_lib, "blk"))).is_empty(),
        "placed child keeps its fill"
    );
    assert!(
        squares(&pdk, &polygons(holder(&tight_lib, "top"))).is_empty(),
        "tight parent has no own fill"
    );
    assert!(tight_record.across_middle);
    assert!(
        tight_record.layers.is_empty(),
        "tight parent counts 0 own squares, not its child's: {:?}",
        tight_record.layers
    );

    // Case 3: unflagged parent placing a flagged child has no mirrored record.
    let child_only_flagged = plans(&[
        (
            "blk",
            Plan {
                mirrored: true,
                across_middle: true,
            },
        ),
        ("top", Plan::default()),
    ]);
    let (_, _, parent_unflagged) =
        filled_all(&[tight_top, blk], "top", &child_only_flagged).expect("child-only flagged");
    assert!(!parent_unflagged.across_middle && parent_unflagged.layers.is_empty());
}

/// The strips' fixtures' box, in µm: 160 wide and 60 tall, cut into four
/// strips (`the_strips`).
const STRIPS_BOX: (f64, f64, f64, f64) = (-60.0, 0.0, 100.0, 60.0);

/// The strips of the strips' fixtures, in nm, left to right: a's, mirrored
/// left to right about its middle; b's, left to right about x = 30 um and,
/// where `twice_b` gives it, top to bottom about y = `twice_b` / 2, its bands
/// reaching its left edge and the box's bottom; d's, 1 um wide, narrower than
/// a square, about its middle; and c's, mirrored neither way.
fn the_strips(twice_b: Option<i64>) -> Strips {
    BTreeMap::from([(
        "blk".to_string(),
        vec![
            strip("a", -60_000, 0, Some(-30_000), None),
            strip("b", 0, 70_000, Some(30_000), twice_b),
            strip("d", 70_000, 71_000, Some(70_500), None),
            strip("c", 71_000, 100_000, None, None),
        ],
    )])
}

/// The seams between the strips' fixtures' strips, in nm.
const SEAMS: [i64; 3] = [0, 70_000, 71_000];

/// A strip's mirrored part, of the strips' fixtures with b's strip mirrored
/// top to bottom about y = 20 um: its rectangle in nm, and its lines, each
/// twice its coordinate, where it is mirrored about them.
struct Part {
    rect: Box4,
    x: Option<i64>,
    y: Option<i64>,
}

/// The mirrored parts of the strips' fixtures: a's band; b's inside both
/// bands, beyond its band top to bottom, and beyond its band left to right;
/// and d's band.
fn parts_of_the_strips() -> [Part; 5] {
    [
        Part {
            rect: (-60_000, 0, 0, 60_000),
            x: Some(-60_000),
            y: None,
        },
        Part {
            rect: (0, 0, 60_000, 40_000),
            x: Some(60_000),
            y: Some(40_000),
        },
        Part {
            rect: (0, 40_000, 60_000, 60_000),
            x: Some(60_000),
            y: None,
        },
        Part {
            rect: (60_000, 0, 70_000, 40_000),
            x: None,
            y: Some(40_000),
        },
        Part {
            rect: (70_000, 0, 71_000, 60_000),
            x: Some(141_000),
            y: None,
        },
    ]
}

/// `key` flipped left to right about x = `x` / 2 where given, and top to
/// bottom about y = `y` / 2 where given.
fn flipped_about(key: Key, x: Option<i64>, y: Option<i64>) -> Key {
    let (layer, datatype, (mut x0, mut y0, mut x1, mut y1)) = key;
    if let Some(x) = x {
        (x0, x1) = (x - x1, x - x0);
    }
    if let Some(y) = y {
        (y0, y1) = (y - y1, y - y0);
    }
    (layer, datatype, (x0, y0, x1, y1))
}

/// Whether `key`'s square stands wholly inside `rect`.
fn within(key: &Key, rect: Box4) -> bool {
    let (_, _, (x0, y0, x1, y1)) = *key;
    rect.0 <= x0 && x1 <= rect.2 && rect.1 <= y0 && y1 <= rect.3
}

/// Of each strip's mirrored part, the squares of `found` that it holds,
/// each part's its own image about its lines; and each square inside the
/// box's ring, inside its strip, half the generator's space from each seam,
/// and none in d's strip, narrower than a square.
fn check_strips(pdk: &Pdk, found: &BTreeSet<Key>, parts: &[Part]) -> Vec<BTreeSet<Key>> {
    let by_layer: HashMap<(u16, u16), (i64, i64)> = (pdk.verification.fill.layers.iter())
        .map(|f| {
            (
                (f.gds.layer as u16, f.gds.datatype as u16),
                (f.edge_nm, (f.space_nm + 1).div_euclid(2)),
            )
        })
        .collect();
    let (bx0, by0, bx1, by1) = nm_box(STRIPS_BOX);
    let strips = &the_strips(None)["blk"];
    for key in found {
        let &(layer, datatype, (x0, y0, x1, y1)) = key;
        let (edge, gap) = by_layer[&(layer, datatype)];
        assert!(
            bx0 + edge <= x0 && x1 <= bx1 - edge && by0 + edge <= y0 && y1 <= by1 - edge,
            "{key:?} stands within the box's ring"
        );
        assert!(
            strips.iter().any(|s| s.x0 <= x0 && x1 <= s.x1),
            "{key:?} stands in no strip"
        );
        for seam in SEAMS {
            assert!(
                x1 <= seam - gap || seam + gap <= x0,
                "{key:?} stands within {gap} nm of the seam at {seam} nm"
            );
        }
    }
    (parts.iter())
        .map(|part| {
            let held: BTreeSet<Key> = found
                .iter()
                .filter(|k| within(k, part.rect))
                .copied()
                .collect();
            for (x, y) in [(part.x, None), (None, part.y)] {
                if x.is_none() && y.is_none() {
                    continue;
                }
                let imaged: BTreeSet<Key> = held.iter().map(|&k| flipped_about(k, x, y)).collect();
                assert_eq!(
                    imaged, held,
                    "the squares in {:?} aren't their own image about {x:?}, {y:?}",
                    part.rect
                );
            }
            held
        })
        .collect()
}

/// The strips' fixture: the block in STRIPS_BOX, an m1 wire across the seam
/// at x = 0, and, of the boundary's layer of each fill layer that keeps from
/// one on either side, a rectangle across that seam too.
fn strips_block(pdk: &Pdk) -> (Drawn, Box4) {
    let mut blk = block(pdk, "blk", STRIPS_BOX);
    blk.rects
        .push(rect(layer(pdk, "m1"), nm_box((-5.0, 50.0, 5.0, 51.0))));
    let well = nm_box((-10.0, 25.0, 10.0, 45.0));
    let mut on: BTreeSet<(u16, u16)> = BTreeSet::new();
    for f in &pdk.verification.fill.layers {
        for b in &f.boundaries {
            on.insert((b.gds.layer as u16, b.gds.datatype as u16));
        }
    }
    blk.rects.extend(on.into_iter().map(|on| rect(on, well)));
    (blk, well)
}

/// How many of `found` stand on each fill layer, by the layer that it fills,
/// in the descriptor's order.
fn counts(pdk: &Pdk, found: &BTreeSet<Key>) -> Vec<(String, u64)> {
    (pdk.verification.fill.layers.iter())
        .map(|f| {
            let on = (f.gds.layer as u16, f.gds.datatype as u16);
            let n = found.iter().filter(|&&(l, d, _)| (l, d) == on).count() as u64;
            (f.layer.clone(), n)
        })
        .collect()
}

#[test]
fn strips_each_mirrored_about_their_own_lines_and_counted_against_none_top_to_bottom() {
    // A layout of several frames: a's strip mirrored left to right about its
    // middle, b's both ways about lines off its middle, so that its bands are
    // unequal, d's narrower than a square, and c's neither way; an m1 wire
    // and a boundary's rectangle cross the seam between a's and b's.
    let pdk = descriptor();
    let spec = &pdk.verification.fill;
    let (blk, well) = strips_block(&pdk);
    let plan = Plan {
        mirrored: true,
        ..Plan::default()
    };
    let planned = plans(&[("blk", plan)]);
    let (library, _, record) = fill_testing::filled_all_with_strips(
        std::slice::from_ref(&blk),
        "blk",
        &planned,
        &the_strips(Some(40_000)),
    )
    .expect("filled");
    let found = squares(&pdk, &polygons(holder(&library, "blk")));
    let held = check_strips(&pdk, &found, &parts_of_the_strips());
    // Squares in a's band, in each of b's three parts, none in d's, and the
    // generator's own in c's strip.
    for (k, part) in held.iter().enumerate() {
        assert_eq!(part.is_empty(), k == 4, "part {k}: {} squares", part.len());
    }
    assert!(
        found.iter().any(|k| k.2.0 >= 71_000),
        "no square in c's strip"
    );
    // None on the wire across the seam, and so, as each part is its own
    // image, none on its images.
    let wire = nm_box((-5.0, 50.0, 5.0, 51.0));
    let m1: BTreeSet<(u16, u16)> = (spec.layers.iter())
        .filter(|f| f.layer == "m1")
        .map(|f| (f.gds.layer as u16, f.gds.datatype as u16))
        .collect();
    for &(l, d, (x0, y0, x1, y1)) in &found {
        assert!(
            !(m1.contains(&(l, d)) && x0 < wire.2 && wire.0 < x1 && y0 < wire.3 && wire.1 < y1),
            "a square at ({x0}, {y0}) stands on the wire"
        );
    }
    // None nearer the boundary across the seam than the fill keeps, on
    // either side of it.
    for f in &spec.layers {
        let on = (f.gds.layer as u16, f.gds.datatype as u16);
        for boundary in &f.boundaries {
            for &(l, d, corners) in &found {
                if (l, d) != on {
                    continue;
                }
                let (gap, inside) = to_boundary(corners, well);
                let keeps = if inside {
                    boundary.inside_nm
                } else {
                    boundary.outside_nm
                };
                assert!(
                    gap >= keeps,
                    "{}: a square at {corners:?} stands {gap} nm from {}",
                    f.layer,
                    boundary.name
                );
            }
        }
    }
    // The count: the top cell's own squares as drawn, against a complete
    // fill with b's mirror top to bottom dropped, its mirrors left to right
    // kept, by layer; b's frame named.
    let (dropped, _) = fill_testing::filled_with_strips(
        std::slice::from_ref(&blk),
        "blk",
        &planned,
        &the_strips(None),
    )
    .expect("filled without b's mirror top to bottom");
    let without = squares(&pdk, &polygons(holder(&dropped, "blk")));
    assert!(record.across_middle);
    assert_eq!(record.frames, ["b"]);
    assert!(record.comparison_error.is_empty());
    let as_drawn = counts(&pdk, &found);
    let expected: Vec<(&str, u64, u64)> = (as_drawn.iter())
        .zip(counts(&pdk, &without))
        .filter(|((_, m), (_, a))| *m > 0 || *a > 0)
        .map(|((layer, m), (_, a))| (layer.as_str(), *m, a))
        .collect();
    let recorded: Vec<(&str, u64, u64)> = (record.layers.iter())
        .map(|l| (l.layer.as_str(), l.across_middle, l.across_axis))
        .collect();
    assert_eq!(recorded, expected);
    // Without b's mirror top to bottom, b's band left to right is its own
    // image about its axis over the box's height, and nothing counts.
    let [a, _, _, _, d] = parts_of_the_strips();
    let across = [
        a,
        Part {
            rect: (0, 0, 60_000, 60_000),
            x: Some(60_000),
            y: None,
        },
        d,
    ];
    let held = check_strips(&pdk, &without, &across);
    assert!(!held[0].is_empty() && !held[1].is_empty() && held[2].is_empty());
    let (_, _, none) = fill_testing::filled_all_with_strips(
        std::slice::from_ref(&blk),
        "blk",
        &planned,
        &the_strips(None),
    )
    .expect("filled");
    assert!(!none.across_middle && none.layers.is_empty() && none.frames.is_empty());
}

#[test]
fn a_cell_that_lists_strips_and_asks_for_fill_across_its_middle_row_is_refused() {
    let pdk = descriptor();
    let (blk, _) = strips_block(&pdk);
    let both = Plan {
        mirrored: true,
        across_middle: true,
    };
    let refused = fill_testing::filled_with_strips(
        &[blk],
        "blk",
        &plans(&[("blk", both)]),
        &the_strips(Some(40_000)),
    )
    .expect_err("refused");
    assert!(
        refused.contains(
            "blk asks for its fill to be mirrored across its drawn box's middle row \
             (`Cell.top_to_bottom`, of a layout of one frame) and lists the strips of a layout \
             of several frames (`Cell.strips`)"
        ),
        "{refused}"
    );
}

#[test]
fn a_block_mirrored_strip_by_strip_gives_way_in_pairs_under_its_placers_metal() {
    // p places the strips' block and draws an m3 wire across b's part that
    // is mirrored both ways, left of b's axis and below its axis height, clear
    // of the block's own m2 wire (LOW), under which the block holds no m3: the
    // placement keeps none of the block's squares that its own fill hasn't,
    // the wire takes some on its metal, and each mirrored part's squares stay
    // their own image, so that each square that gives way goes with its three
    // images.
    let pdk = descriptor();
    let (blk, _) = strips_block(&pdk);
    let p = Drawn {
        name: "p".to_string(),
        rects: vec![rect(layer(&pdk, "m3"), nm_box((5.0, 16.0, 25.0, 17.0)))],
        placed: vec![("blk".to_string(), 0, 0)],
        polygons: Vec::new(),
    };
    let strips = the_strips(Some(40_000));
    let mirrored = Plan {
        mirrored: true,
        ..Plan::default()
    };
    let (alone, _) = fill_testing::filled_with_strips(
        std::slice::from_ref(&blk),
        "blk",
        &plans(&[("blk", mirrored.clone())]),
        &strips,
    )
    .expect("blk filled");
    let own = fill_of(&pdk, &alone, "blk_fill");
    let (library, removed) = fill_testing::filled_with_strips(
        &[p, blk],
        "p",
        &plans(&[("blk", mirrored), ("p", Plan::default())]),
        &strips,
    )
    .expect("p filled");
    let [placement] = &removed.placements[..] else {
        panic!("one placement");
    };
    let kept = fill_of(&pdk, &library, &placement.fill_cell);
    assert!(kept.is_subset(&own), "{:?}", kept.difference(&own));
    let lost: BTreeMap<&str, u64> = (placement.removed.iter())
        .map(|count| (count.layer.as_str(), count.polygons))
        .collect();
    assert!(lost.get("m3").is_some_and(|&n| n > 0), "{lost:?}");
    assert!(lost.values().all(|&n| n % 4 == 0), "{lost:?}");
    let held = check_strips(&pdk, &kept, &parts_of_the_strips());
    let whole = check_strips(&pdk, &own, &parts_of_the_strips());
    assert!(held[1].len() < whole[1].len(), "the wire takes b's squares");
}

#[test]
fn adjacent_strips_that_mirror_nothing_hold_no_square_across_a_seam() {
    // The strips' fixtures' box cut into strips 6.65 um wide, none mirrored:
    // the last run fills them all, and no square stands across a seam, as
    // on sky130A, whose fill layers keep no space of the descriptor's, a
    // square once stood across one.
    let pdk = descriptor();
    let (bx0, _, bx1, _) = nm_box(STRIPS_BOX);
    let mut seams = Vec::new();
    let mut strips = Vec::new();
    let mut x0 = bx0;
    while x0 < bx1 {
        let x1 = (x0 + 6650).min(bx1);
        strips.push(strip(&format!("f{}", strips.len()), x0, x1, None, None));
        if x1 < bx1 {
            seams.push(x1);
        }
        x0 = x1;
    }
    let plan = Plan {
        mirrored: true,
        ..Plan::default()
    };
    let (library, _) = fill_testing::filled_with_strips(
        &[block(&pdk, "blk", STRIPS_BOX)],
        "blk",
        &plans(&[("blk", plan)]),
        &BTreeMap::from([("blk".to_string(), strips)]),
    )
    .expect("filled");
    let found = squares(&pdk, &polygons(holder(&library, "blk")));
    assert!(!found.is_empty());
    let across: Vec<&Key> = (found.iter())
        .filter(|(_, _, (x0, _, x1, _))| seams.iter().any(|s| x0 < s && s < x1))
        .collect();
    assert!(across.is_empty(), "squares across a seam: {across:?}");
}

/// A stepped well, of each boundary's layer that a fill layer keeps from on
/// either side, of the points in µm `points`.
fn stepped(pdk: &Pdk, points: &[(f64, f64)]) -> Vec<fill_testing::Drawing> {
    let mut on: BTreeSet<(u16, u16)> = BTreeSet::new();
    for f in &pdk.verification.fill.layers {
        for b in &f.boundaries {
            on.insert((b.gds.layer as u16, b.gds.datatype as u16));
        }
    }
    let points: Vec<(i64, i64)> = points.iter().map(|&(x, y)| (nm(x), nm(y))).collect();
    on.into_iter().map(|on| (on, points.clone())).collect()
}

#[test]
fn a_well_that_no_strips_fill_reaches_is_no_strips_refusal() {
    // a's strip mirrored top to bottom about y = 20 um, b's not: a stepped
    // well across that height 80 um right of a's strip, which neither a's
    // fill nor its images reach, fills; one across the seam between a's and
    // b's is refused, as the fill can't be sure how it images it.
    let pdk = descriptor();
    let strips = BTreeMap::from([(
        "blk".to_string(),
        vec![
            strip("a", -60_000, 0, None, Some(40_000)),
            strip("b", 0, 100_000, None, None),
        ],
    )]);
    let plan = plans(&[(
        "blk",
        Plan {
            mirrored: true,
            ..Plan::default()
        },
    )]);
    let with_well = |points: &[(f64, f64)]| {
        let mut blk = block(&pdk, "blk", STRIPS_BOX);
        blk.polygons.extend(stepped(&pdk, points));
        fill_testing::filled_with_strips(&[blk], "blk", &plan, &strips)
    };
    let far = [
        (80.0, 15.0),
        (95.0, 15.0),
        (95.0, 25.0),
        (88.0, 25.0),
        (88.0, 30.0),
        (80.0, 30.0),
    ];
    with_well(&far).expect("a well that a's fill doesn't reach fills");
    let near = [
        (-5.0, 15.0),
        (5.0, 15.0),
        (5.0, 25.0),
        (2.0, 25.0),
        (2.0, 30.0),
        (-5.0, 30.0),
    ];
    let refused = with_well(&near).expect_err("refused");
    assert!(
        refused
            .contains("which isn't a rectangle, joined to shapes across the frame's axis height")
            && refused.contains("the frame a's strip is mirrored top to bottom about y = 20000 nm"),
        "{refused}"
    );
}

#[test]
fn a_well_whose_image_only_a_flip_that_no_part_takes_would_bring_near_fills() {
    // The review's case: a's strip from -60 to 0 um mirrored left to right
    // about x = -5 um and top to bottom about y = 20 um, b's mirroring
    // nothing; a stepped well across y = 20 um at x = 45 to 50 um, whose
    // image about x = -5 um lands at -60 to -55 um, in a's strip but in its
    // part mirrored top to bottom alone, which never takes that image: it
    // fills. One across the seam beside a's strip is still refused.
    let pdk = descriptor();
    let strips = BTreeMap::from([(
        "blk".to_string(),
        vec![
            strip("a", -60_000, 0, Some(-5_000), Some(40_000)),
            strip("b", 0, 100_000, None, None),
        ],
    )]);
    let plan = plans(&[(
        "blk",
        Plan {
            mirrored: true,
            ..Plan::default()
        },
    )]);
    let with_well = |points: &[(f64, f64)]| {
        let mut blk = block(&pdk, "blk", STRIPS_BOX);
        blk.polygons.extend(stepped(&pdk, points));
        fill_testing::filled_with_strips(&[blk], "blk", &plan, &strips)
    };
    let imaged = [
        (45.0, 15.0),
        (50.0, 15.0),
        (50.0, 25.0),
        (47.5, 25.0),
        (47.5, 30.0),
        (45.0, 30.0),
    ];
    with_well(&imaged).expect("a well that no part's image brings near fills");
    let near = [
        (-5.0, 15.0),
        (5.0, 15.0),
        (5.0, 25.0),
        (2.0, 25.0),
        (2.0, 30.0),
        (-5.0, 30.0),
    ];
    let refused = with_well(&near).expect_err("refused");
    assert!(
        refused
            .contains("which isn't a rectangle, joined to shapes across the frame's axis height")
            && refused.contains("the frame a's strip is mirrored top to bottom about y = 20000 nm"),
        "{refused}"
    );
}

#[test]
fn an_axis_height_off_the_grid_is_refused_and_one_halfway_on_it_fills_on_it() {
    // a's strip mirrored top to bottom about y = 20002.5 um, halfway between
    // two of the grid's points: its fill stands on the grid, its part its own
    // image; about 20000.5 nm, its images would stand off it, and it is
    // refused.
    let pdk = descriptor();
    let grid = pdk.grid_nm;
    assert!(grid > 1);
    let strips = |twice: i64| {
        BTreeMap::from([(
            "blk".to_string(),
            vec![
                strip("a", -60_000, 0, None, Some(twice)),
                strip("b", 0, 100_000, None, None),
            ],
        )])
    };
    let plan = plans(&[(
        "blk",
        Plan {
            mirrored: true,
            ..Plan::default()
        },
    )]);
    let refused = fill_testing::filled_with_strips(
        &[block(&pdk, "blk", STRIPS_BOX)],
        "blk",
        &plan,
        &strips(40_001),
    )
    .expect_err("refused");
    assert!(
        refused.contains(
            "blk's strip of the frame a is mirrored top to bottom about y = 20000.5 nm, neither \
             on the PDK's grid"
        ),
        "{refused}"
    );
    let (library, _) = fill_testing::filled_with_strips(
        &[block(&pdk, "blk", STRIPS_BOX)],
        "blk",
        &plan,
        &strips(40_005),
    )
    .expect("filled");
    let found = squares(&pdk, &polygons(holder(&library, "blk")));
    let off: Vec<&Key> = (found.iter())
        .filter(|(_, _, (x0, y0, x1, y1))| [x0, y0, x1, y1].iter().any(|v| *v % grid != 0))
        .collect();
    assert!(off.is_empty(), "squares off the grid: {off:?}");
    let part = (-60_000, 0, 0, 40_005);
    let held: BTreeSet<Key> = found.iter().filter(|k| within(k, part)).copied().collect();
    assert!(!held.is_empty());
    let imaged: BTreeSet<Key> = (held.iter())
        .map(|&k| flipped_about(k, None, Some(40_005)))
        .collect();
    assert_eq!(imaged, held, "a's part isn't its own image");
}

#[test]
fn a_well_whose_box_alone_spans_a_mirrored_part_fills() {
    // The review's third case: b's strip, from 0 to 20 um, mirrored top to
    // bottom about y = 20 um, between two strips that mirror nothing; a well
    // in a U upside down, its arms 70 um either side of b's strip, across b's
    // axis height's extension, and its cap from 110 um up. The well and its
    // image stand at least 70 um from b's part, though its box spans the
    // part's share: it fills. Its right arm moved 30 um from b's strip is
    // refused.
    let pdk = descriptor();
    let box_um = (-100.0, 0.0, 120.0, 140.0);
    let strips = BTreeMap::from([(
        "blk".to_string(),
        vec![
            strip("a", -100_000, 0, None, None),
            strip("b", 0, 20_000, None, Some(40_000)),
            strip("c", 20_000, 120_000, None, None),
        ],
    )]);
    let plan = plans(&[(
        "blk",
        Plan {
            mirrored: true,
            ..Plan::default()
        },
    )]);
    let with_well = |right: f64| {
        let mut blk = block(&pdk, "blk", box_um);
        blk.polygons.extend(stepped(
            &pdk,
            &[
                (-75.0, 10.0),
                (-70.0, 10.0),
                (-70.0, 110.0),
                (right, 110.0),
                (right, 10.0),
                (right + 5.0, 10.0),
                (right + 5.0, 130.0),
                (-75.0, 130.0),
            ],
        ));
        fill_testing::filled_with_strips(&[blk], "blk", &plan, &strips)
    };
    with_well(90.0).expect("a well whose box alone spans b's part fills");
    let refused = with_well(50.0).expect_err("refused");
    assert!(
        refused
            .contains("which isn't a rectangle, joined to shapes across the frame's axis height")
            && refused.contains("the frame b's strip is mirrored top to bottom about y = 20000 nm"),
        "{refused}"
    );
}
