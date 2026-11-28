//! Tests the fill's program (fill.rs, fill_main.rs) on a PDK, with its own
//! generator, run as the layout's fill action runs it (fill_testing.rs): a
//! block's fill stands inside its ring and gets the PDK's marks over its
//! box; a layer that it leaves open gets neither; a mirrored fill is its own
//! image across the axis, and across the middle row too where the drawing is
//! its own image top to bottom; a mirrored fill keeps each boundary that it
//! measures from either side (`FillLayer.boundaries`) where the boundary's
//! image would hide it, and fills as before where the drawing is its own
//! image, in two shapes or one; and a parent's fill keeps out of the blocks
//! that it places, whose stripped marks are gone.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use fill_testing::{Box4, Drawn, Plan, Rect, descriptor, filled, holder, nm, nm_box, polygons};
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

/// The PDK's layer of `name`, as GDS numbers it.
fn layer(pdk: &Pdk, name: &str) -> (u16, u16) {
    let found = (pdk.layout.layers.iter())
        .find(|l| l.name == name)
        .unwrap_or_else(|| panic!("no layer {name}"));
    (found.gds.layer as u16, found.gds.datatype as u16)
}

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
fn open_layers() {
    // A layer left open gets no squares, and its marks none either; the
    // others theirs.
    let pdk = descriptor();
    let spec = &pdk.verification.fill;
    let plan = Plan {
        open: BTreeSet::from(["m3".to_string()]),
        ..Plan::default()
    };
    let holder = filled_alone(block(&pdk, "blk", BOX), plan).expect("filled");
    let m3: Vec<(u16, u16)> = (spec.layers.iter())
        .filter(|f| f.layer == "m3")
        .map(|f| (f.gds.layer as u16, f.gds.datatype as u16))
        .collect();
    assert_eq!(m3.len(), 1, "one fill layer of m3");
    let on: BTreeSet<(u16, u16)> = squares(&pdk, &holder)
        .iter()
        .map(|&(l, d, _)| (l, d))
        .collect();
    assert!(!on.contains(&m3[0]));
    assert!(!on.is_empty());
    let marked: BTreeSet<(u16, u16)> = holder.iter().map(|r| (r.layer, r.datatype)).collect();
    for mark in &spec.marks {
        let gds = (mark.gds.layer as u16, mark.gds.datatype as u16);
        assert_eq!(
            marked.contains(&gds),
            !mark.keeps.iter().any(|k| k == "m3"),
            "mark {}",
            mark.name
        );
    }
}

#[test]
fn mirrored() {
    // The fill is its own image across the axis, and none of it stands on
    // LEFT's image; across the middle row too where the plan says, none of
    // it on LOW's image either.
    let pdk = descriptor();
    let spec = &pdk.verification.fill;
    for across_middle in [false, true] {
        let plan = Plan {
            mirrored: true,
            across_middle,
            ..Plan::default()
        };
        let found = squares(
            &pdk,
            &filled_alone(block(&pdk, "blk", BOX), plan).expect("filled"),
        );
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
    }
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
                ..Plan::default()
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
