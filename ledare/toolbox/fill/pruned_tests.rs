// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Tests of pruned.rs's pieces: turns composed and taken back, a polygon
// clipped to a box, the placements of blocks below a top and the metal over
// each at each level, the name of a pruned fill cell, and the refusal of a
// fill that the fill keeps whole; and a block mirrored strip by strip,
// pruned in pairs under its placer's metal, each pruning run in the frame of
// the block's own run, by fill_tests.rs's fake generator.

use super::*;
use crate::gdstk_real;
use gds::{Boundary, Property, Structure};
use pdk_rust_proto::ledare::{FillLayer, GdsLayer};

/// Every turn that Ledare writes.
fn turns() -> Vec<Turn> {
    let mut found = Vec::new();
    for reflected in [false, true] {
        for quarters in 0..4 {
            found.push(Turn {
                reflected,
                quarters,
            });
        }
    }
    found
}

#[test]
fn a_turn_after_another_turns_as_the_two_do_in_turn() {
    let points = [(3, 7), (-5, 2), (0, -9)];
    for outer in turns() {
        for inner in turns() {
            for point in points {
                assert_eq!(
                    outer.after(inner).apply(point),
                    outer.apply(inner.apply(point)),
                    "{outer:?} after {inner:?}"
                );
            }
        }
        for point in points {
            assert_eq!(
                outer.inverse().apply(outer.apply(point)),
                point,
                "{outer:?}"
            );
        }
    }
}

#[test]
fn a_placement_after_another_lands_as_the_two_do_and_is_taken_back() {
    let outer = (
        Turn {
            reflected: true,
            quarters: 1,
        },
        (100, -20),
    );
    let inner = (
        Turn {
            reflected: false,
            quarters: 3,
        },
        (7, 30),
    );
    let place = |(turn, (dx, dy)): Placed, point: (i64, i64)| {
        let (x, y) = turn.apply(point);
        (x + dx, y + dy)
    };
    for point in [(0, 0), (5, 9), (-4, 11)] {
        let both = composed(outer, inner);
        assert_eq!(place(both, point), place(outer, place(inner, point)));
        assert_eq!(place(inverted(both), place(both, point)), point);
    }
}

#[test]
fn a_turn_is_written_as_ledare_writes_one() {
    assert_eq!(Turn::NONE.transform(), None);
    let turned = Turn {
        reflected: true,
        quarters: 3,
    }
    .transform()
    .expect("a transform");
    assert!(turned.reflected());
    assert_eq!(gdstk_real(turned.angle.expect("an angle")), 270.0);
    assert_eq!(turned.magnification, None);
    let reflected = Turn {
        reflected: true,
        quarters: 0,
    }
    .transform()
    .expect("a transform");
    assert_eq!(reflected.angle, None);
    // Read back by the turns that the fill reads.
    for turn in turns() {
        assert_eq!(Turn::of(turn.transform().as_ref(), "t"), Ok(turn));
    }
}

fn boundary_of(layer: u16, (x0, y0, x1, y1): BoxNm) -> Element {
    Element {
        kind: ElementKind::Boundary(Boundary {
            layer,
            datatype: 0,
            points: [(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)]
                .into_iter()
                .map(|(x, y)| Point {
                    x: x as i32,
                    y: y as i32,
                })
                .collect(),
        }),
        flags: None,
        plex: None,
        properties: Vec::new(),
    }
}

fn placing(cell: &str, name: Option<&str>, (x, y): (i32, i32), turn: Turn) -> Element {
    Element {
        kind: ElementKind::Reference(Reference {
            structure: cell.to_string(),
            transform: turn.transform(),
            origin: Point { x, y },
            array: None,
        }),
        flags: None,
        plex: None,
        properties: (name.iter())
            .map(|name| Property {
                attribute: INSTANCE_NAME_PROPERTY,
                value: (*name).to_string(),
            })
            .collect(),
    }
}

