// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of `placed_passives::passives`: a cell's own strips and plates, a
//! placed block's through a turned and a mirrored placement, at two levels,
//! a block placed twice, a cell drawn elsewhere, and the overflow.

use buffa::{Message, MessageField};
use cell_rust_proto::ledare::{
    Cell as CellMessage, ExternalGds, Geometry, Library, PassiveUnit, Placement, Rect as ProtoRect,
    cell,
};
use cell_tree::{Overflow, Tree};
use geometry::Rect;

use super::{Placed, passives};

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
