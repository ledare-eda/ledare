// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Tests of the crate `cell_records`: the records written without the
// drawing, the geometry given back whole, written or refused, and a tree's
// cells written back as read, sorted by name; cell_tree_test.py holds the
// bytes to protobuf's.

use super::*;
use cell_rust_proto::ledare::{
    Cell, Library, Pin, Placement, Rect, RelaxationStatement, Shape, cell,
};

fn geometry() -> Geometry {
    Geometry {
        shapes: vec![Shape {
            layer: "m1".to_string(),
            rect: buffa::MessageField::some(Rect {
                x1: 1,
                y1: 1,
                ..Default::default()
            }),
            ..Default::default()
        }],
        top_to_bottom: true,
        subcell: true,
        ..Default::default()
    }
}

#[test]
fn the_records_are_written_without_the_drawing_and_the_geometry_kept() {
    let mut whole = geometry();
    let written = records(&mut whole).expect("written");
    // Geometry.top_to_bottom (16) and .subcell (24), varints of 1.
    assert_eq!(written, [0x80, 0x01, 0x01, 0xc0, 0x01, 0x01]);
    assert_eq!(whole, geometry());
}

#[test]
fn records_past_a_messages_size_are_refused_and_the_geometry_kept() {
    // A note of 2 GiB, more than a message holds: its zeros are pages that
    // the system gives lazily, which the check of its UTF-8 only reads, and
    // the refusal comes of the size that buffa reckons, before it writes.
    let limit = 1usize << 31;
    let mut whole = Geometry {
        shapes: vec![Shape::default()],
        placements: vec![Placement::default()],
        pins: vec![Pin::default()],
        least_rows: vec![RelaxationStatement {
            why: String::from_utf8(vec![0; limit]).expect("NULs are UTF-8"),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        records(&mut whole).expect_err("too large"),
        buffa::EncodeError::MessageTooLarge
    );
    assert_eq!(
        (whole.shapes.len(), whole.placements.len(), whole.pins.len()),
        (1, 1, 1)
    );
    assert_eq!(whole.least_rows[0].why.len(), limit);
}

fn cell(name: &str, places: &[&str]) -> Cell {
    Cell {
        name: name.to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            placements: places
                .iter()
                .map(|placed| Placement {
                    name: format!("X{placed}"),
                    cell: (*placed).to_string(),
                    ..Default::default()
                })
                .collect(),
            ..geometry()
        }))),
        ..Default::default()
    }
}

#[test]
fn a_trees_cells_are_written_back_as_read_sorted_by_name() {
    // The tree makes the top first, then what it places; the library holds
    // them by name, as cell.py writes it.
    let library = Library {
        cells: vec![
            cell("a_leaf", &[]),
            cell("m_middle", &["a_leaf"]),
            cell("z_top", &["m_middle"]),
        ],
        top: "z_top".to_string(),
        pdk: "sky130A".to_string(),
        ..Default::default()
    };
    let bytes = library.encode_to_vec();
    let tree = Tree::read(bytes.clone()).expect("made");
    let made: Vec<&str> = (0..tree.cells().len()).map(|at| tree.name(at)).collect();
    assert_ne!(made, ["a_leaf", "m_middle", "z_top"]);
    assert_eq!(written_back(&tree), bytes);
}