fn structure(name: &str, elements: Vec<Element>) -> Structure {
    Structure {
        name: name.to_string(),
        dates: crate::DATES,
        class: None,
        elements,
    }
}

/// A top that places `mid` twice, once turned a quarter, and draws m1, of
/// layer 1, across the first's block; `mid` places the block `b`, 10 by 10
/// um, and draws m2, of layer 2, over half of it, and a shape on another
/// layer.
fn three_levels() -> Library {
    let quarter = Turn {
        reflected: false,
        quarters: 1,
    };
    Library {
        version: 600,
        dates: crate::DATES,
        name: "library".to_string(),
        options: Vec::new(),
        units: crate::units(),
        structures: vec![
            structure(
                "top",
                vec![
                    boundary_of(1, (-5000, 2000, 50_000, 3000)),
                    placing("mid", Some("M1"), (1000, 0), Turn::NONE),
                    placing("mid", Some("M2"), (100_000, 0), quarter),
                ],
            ),
            structure(
                "mid",
                vec![
                    boundary_of(2, (0, 5000, 10_000, 12_000)),
                    boundary_of(9, (0, 0, 10_000, 10_000)),
                    placing("b", None, (0, 0), Turn::NONE),
                ],
            ),
            structure("b", vec![boundary_of(3, (0, 0, 10_000, 10_000))]),
        ],
    }
}

#[test]
fn every_placement_of_a_block_is_found_with_its_way_down() {
    let library = three_levels();
    let blocks = BTreeSet::from(["mid", "b"]);
    let found = ways(&library, "top", &blocks).expect("ways");
    let named: Vec<(String, &str)> = (found.iter())
        .map(|way| (way.words(), way.cell.as_str()))
        .collect();
    // Each placement before those inside it; a step that names no instance
    // by its cell.
    assert_eq!(
        named,
        [
            ("M1".to_string(), "mid"),
            ("M1/b".to_string(), "b"),
            ("M2".to_string(), "mid"),
            ("M2/b".to_string(), "b"),
        ]
    );
    // Written, a step names no array member where its reference is none.
    assert_eq!(
        found[1].path(),
        ["M1", "b"].map(|name| PathStep {
            name: name.to_string(),
            ..Default::default()
        })
    );
    assert_eq!(found[1].placed(), (Turn::NONE, (1000, 0)));
    assert_eq!(
        found[3].placed(),
        (
            Turn {
                reflected: false,
                quarters: 1
            },
            (100_000, 0)
        )
    );
}

#[test]
fn the_metal_over_a_block_is_each_levels_and_those_below_in_its_frame() {
    let library = three_levels();
    let metals = BTreeSet::from([(1, 0), (2, 0)]);
    let drawn = drawn(&library, &metals);
    let found = ways(&library, "top", &BTreeSet::from(["mid", "b"])).expect("ways");
    let box_nm = (0, 0, 10_000, 10_000);
    let rect = |layer, x0, y0, x1, y1| (layer, 0, vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]);
    // Of the first b: the top's m1, moved by the placement, and mid's m2,
    // clipped to the box; the top level sees both, mid's its own alone; the
    // shape on another layer is no metal.
    let m1 = rect(1, 0, 2000, 10_000, 3000);
    let m2 = rect(2, 0, 5000, 10_000, 10_000);
    assert_eq!(
        found[1].over(&drawn, box_nm),
        [vec![m1, m2.clone()], vec![m2.clone()]]
    );
    // The second, turned a quarter at (100, 0) um: the top's m1 stands
    // nowhere over it, mid's m2 as before.
    assert_eq!(found[3].over(&drawn, box_nm), [vec![m2.clone()], vec![m2]]);
}

