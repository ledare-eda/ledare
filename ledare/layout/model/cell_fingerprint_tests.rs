// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `cell_fingerprint`.

use buffa::Message;
use cell_rust_proto::ledare::{
    Cell as CellMessage, Geometry, Library, Placement, Rect as CellRect, Shape, cell as cell_body,
};
use cell_tree::Tree;

use crate::{fingerprints, rebuilt};

fn square(layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64) -> Shape {
    Shape {
        layer: layer.to_owned(),
        net: net.to_owned(),
        rect: buffa::MessageField::some(CellRect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn rebuilt_strips_unknown_fields_from_cell_and_shapes() {
    let clean = CellMessage {
        name: "leaf".to_owned(),
        body: Some(cell_body::Body::Geometry(Box::new(Geometry {
            shapes: vec![square("m1", "a", 0, 0, 100, 100)],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let written = clean.encode_to_vec();
    let mut dirty = written.clone();
    // Append unknown varint field 99 = 1 on Cell.
    dirty.extend_from_slice(&[0x98, 0x06, 0x01]);
    let read: CellMessage = buffa::DecodeOptions::new()
        .decode_from_slice(&dirty)
        .expect("decode dirty cell");
    assert_ne!(read.encode_to_vec(), written);
    assert_eq!(rebuilt(&read), written);
}

#[test]
fn child_fingerprint_matches_standalone_and_changes_on_geometry_edit() {
    let child_a = CellMessage {
        name: "child".to_owned(),
        body: Some(cell_body::Body::Geometry(Box::new(Geometry {
            shapes: vec![square("m1", "a", 0, 0, 200, 200)],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let child_b = CellMessage {
        name: "child".to_owned(),
        body: Some(cell_body::Body::Geometry(Box::new(Geometry {
            shapes: vec![square("m1", "a", 0, 0, 300, 200)],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let top = CellMessage {
        name: "top".to_owned(),
        body: Some(cell_body::Body::Geometry(Box::new(Geometry {
            placements: vec![Placement {
                name: "X1".to_owned(),
                cell: "child".to_owned(),
                x: 1000,
                y: 2000,
                rotation: 90,
                mirror: true,
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let standalone = Tree::read(
        Library {
            top: "child".to_owned(),
            pdk: "gf180mcuD".to_owned(),
            cells: vec![child_a.clone()],
            ..Default::default()
        }
        .encode_to_vec(),
    )
    .expect("standalone tree");
    let parent = Tree::read(
        Library {
            top: "top".to_owned(),
            pdk: "gf180mcuD".to_owned(),
            cells: vec![child_a, top.clone()],
            ..Default::default()
        }
        .encode_to_vec(),
    )
    .expect("parent tree");
    let parent_modified = Tree::read(
        Library {
            top: "top".to_owned(),
            pdk: "gf180mcuD".to_owned(),
            cells: vec![child_b, top],
            ..Default::default()
        }
        .encode_to_vec(),
    )
    .expect("modified parent tree");

    let child_fp = fingerprints(&standalone).expect("standalone fp")[0].clone();
    let parent_fps = fingerprints(&parent).expect("parent fps");
    let placed_cell = parent.cells()[0].instances[0].cell;
    assert_eq!(parent_fps[placed_cell], child_fp);

    let mod_fps = fingerprints(&parent_modified).expect("modified fps");
    let mod_cell = parent_modified.cells()[0].instances[0].cell;
    assert_ne!(mod_fps[mod_cell], child_fp);
    assert_ne!(mod_fps[0], parent_fps[0]);
}
