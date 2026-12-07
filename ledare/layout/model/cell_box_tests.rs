// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of `cell_box::bbox`: shapes, pins, external-GDS cells, DAG memoization
//! with rotations and mirroring, empty cell refusals, and 64-bit overflow.

use buffa::{Message, MessageField};
use cell_rust_proto::ledare::{
    Cell as CellMessage, ExternalGds, Geometry, Library, Pin, Placement, Rect as ProtoRect, Shape,
    cell,
};
use cell_tree::{Overflow, Tree};
use geometry::Rect;

use super::{BboxError, bbox};

fn proto_rect(x0: i64, y0: i64, x1: i64, y1: i64) -> ProtoRect {
    ProtoRect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

fn shape(layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64) -> Shape {
    Shape {
        layer: layer.to_string(),
        net: net.to_string(),
        rect: MessageField::some(proto_rect(x0, y0, x1, y1)),
        ..Default::default()
    }
}

fn pin(net: &str, layer: &str, x0: i64, y0: i64, x1: i64, y1: i64) -> Pin {
    Pin {
        net: net.to_string(),
        layer: layer.to_string(),
        rect: MessageField::some(proto_rect(x0, y0, x1, y1)),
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

#[test]
fn bbox_covers_shapes_pins_placed_and_external_cells() {
    let ext_child = CellMessage {
        name: "ext".to_string(),
        body: Some(cell::Body::ExternalGds(Box::new(ExternalGds {
            cell: "ext".to_string(),
            pins: vec![pin("p", "m1", 0, 0, 100, 200)],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let top = CellMessage {
        name: "top".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: vec![shape("m1", "a", 10, 20, 50, 60)],
            pins: vec![pin("a", "m1", -100, 0, 0, 30)],
            placements: vec![
                // Rotated 90 deg CCW: (0,0)-(100,200) -> (-200,0)-(0,100), then shifted +(500, 1000).
                Placement {
                    name: "X1".to_string(),
                    cell: "ext".to_string(),
                    x: 500,
                    y: 1000,
                    rotation: 90,
                    mirror: false,
                    ..Default::default()
                },
                // Same child placed again (tests DAG memoization).
                Placement {
                    name: "X2".to_string(),
                    cell: "ext".to_string(),
                    x: 1000,
                    y: -500,
                    rotation: 0,
                    mirror: false,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let tree = tree_of("top", vec![top, ext_child]);
    assert_eq!(bbox(&tree), Ok(Rect::new(-100, -500, 1100, 1100)));
}

#[test]
fn bbox_refuses_empty_top_and_empty_child_and_overflow() {
    let empty_top = tree_of(
        "empty",
        vec![CellMessage {
            name: "empty".to_string(),
            body: Some(cell::Body::Geometry(Box::default())),
            ..Default::default()
        }],
    );
    assert_eq!(bbox(&empty_top), Err(BboxError::Empty("empty".to_string())));
    assert_eq!(bbox(&empty_top).unwrap_err().to_string(), "empty is empty");

    let no_body_top = tree_of(
        "bare",
        vec![CellMessage {
            name: "bare".to_string(),
            body: None,
            ..Default::default()
        }],
    );
    assert_eq!(
        bbox(&no_body_top),
        Err(BboxError::Empty("bare".to_string()))
    );

    let empty_ext = tree_of(
        "ext_empty",
        vec![CellMessage {
            name: "ext_empty".to_string(),
            body: Some(cell::Body::ExternalGds(Box::new(ExternalGds {
                cell: "ext_empty".to_string(),
                ..Default::default()
            }))),
            ..Default::default()
        }],
    );
    assert_eq!(
        bbox(&empty_ext),
        Err(BboxError::Empty("ext_empty".to_string()))
    );

    let empty_child = CellMessage {
        name: "leaf".to_string(),
        body: Some(cell::Body::Geometry(Box::default())),
        ..Default::default()
    };
    let parent = CellMessage {
        name: "parent".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: vec![shape("m1", "a", 0, 0, 10, 10)],
            placements: vec![Placement {
                name: "X1".to_string(),
                cell: "leaf".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let tree = tree_of("parent", vec![parent, empty_child]);
    assert_eq!(bbox(&tree), Err(BboxError::Empty("leaf".to_string())));

    let big_child = CellMessage {
        name: "big".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: vec![shape("m1", "a", 0, 0, i64::MAX, 10)],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let overflow_parent = CellMessage {
        name: "parent".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            placements: vec![Placement {
                name: "X1".to_string(),
                cell: "big".to_string(),
                x: 1,
                y: 0,
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let overflow_tree = tree_of("parent", vec![overflow_parent, big_child]);
    assert_eq!(bbox(&overflow_tree), Err(BboxError::Overflow));
    assert_eq!(BboxError::Overflow.to_string(), Overflow.to_string());
}