#[test]
fn a_pruned_fill_cell_is_named_after_its_squares() {
    let square = |x: i64| (34, 4, vec![(x, 0), (x + 10, 0), (x + 10, 10), (x, 10)]);
    let kept = BTreeSet::from([square(0), square(20)]);
    let name = pruned_name("blk_0123456789ab", &kept);
    assert!(name.starts_with("blk_0123456789ab_pruned_"), "{name}");
    assert!(name.ends_with(SUFFIX), "{name}");
    assert_eq!(
        name.len(),
        "blk_0123456789ab_pruned_".len() + 12 + SUFFIX.len()
    );
    assert_eq!(pruned_name("blk_0123456789ab", &kept.clone()), name);
    assert_ne!(
        pruned_name("blk_0123456789ab", &BTreeSet::from([square(0)])),
        name
    );
}

#[test]
fn fill_that_the_fill_keeps_whole_is_refused_where_the_generator_changes_it() {
    let layer = |gds: (i32, i32), name: &str, extracted_as: &str| FillLayer {
        gds: GdsLayer {
            layer: gds.0,
            datatype: gds.1,
            ..Default::default()
        }
        .into(),
        layer: name.to_string(),
        extracted_as: extracted_as.to_string(),
        ..Default::default()
    };
    let spec = Fill {
        layers: vec![layer((22, 4), "diff", ""), layer((34, 4), "m1", "m1")],
        ..Default::default()
    };
    let square = |layer: u16, x: i64| (layer, 4, vec![(x, 0), (x + 5, 0), (x + 5, 5), (x, 5)]);
    let own = BTreeSet::from([square(22, 0), square(34, 0), square(34, 10)]);
    let way = Way {
        steps: vec![Step {
            placer: 0,
            name: "X1".to_string(),
            member: None,
            placed: (Turn::NONE, (0, 0)),
        }],
        cell: "blk".to_string(),
    };
    // The metal fill pruned, the diffusion's the same: kept.
    let fewer = BTreeSet::from([square(22, 0), square(34, 0)]);
    assert_eq!(kept_whole(&spec, "blk", &own, &fewer, &way), Ok(()));
    // The diffusion's other: refused, by the layer.
    let other = BTreeSet::from([square(22, 20), square(34, 0), square(34, 10)]);
    assert_eq!(
        kept_whole(&spec, "blk", &own, &other, &way),
        Err(FillError(
            "blk's diff fill, which the extraction doesn't read as a conductor and which the \
             fill keeps whole, is other where the metal that its placers draw over it at X1 \
             stands in view: the generator leaves out 1 of its squares there and adds 1, and \
             the fill takes no part of such fill"
                .to_string()
        ))
    );
}

/// The keys that a placer's `polygons` on layer 1 give in view of a block
/// whose box is `box_nm`, as `Way::over` gives them.
fn view(polygons: &[Vec<(i64, i64)>], box_nm: BoxNm) -> Vec<Key> {
    let mut below: BTreeMap<(u16, u16), Shapes> = BTreeMap::new();
    for points in polygons {
        below.entry((1, 0)).or_default().add(points, box_nm);
    }
    in_view(&below)
}

