// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of `placed_passives::Walk`: its placements and serials, a cell
//! drawn elsewhere counted, left out and listed, each placement where it
//! stands and a path's last, one drawn elsewhere, an overflow refused at a
//! lookup alone, and its traversal, which goes on past an overflow where
//! `Tree::placed` ends; and of `Drawn`: a cell's own strips and plates, a
//! placed block's through a turned and a mirrored placement, at two levels,
//! a block placed twice, a cell drawn elsewhere, and the overflow, of a unit
//! or of a placement that records nothing; and its lookup of the unit that
//! holds a point, against a scan of every unit.

use buffa::{Message, MessageField};
use cell_rust_proto::ledare::{
    Cell as CellMessage, ExternalGds, Geometry, Library, PassiveUnit, Placement, Rect as ProtoRect,
    cell,
};
use cell_tree::{Overflow, Tree};
use geometry::{Rect, Transform};

use super::{Drawn, Holding, Placed, Placement as Walked, Walk};

thread_local! {
    /// How many rectangles or nodes the index has visited of the lookups
    /// on this thread (`Drawn::holding`).
    pub(super) static VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn unit(device: &str, x0: i64, y0: i64, x1: i64, y1: i64) -> PassiveUnit {
    PassiveUnit {
        device: device.to_string(),
        rect: MessageField::some(ProtoRect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn placement(name: &str, cell: &str, x: i64, y: i64, rotation: i32, mirror: bool) -> Placement {
    Placement {
        name: name.to_string(),
        cell: cell.to_string(),
        x,
        y,
        rotation,
        mirror,
        ..Default::default()
    }
}

fn drawn(name: &str, units: Vec<PassiveUnit>, placements: Vec<Placement>) -> CellMessage {
    CellMessage {
        name: name.to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            passives: units,
            placements,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn tree_of(top: &str, cells: Vec<CellMessage>) -> Tree {
    let library = Library {
        top: top.to_string(),
        cells,
        ..Default::default()
    };
    Tree::read(library.encode_to_vec()).expect("valid library")
}

/// Where `tree`'s units stand, of their devices, in the walk's order.
fn passives(tree: &Tree) -> Result<Vec<Placed>, Overflow> {
    Ok((Drawn::of(tree)?.units().iter())
        .map(|unit| unit.placed.clone())
        .collect())
}

fn placed(device: &str, x0: i64, y0: i64, x1: i64, y1: i64) -> Placed {
    Placed {
        device: device.to_string(),
        rect: Rect::new(x0, y0, x1, y1),
    }
}

#[test]
fn a_cells_own_units_stand_as_it_records_them() {
    let tree = tree_of(
        "top",
        vec![drawn(
            "top",
            vec![unit("R1", 0, 0, 350, 5000), unit("C1", 1000, 0, 6000, 5000)],
            Vec::new(),
        )],
    );
    assert_eq!(
        passives(&tree),
        Ok(vec![
            placed("R1", 0, 0, 350, 5000),
            placed("C1", 1000, 0, 6000, 5000),
        ])
    );
}

#[test]
fn a_placed_blocks_units_stand_where_its_placements_put_them() {
    // X1 turned a quarter at (1000, 0); in it, X3 mirrored about x at
    // (0, 100). A unit (0, 0, 10, 20) of the innermost cell stands
    // mirrored, (0, -20, 10, 0), moved, (0, 80, 10, 100), then turned a
    // quarter counterclockwise, (-100, 0, -80, 10), and moved, (900, 0,
    // 920, 10).
    let tree = tree_of(
        "top",
        vec![
            drawn(
                "top",
                vec![unit("R1", 0, 0, 10, 20)],
                vec![placement("X1", "child", 1000, 0, 90, false)],
            ),
            drawn(
                "child",
                vec![unit("C1", 0, 0, 10, 20)],
                vec![placement("X3", "inner", 0, 100, 0, true)],
            ),
            drawn("inner", vec![unit("R2", 0, 0, 10, 20)], Vec::new()),
        ],
    );
    assert_eq!(
        passives(&tree),
        Ok(vec![
            placed("R1", 0, 0, 10, 20),
            placed("X1/C1", 980, 0, 1000, 10),
            placed("X1/X3/R2", 900, 0, 920, 10),
        ])
    );
}

#[test]
fn a_block_placed_twice_gives_its_units_at_each_place() {
    let tree = tree_of(
        "top",
        vec![
            drawn(
                "top",
                Vec::new(),
                vec![
                    placement("X1", "child", 0, 0, 0, false),
                    placement("X2", "child", 500, 0, 180, false),
                ],
            ),
            drawn("child", vec![unit("R1", 0, 0, 10, 20)], Vec::new()),
        ],
    );
    assert_eq!(
        passives(&tree),
        Ok(vec![
            placed("X1/R1", 0, 0, 10, 20),
            placed("X2/R1", 490, -20, 500, 0),
        ])
    );
}

#[test]
fn a_cell_drawn_elsewhere_records_none() {
    let external = CellMessage {
        name: "ext".to_string(),
        body: Some(cell::Body::ExternalGds(Box::new(ExternalGds {
            cell: "ext".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let tree = tree_of(
        "top",
        vec![
            drawn(
                "top",
                vec![unit("C1", 0, 0, 10, 10)],
                vec![placement("X1", "ext", 0, 0, 0, false)],
            ),
            external,
        ],
    );
    assert_eq!(passives(&tree), Ok(vec![placed("C1", 0, 0, 10, 10)]));
}

#[test]
fn a_unit_moved_past_64_bits_is_the_overflow() {
    let tree = tree_of(
        "top",
        vec![
            drawn(
                "top",
                Vec::new(),
                vec![placement("X1", "child", i64::MAX, 0, 0, false)],
            ),
            drawn("child", vec![unit("R1", 0, 0, 10, 20)], Vec::new()),
        ],
    );
    assert_eq!(passives(&tree), Err(Overflow));
}

/// A top cell that records a plate and places X1, whose placement of X2
/// passes 64 bits, X2's own X4 bringing the offset's sum back within them,
/// and then X5, which stands within them; no cell but the top records a
/// unit.
fn overflowing_unrecorded() -> Tree {
    tree_of(
        "top",
        vec![
            drawn(
                "top",
                vec![unit("C1", 0, 0, 10, 10)],
                vec![
                    placement("X1", "mid", i64::MAX, 0, 0, false),
                    placement("X5", "bare", 0, 0, 0, false),
                ],
            ),
            drawn(
                "mid",
                Vec::new(),
                vec![placement("X2", "bare", 10, 0, 0, false)],
            ),
            drawn(
                "bare",
                Vec::new(),
                vec![placement("X4", "leaf", -20, 0, 0, false)],
            ),
            drawn("leaf", Vec::new(), Vec::new()),
        ],
    )
}

const IDENTITY: Transform = Transform {
    x: 0,
    y: 0,
    rotation: 0,
    mirror: false,
};

#[test]
fn a_placement_past_64_bits_refuses_the_drawn_units_though_it_records_none() {
    assert_eq!(Drawn::of(&overflowing_unrecorded()).err(), Some(Overflow));
}

#[test]
fn the_traversal_goes_on_past_an_overflow_and_placed_ends_at_it() {
    let tree = overflowing_unrecorded();
    let at = |x: i64| Some(Transform { x, ..IDENTITY });
    let standing: Vec<(String, Option<Transform>)> = (tree.standing(0, ""))
        .map(|(path, _, transform)| (path.to_string(), transform))
        .collect();
    let expected: Vec<(String, Option<Transform>)> = [
        ("", Some(IDENTITY)),
        ("X1", at(i64::MAX)),
        ("X1/X2", None),
        ("X1/X2/X4", None),
        ("X5", at(0)),
        ("X5/X4", at(-20)),
    ]
    .into_iter()
    .map(|(path, transform)| (path.to_string(), transform))
    .collect();
    assert_eq!(standing, expected);
    let placed: Vec<Result<String, Overflow>> = (tree.placed(0, ""))
        .map(|placed| placed.map(|(path, _, _)| path.to_string()))
        .collect();
    assert_eq!(
        placed,
        vec![Ok(String::new()), Ok("X1".to_string()), Err(Overflow)]
    );
}

#[test]
fn the_walk_refuses_an_overflow_at_a_lookup_alone() {
    let tree = overflowing_unrecorded();
    let walk = Walk::of(&tree);
    let placements: Vec<(&str, u64, bool)> = (walk.placements().iter())
        .map(|p| (&*p.path, p.serial, p.recorded))
        .collect();
    assert_eq!(
        placements,
        vec![
            ("", 0, true),
            ("X1", 1, false),
            ("X1/X2", 2, false),
            ("X1/X2/X4", 3, false),
            ("X5", 4, false),
            ("X5/X4", 5, false),
        ]
    );
    let top = &walk.placements()[0];
    assert_eq!(
        walk.passives(top, &IDENTITY),
        Ok(vec![(Rect::new(0, 0, 10, 10), "C1")])
    );
    assert_eq!(walk.transform(top), Err(Overflow));
    assert_eq!(walk.at_path(top), Err(Overflow));
}

#[test]
fn each_placement_stands_where_it_is_and_a_path_where_its_last_is() {
    // The top places X1, a cell drawn elsewhere, X2, and a cell by the name
    // "X1/X5", whose path is that of X1's own X5.
    let external = CellMessage {
        name: "ext".to_string(),
        body: Some(cell::Body::ExternalGds(Box::new(ExternalGds {
            cell: "ext".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let tree = tree_of(
        "top",
        vec![
            drawn(
                "top",
                Vec::new(),
                vec![
                    placement("X1", "child", 0, 0, 0, false),
                    placement("X2", "ext", 0, 0, 0, false),
                    placement("X1/X5", "leaf", 700, 0, 0, false),
                ],
            ),
            drawn(
                "child",
                Vec::new(),
                vec![placement("X5", "leaf", 5, 0, 0, false)],
            ),
            drawn("leaf", vec![unit("R9", 0, 0, 10, 20)], Vec::new()),
            external,
        ],
    );
    let walk = Walk::of(&tree);
    let serials: Vec<(&str, u64)> = (walk.placements().iter())
        .map(|p| (&*p.path, p.serial))
        .collect();
    assert_eq!(
        serials,
        vec![("", 0), ("X1", 1), ("X1/X5", 2), ("X1/X5", 4)]
    );
    let externals: Vec<(&str, &str)> = (walk.externals().iter())
        .map(|(path, cell)| (&**path, tree.name(*cell)))
        .collect();
    assert_eq!(externals, vec![("X2", "ext")]);
    let at = |x: i64| Transform { x, ..IDENTITY };
    let own: Vec<Transform> = (walk.placements().iter())
        .map(|p| walk.transform(p).unwrap())
        .collect();
    assert_eq!(own, vec![IDENTITY, at(0), at(5), at(700)]);
    let last: Vec<Transform> = (walk.placements().iter())
        .map(|p| walk.at_path(p).unwrap())
        .collect();
    assert_eq!(last, vec![IDENTITY, at(0), at(700), at(700)]);
    let inner = &walk.placements()[2];
    assert_eq!(
        walk.passives(inner, &walk.transform(inner).unwrap()),
        Ok(vec![(Rect::new(5, 0, 15, 20), "R9")])
    );
    assert_eq!(
        passives(&tree),
        Ok(vec![
            placed("X1/X5/R9", 5, 0, 15, 20),
            placed("X1/X5/R9", 700, 0, 710, 20),
        ])
    );
}

#[test]
fn a_path_whose_last_cell_is_drawn_elsewhere_stands_where_that_cell_does() {
    // X1's own X5 is drawn; the top's "X1/X5", of the same path and walked
    // after it, is drawn elsewhere: no placement of the walk's, it is still
    // the path's last.
    let external = CellMessage {
        name: "ext".to_string(),
        body: Some(cell::Body::ExternalGds(Box::new(ExternalGds {
            cell: "ext".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let tree = tree_of(
        "top",
        vec![
            drawn(
                "top",
                Vec::new(),
                vec![
                    placement("X1", "child", 0, 0, 0, false),
                    placement("X1/X5", "ext", 900, 0, 0, false),
                ],
            ),
            drawn(
                "child",
                Vec::new(),
                vec![placement("X5", "leaf", 5, 0, 0, false)],
            ),
            drawn("leaf", vec![unit("R9", 0, 0, 10, 20)], Vec::new()),
            external,
        ],
    );
    let walk = Walk::of(&tree);
    let serials: Vec<(&str, u64)> = (walk.placements().iter())
        .map(|p| (&*p.path, p.serial))
        .collect();
    assert_eq!(serials, vec![("", 0), ("X1", 1), ("X1/X5", 2)]);
    let inner = &walk.placements()[2];
    let at = |x: i64| Transform { x, ..IDENTITY };
    assert_eq!(walk.transform(inner), Ok(at(5)));
    assert_eq!(walk.at_path(inner), Ok(at(900)));
    assert_eq!(passives(&tree), Ok(vec![placed("X1/X5/R9", 5, 0, 15, 20)]));
}

/// The unit of `drawn` that holds each of `points`, by a scan of every unit,
/// as the lookup must find it.
fn scanned(drawn: &Drawn, points: &[Option<(i64, i64)>], allowed: &[&str]) -> Vec<Holding> {
    points
        .iter()
        .map(|point| {
            let Some((x, y)) = *point else {
                return Holding::Missing;
            };
            let hits: Vec<usize> = (drawn.units().iter().enumerate())
                .filter(|(_, unit)| {
                    let r = unit.placed.rect;
                    r.x0 <= x && x < r.x1 && r.y0 <= y && y < r.y1
                })
                .map(|(at, _)| at)
                .collect();
            match hits.as_slice() {
                [] => Holding::Outside,
                &[one] if allowed.contains(&drawn.units()[one].placed.device.as_str()) => {
                    Holding::Held(one)
                }
                &[one] => Holding::Elsewhere(one),
                several => Holding::Several(several.to_vec()),
            }
        })
        .collect()
}

/// The lookup of `points` in `drawn`, allowing `allowed`, held to the scan.
fn looked_up(drawn: &Drawn, points: &[Option<(i64, i64)>], allowed: &[&str]) -> Vec<Holding> {
    let found = drawn.holding(points.iter().copied(), |device| allowed.contains(&device));
    assert_eq!(found, scanned(drawn, points, allowed));
    found
}

#[test]
fn a_point_is_held_as_a_rectangle_holds_its_lower_left_corner() {
    let tree = tree_of(
        "top",
        vec![drawn(
            "top",
            vec![unit("R1", 0, 0, 10, 20), unit("R2", 10, 0, 20, 20)],
            Vec::new(),
        )],
    );
    let drawn = Drawn::of(&tree).unwrap();
    let points = [
        Some((0, 0)),
        Some((9, 19)),
        // The shared edge is R2's, its left edge, not R1's right.
        Some((10, 0)),
        Some((20, 0)),
        Some((0, 20)),
        Some((-1, 0)),
        None,
    ];
    assert_eq!(
        looked_up(&drawn, &points, &["R1", "R2"]),
        vec![
            Holding::Held(0),
            Holding::Held(0),
            Holding::Held(1),
            Holding::Outside,
            Holding::Outside,
            Holding::Outside,
            Holding::Missing,
        ]
    );
}

#[test]
fn the_index_is_built_at_the_first_lookup() {
    // A reader that looks no point up, as the symmetry check's comparison
    // of sizes alone, builds no index; the first lookup builds the one that
    // every later lookup reads.
    let tree = tree_of(
        "top",
        vec![drawn("top", vec![unit("R1", 0, 0, 10, 20)], Vec::new())],
    );
    let drawn = Drawn::of(&tree).unwrap();
    assert!(drawn.index.get().is_none());
    assert_eq!(
        looked_up(&drawn, &[Some((0, 0))], &["R1"]),
        vec![Holding::Held(0)]
    );
    let built = drawn.index.get().map(std::ptr::from_ref);
    assert!(built.is_some());
    looked_up(&drawn, &[Some((5, 5))], &["R1"]);
    assert_eq!(drawn.index.get().map(std::ptr::from_ref), built);
}

#[test]
fn a_point_that_two_units_hold_is_neither_s() {
    // Two units of one device over each other, and a unit of another
    // device over a third: held by none, whichever the caller allows.
    let tree = tree_of(
        "top",
        vec![drawn(
            "top",
            vec![
                unit("R1", 0, 0, 10, 20),
                unit("R1", 0, 0, 10, 20),
                unit("R2", 100, 0, 110, 20),
                unit("R9", 105, 0, 115, 20),
            ],
            Vec::new(),
        )],
    );
    let drawn = Drawn::of(&tree).unwrap();
    let points = [Some((5, 5)), Some((106, 5)), Some((101, 5)), Some((112, 5))];
    assert_eq!(
        looked_up(&drawn, &points, &["R1", "R2"]),
        vec![
            Holding::Several(vec![0, 1]),
            Holding::Several(vec![2, 3]),
            Holding::Held(2),
            Holding::Elsewhere(3),
        ]
    );
    // Every query is answered in its order, a point given twice each time.
    assert_eq!(
        looked_up(&drawn, &[Some((101, 5)), Some((101, 5))], &["R2"]),
        vec![Holding::Held(2), Holding::Held(2)]
    );
    assert_eq!(
        looked_up(&drawn, &[Some((101, 5))], &[]),
        vec![Holding::Elsewhere(2)]
    );
}

#[test]
fn placed_units_are_held_where_their_placements_put_them() {
    // X1 moved, X2 mirrored, X3 turned a quarter, and in X1 a block X4 placed
    // in turn: each unit is held at its corner in the top cell's frame.
    let tree = tree_of(
        "top",
        vec![
            drawn(
                "top",
                vec![unit("C1", -50, -50, -40, -40)],
                vec![
                    placement("X1", "child", 1000, 0, 0, false),
                    placement("X2", "child", 0, 1000, 0, true),
                    placement("X3", "leaf", 0, 0, 90, false),
                ],
            ),
            drawn(
                "child",
                vec![unit("R1", 0, 0, 10, 20)],
                vec![placement("X4", "leaf", 100, 0, 0, false)],
            ),
            drawn("leaf", vec![unit("R2", 0, 0, 10, 20)], Vec::new()),
        ],
    );
    let drawn = Drawn::of(&tree).unwrap();
    let devices: Vec<(&str, Rect)> = (drawn.units().iter())
        .map(|unit| (unit.placed.device.as_str(), unit.placed.rect))
        .collect();
    assert_eq!(
        devices,
        vec![
            ("C1", Rect::new(-50, -50, -40, -40)),
            ("X1/R1", Rect::new(1000, 0, 1010, 20)),
            ("X1/X4/R2", Rect::new(1100, 0, 1110, 20)),
            ("X2/R1", Rect::new(0, 980, 10, 1000)),
            ("X2/X4/R2", Rect::new(100, 980, 110, 1000)),
            ("X3/R2", Rect::new(-20, 0, 0, 10)),
        ]
    );
    let points = [
        Some((-50, -50)),
        Some((1000, 0)),
        Some((1100, 0)),
        Some((0, 980)),
        Some((100, 980)),
        Some((-20, 0)),
        Some((0, 0)),
    ];
    let all = ["C1", "X1/R1", "X1/X4/R2", "X2/R1", "X2/X4/R2", "X3/R2"];
    assert_eq!(
        looked_up(&drawn, &points, &all),
        vec![
            Holding::Held(0),
            Holding::Held(1),
            Holding::Held(2),
            Holding::Held(3),
            Holding::Held(4),
            Holding::Held(5),
            Holding::Outside,
        ]
    );
    // A unit of one placement of a block is not another's.
    assert_eq!(
        looked_up(&drawn, &[Some((0, 980))], &["X1/R1"]),
        vec![Holding::Elsewhere(3)]
    );
}

#[test]
fn each_placement_says_whether_its_cell_records_its_units() {
    let external = CellMessage {
        name: "ext".to_string(),
        body: Some(cell::Body::ExternalGds(Box::new(ExternalGds {
            cell: "ext".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let tree = tree_of(
        "top",
        vec![
            drawn(
                "top",
                Vec::new(),
                vec![
                    placement("X1", "child", 0, 0, 0, false),
                    placement("X2", "ext", 0, 0, 0, false),
                    placement("X3", "child", 500, 0, 0, false),
                ],
            ),
            drawn(
                "child",
                vec![unit("R1", 0, 0, 10, 20), unit("R2", 20, 0, 30, 20)],
                vec![placement("X5", "bare", 0, 0, 0, false)],
            ),
            drawn("bare", Vec::new(), Vec::new()),
            external,
        ],
    );
    let drawn = Drawn::of(&tree).unwrap();
    let placements: Vec<(&str, bool)> = (drawn.placements().iter())
        .map(|Walked { path, recorded, .. }| (&**path, *recorded))
        .collect();
    assert_eq!(
        placements,
        vec![
            ("", false),
            ("X1", true),
            ("X1/X5", false),
            ("X3", true),
            ("X3/X5", false),
        ]
    );
    let origins: Vec<(&str, usize, usize)> = (drawn.units().iter())
        .map(|unit| (unit.placed.device.as_str(), unit.placement, unit.record))
        .collect();
    assert_eq!(
        origins,
        vec![
            ("X1/R1", 1, 0),
            ("X1/R2", 1, 1),
            ("X3/R1", 3, 0),
            ("X3/R2", 3, 1),
        ]
    );
    assert_eq!(drawn.placements()[1].cell, drawn.placements()[3].cell);
}

#[test]
fn the_walk_s_overflow_is_refused() {
    let tree = tree_of(
        "top",
        vec![
            drawn(
                "top",
                Vec::new(),
                vec![placement("X1", "child", i64::MAX - 5, 0, 0, false)],
            ),
            drawn("child", vec![unit("R1", 0, 0, 10, 20)], Vec::new()),
        ],
    );
    assert_eq!(Drawn::of(&tree).err(), Some(Overflow));
}

#[test]
fn units_at_the_ends_of_64_bits_are_held() {
    let tree = tree_of(
        "top",
        vec![drawn(
            "top",
            vec![
                unit("R1", i64::MIN, i64::MIN, i64::MIN + 10, i64::MIN + 10),
                unit("R2", i64::MAX - 10, i64::MAX - 10, i64::MAX, i64::MAX),
                // A unit that spans the whole range, over both.
                unit("C1", i64::MIN, 0, i64::MAX, 1),
            ],
            Vec::new(),
        )],
    );
    let drawn = Drawn::of(&tree).unwrap();
    let points = [
        Some((i64::MIN, i64::MIN)),
        Some((i64::MAX - 1, i64::MAX - 1)),
        Some((i64::MAX, i64::MAX)),
        Some((0, 0)),
        Some((i64::MIN, 0)),
    ];
    assert_eq!(
        looked_up(&drawn, &points, &["R1", "R2", "C1"]),
        vec![
            Holding::Held(0),
            Holding::Held(1),
            Holding::Outside,
            Holding::Held(2),
            Holding::Held(2),
        ]
    );
}

#[test]
fn a_large_array_is_looked_up_as_a_scan_finds_it() {
    // A 60 by 60 array of a block of two strips, placed in four ways, with
    // a wide plate over a row of it, and every unit's corner and a point
    // between units looked up: what a scan of every unit finds, each.
    let tree = tree_of(
        "top",
        vec![
            drawn(
                "top",
                vec![unit("C9", 0, 600, 6000, 610)],
                (0..3600)
                    .map(|at| {
                        let (i, j) = (at % 60, at / 60);
                        placement(
                            &format!("X{at}"),
                            "pair",
                            i * 100,
                            j * 100,
                            [0, 90, 180, 270][usize::try_from(at % 4).unwrap()],
                            at % 3 == 0,
                        )
                    })
                    .collect(),
            ),
            drawn(
                "pair",
                vec![unit("R1", 0, 0, 10, 40), unit("R2", 20, 0, 30, 40)],
                Vec::new(),
            ),
        ],
    );
    let drawn = Drawn::of(&tree).unwrap();
    assert_eq!(drawn.units().len(), 7201);
    let mut points: Vec<Option<(i64, i64)>> = (drawn.units().iter())
        .map(|unit| Some((unit.placed.rect.x0, unit.placed.rect.y0)))
        .collect();
    points.extend((0..600).map(|at| Some((at * 10 + 5, at * 10 + 3))));
    let allowed: Vec<&str> = (drawn.units().iter())
        .step_by(2)
        .map(|unit| unit.placed.device.as_str())
        .collect();
    let found = looked_up(&drawn, &points, &allowed);
    assert!(found.iter().any(|held| matches!(held, Holding::Held(_))));
    assert!(
        found
            .iter()
            .any(|held| matches!(held, Holding::Elsewhere(_)))
    );
    assert!(found.iter().any(|held| matches!(held, Holding::Several(_))));
    assert!(found.iter().any(|held| matches!(held, Holding::Outside)));
}

#[test]
fn a_mixed_array_is_looked_up_in_few_visits() {
    // GF180MCU's 1 by 5 um poly strips beside 20 by 20 um MIM plates, 8,192
    // of the one and 4,096 of the other in one cell: each point visits a
    // few of the index's nodes, never every wide plate, and is held by the
    // unit that a scan finds.
    let strips = (0..8192).map(|at| {
        let (i, j) = (at % 128, at / 128);
        unit("R1", i * 2000, j * 7000, i * 2000 + 1000, j * 7000 + 5000)
    });
    let plates = (0..4096).map(|at| {
        let (i, j) = (at % 64, at / 64);
        let (x, y) = (300_000 + i * 22_000, j * 22_000);
        unit("C1", x, y, x + 20_000, y + 20_000)
    });
    let tree = tree_of(
        "top",
        vec![drawn("top", strips.chain(plates).collect(), Vec::new())],
    );
    let drawn = Drawn::of(&tree).unwrap();
    let points: Vec<Option<(i64, i64)>> = (drawn.units().iter())
        .map(|unit| Some((unit.placed.rect.x0, unit.placed.rect.y0)))
        .chain((0..4096).map(|at| Some((at * 397 % 1_700_000, at * 211 % 1_400_000))))
        .collect();
    VISITS.with(|v| v.set(0));
    let found = drawn.holding(points.iter().copied(), |_| true);
    let visits = VISITS.with(std::cell::Cell::get);
    assert!(
        visits <= points.len() * 64,
        "{visits} visits of {} points",
        points.len()
    );
    assert!(
        found[..12288]
            .iter()
            .all(|held| matches!(held, Holding::Held(_)))
    );
    // Every 61st point, as a scan of every unit finds it.
    let sample: Vec<Option<(i64, i64)>> = points.iter().copied().step_by(61).collect();
    let sampled: Vec<Holding> = found.iter().step_by(61).cloned().collect();
    assert_eq!(sampled, scanned(&drawn, &sample, &["R1", "C1"]));
}
