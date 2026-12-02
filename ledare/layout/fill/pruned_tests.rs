// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Tests of pruned.rs's pieces: turns composed and taken back, a polygon
// clipped to a box, the placements of blocks below a top and the metal over
// each at each level, the name of a pruned fill cell, and the refusal of a
// fill that the fill keeps whole.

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

#[test]
fn a_polygon_is_clipped_to_the_box() {
    let square = |x0, y0, x1, y1| vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    let box_nm = (0, 0, 100, 50);
    // Inside, across a side, and across two.
    assert_eq!(
        clipped(&square(10, 10, 20, 20), box_nm),
        Some(square(10, 10, 20, 20))
    );
    assert_eq!(
        clipped(&square(-10, 10, 20, 20), box_nm),
        Some(square(0, 10, 20, 20))
    );
    assert_eq!(
        clipped(&square(90, -10, 120, 80), box_nm),
        Some(square(90, 0, 100, 50))
    );
    // Outside, or touching a side alone: nothing of some area.
    assert_eq!(clipped(&square(200, 0, 300, 50), box_nm), None);
    assert_eq!(clipped(&square(100, 0, 120, 50), box_nm), None);
    assert_eq!(clipped(&square(-20, 50, 120, 70), box_nm), None);
    // An L across the right side: its part inside, no point on the way
    // along a side kept.
    let ell = [(50, 0), (150, 0), (150, 10), (60, 10), (60, 40), (50, 40)];
    assert_eq!(
        clipped(&ell, box_nm),
        Some(vec![
            (50, 0),
            (100, 0),
            (100, 10),
            (60, 10),
            (60, 40),
            (50, 40)
        ])
    );
    // An edge aslant crosses a side at the nearest nm.
    let aslant = [(-10, 0), (20, 0), (20, 3)];
    assert_eq!(
        clipped(&aslant, box_nm),
        Some(vec![(0, 0), (20, 0), (20, 3), (0, 1)])
    );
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

#[test]
fn an_edge_aslant_is_clipped_alike_whichever_way_the_shape_turns() {
    // The review's edge from (-1, 0) to (1, 1), which crosses x = 0 at half
    // a nm: rounded away from the shape's inside, up here, both ways round.
    let box_nm = (0, 0, 100, 100);
    let triangle = vec![(-1, 0), (1, 0), (1, 1)];
    let mut reversed = triangle.clone();
    reversed.reverse();
    let expected = Some(vec![(0, 0), (1, 0), (1, 1), (0, 1)]);
    assert_eq!(clipped(&triangle, box_nm), expected);
    assert_eq!(clipped(&reversed, box_nm), expected);
    // Below the shape, the side rounds down: away from its inside again.
    let under = vec![(-1, 1), (1, 0), (1, 2), (-1, 2)];
    let mut over = under.clone();
    over.reverse();
    let expected = Some(vec![(0, 0), (1, 0), (1, 2), (0, 2)]);
    assert_eq!(clipped(&under, box_nm), expected);
    assert_eq!(clipped(&over, box_nm), expected);
    // Across a side along x, and at every start, the same.
    let across = [(0, -1), (5, 3), (2, 7)];
    for start in 0..across.len() {
        let mut turned: Vec<(i64, i64)> = across[start..]
            .iter()
            .chain(&across[..start])
            .copied()
            .collect();
        let once = clipped(&turned, box_nm);
        turned.reverse();
        assert_eq!(clipped(&turned, box_nm), once, "from {start}");
    }
}

#[test]
fn a_clipped_polygon_of_more_vertices_than_gds_holds_is_given_in_pieces() {
    // A convex boundary of 199 vertices, one of them right of the box's
    // side, whose two edges both cross that side: clipped, it holds 200,
    // more than a boundary holds, so it comes in pieces of at most 199 that
    // cover what it covers, each inside the box.
    let points: Vec<(i64, i64)> = (0..199)
        .map(|k| {
            let angle = 2.0 * std::f64::consts::PI * f64::from(k) / 199.0;
            (
                (1_000_000.0 * angle.cos()).round() as i64,
                (1_000_000.0 * angle.sin()).round() as i64,
            )
        })
        .collect();
    let box_nm = (-2_000_000, -2_000_000, 999_990, 2_000_000);
    let whole = clipped(&points, box_nm).expect("clipped");
    assert_eq!(whole.len(), 200);
    let found = pieces(&points, box_nm);
    assert!(found.len() > 1);
    let mut covered: i128 = 0;
    for piece in &found {
        assert!(piece.len() <= MOST, "{}", piece.len());
        let (x0, y0, x1, y1) = extent_of(piece);
        assert!(box_nm.0 <= x0 && x1 <= box_nm.2 && box_nm.1 <= y0 && y1 <= box_nm.3);
        covered += twice_area(piece);
    }
    // The pieces meet along their halves' lines, each rounded away from it
    // by less than a nm along that line.
    let gap = (covered - twice_area(&whole)).abs();
    assert!(gap <= 2 * 4_000_000, "{gap}");
    // A clipped polygon that holds few enough is one piece.
    assert_eq!(pieces(&points[..198], box_nm).len(), 1);
}