fn rectangle(x0: i64, y0: i64, x1: i64, y1: i64) -> Vec<(i64, i64)> {
    vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

#[test]
fn a_rectilinear_shape_in_view_is_its_region_within_the_box_exactly() {
    // An L across the box's right side, a U, and two rectangles that
    // overlap: the rectangles in view cover what the shapes cover within the
    // box, cell by cell, and nothing else.
    let box_nm = (0, 0, 30, 20);
    let shapes = vec![
        vec![(5, 0), (40, 0), (40, 4), (9, 4), (9, 15), (5, 15)],
        vec![
            (12, 8),
            (24, 8),
            (24, 25),
            (20, 25),
            (20, 12),
            (16, 12),
            (16, 25),
            (12, 25),
        ],
        rectangle(-3, 17, 8, 19),
        rectangle(2, 16, 6, 30),
    ];
    let keys = view(&shapes, box_nm);
    // Whether a polygon, each of these simple, covers the unit cell at
    // (x, y), by the even-odd rule at its middle, which for a simple
    // polygon is the nonzero rule.
    let covers = |points: &[(i64, i64)], x: i64, y: i64| {
        let (cx, cy) = (2 * x + 1, 2 * y + 1);
        let mut inside = false;
        for k in 0..points.len() {
            let (a, b) = (points[k], points[(k + 1) % points.len()]);
            if a.0 == b.0 && 2 * a.0 > cx && 2 * a.1.min(b.1) < cy && cy < 2 * a.1.max(b.1) {
                inside = !inside;
            }
        }
        inside
    };
    let mut covered = 0;
    for x in -5..45 {
        for y in -5..35 {
            let held = keys.iter().filter(|(_, _, r)| covers(r, x, y)).count();
            let expected = (0..30).contains(&x)
                && (0..20).contains(&y)
                && shapes.iter().any(|s| covers(s, x, y));
            assert_eq!(held, usize::from(expected), "the cell at ({x}, {y})");
            covered += held;
        }
    }
    let area: i64 = (keys.iter())
        .map(|(_, _, r)| (r[2].0 - r[0].0) * (r[2].1 - r[0].1))
        .sum();
    assert_eq!(area, covered as i64);
    // Each a rectangle, from its lower left, anticlockwise.
    assert!(
        keys.iter()
            .all(|(_, _, r)| r.len() == 4 && r[0].0 < r[1].0 && r[1].1 < r[2].1)
    );
}

#[test]
fn a_region_in_view_is_the_same_however_it_is_drawn() {
    // One L, drawn as one polygon either way round and from either start,
    // as two rectangles that overlap, and as two that abut: the same keys.
    let box_nm = (0, 0, 100, 100);
    let ell = vec![(10, 10), (60, 10), (60, 30), (30, 30), (30, 80), (10, 80)];
    let mut reversed = ell.clone();
    reversed.reverse();
    let mut started = ell.clone();
    started.rotate_left(3);
    let expected = view(&[ell], box_nm);
    assert_eq!(expected.len(), 2, "{expected:?}");
    for drawn in [
        vec![reversed],
        vec![started],
        vec![rectangle(10, 10, 60, 30), rectangle(10, 20, 30, 80)],
        vec![rectangle(10, 10, 30, 80), rectangle(30, 10, 60, 30)],
        vec![rectangle(10, 10, 60, 30), rectangle(10, 30, 30, 80)],
    ] {
        assert_eq!(view(&drawn, box_nm), expected, "{drawn:?}");
    }
}

#[test]
fn a_shape_with_an_edge_aslant_is_its_box_within_the_blocks() {
    // The review's concave quadrilateral, either way round from the same
    // first vertex: its box within the block's, whichever way it turns.
    let box_nm = (5, 6, 10, 12);
    let quadrilateral = vec![(4, 4), (7, 14), (-5, 0), (14, 7)];
    let mut reversed = quadrilateral.clone();
    reversed[1..].reverse();
    let expected = view(&[rectangle(5, 6, 10, 12)], box_nm);
    assert_eq!(view(&[quadrilateral], box_nm), expected);
    assert_eq!(view(&[reversed], box_nm), expected);
    // The review's sheared comb, of 197 vertices and 65 teeth, over a box of
    // 1 nm, whose contour clipped and rounded outward held 260 vertices, past
    // what a boundary holds: one rectangle, the box.
    let mut comb: Vec<(i64, i64)> = vec![(-300, -1)];
    for k in 0..65 {
        comb.extend([(-300 + 3 * k, 0), (301 + 3 * k, 1), (-298 + 3 * k, 0)]);
    }
    comb.push((-106, -1));
    assert_eq!(comb.len(), 197);
    let tiny = (0, 0, 1, 1);
    assert_eq!(view(&[comb], tiny), view(&[rectangle(0, 0, 1, 1)], tiny));
    // The review's 2,000 wires, each starting 5 nm above the one before: a
    // rectangle each in view.
    let wires: Vec<Vec<(i64, i64)>> = (0..2000)
        .map(|i| rectangle(1000 * i, 5 * i, 1000 * i + 400, 40_000))
        .collect();
    assert_eq!(view(&wires, (0, 0, 2_000_000, 40_000)).len(), 2000);
    // A shape whose box only touches the block's gives nothing.
    assert_eq!(
        view(&[vec![(0, 0), (5, 0), (0, 3)]], box_nm),
        Vec::<Key>::new()
    );
}

#[test]
fn a_block_mirrored_strip_by_strip_is_pruned_in_pairs_in_its_own_runs_frames() {
    use crate::tests::{
        by_strips, filled_planned, generated, given_on, runner_box, strips_block, three_strips,
    };
    // p places t, mirrored strip by strip (fill_tests.rs's `three_strips`),
    // and draws an m1 wire across a's axis. With the wire in view the
    // generator leaves out a's square, A; b's and the rest's stay.
    let a = (34, 4, -15_000, 7000, -14_000, 8000);
    let b = (34, 4, 2000, 1000, 3000, 2000);
    let c = (34, 4, 15_000, 3000, 16_000, 4000);
    let drawn = Library {
        version: 600,
        dates: crate::DATES,
        name: "library".to_string(),
        options: Vec::new(),
        units: gds::Units {
            user_units_per_database_unit: gds::Real::from_f64(1e-3).unwrap(),
            metres_per_database_unit: gds::Real::from_f64(1e-9).unwrap(),
        },
        structures: vec![
            structure(
                "p",
                vec![
                    boundary_of(34, (-12_000, 6000, -9000, 6500)),
                    placing("t", Some("X1"), (0, 0), Turn::NONE),
                ],
            ),
            strips_block(),
        ],
    };
    let planned = BTreeMap::from([
        ("t".to_string(), by_strips(three_strips())),
        ("p".to_string(), crate::Plan::default()),
    ]);
    let filled = filled_planned(
        "pruned_strips",
        &drawn,
        &[
            ("0_strip0_left_right", generated(&[a])),
            ("0_strip1_top_bottom", generated(&[b])),
            ("0_rest", generated(&[c])),
            ("0-0_strip1_top_bottom", generated(&[b])),
            ("0-0_rest", generated(&[c])),
        ],
        &planned,
    )
    .expect("filled");
    // A and its image about a's axis leave together; b's square and its
    // image, and the rest's, stay.
    let [placement] = &filled.removed.placements[..] else {
        panic!("one placement");
    };
    assert_eq!(
        (placement.removed.len(), placement.removed[0].polygons),
        (1, 2)
    );
    let library = gds::read(&filled.gds).unwrap();
    let kept = (library.structures.iter())
        .find(|s| s.name == placement.fill_cell)
        .expect("the placement's fill cell");
    let mut squares: Vec<(i32, i32, i32, i32)> = (kept.elements.iter())
        .filter_map(|e| match &e.kind {
            ElementKind::Boundary(b) if (b.layer, b.datatype) == (34, 4) => {
                Some((b.points[0].x, b.points[0].y, b.points[2].x, b.points[2].y))
            }
            _ => None,
        })
        .collect();
    squares.sort_unstable();
    assert_eq!(
        squares,
        [
            (2000, 1000, 3000, 2000),
            (2000, 8000, 3000, 9000),
            (15_000, 3000, 16_000, 4000)
        ]
    );
    // Each pruning run fills the frame of t's own run of its part, whatever
    // squares beside it, so that the lattice doesn't move; the wire stands in
    // view in each, with its image about a's axis in a's.
    for run in ["strip0_left_right", "strip1_top_bottom", "rest"] {
        let own = runner_box("pruned_strips", &format!("0/{run}"));
        assert!(own.is_some(), "{run}");
        assert_eq!(
            runner_box("pruned_strips", &format!("0-0/{run}")),
            own,
            "{run}"
        );
    }
    assert_eq!(
        given_on("pruned_strips", "0-0/strip0_left_right", (34, 0)),
        [(-12_000, 6000, -8000, 6500)]
    );
    assert_eq!(
        given_on("pruned_strips", "0-0/rest", (34, 0)),
        [(-12_000, 6000, -9000, 6500)]
    );
}
