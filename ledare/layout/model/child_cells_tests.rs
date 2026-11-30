// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Tests of the crate `child_cells`: children kept once, as `ChildCells`
// kept those given by their module alone, their libraries compared as
// Python's protobuf compares them, found by their module with `of_module`'s
// refusals in child_cells.py's words, which cell_tree_test.py holds to the
// Python's on the same children, and the count tests of many.

use super::*;
use buffa::Message;
use cell_rust_proto::ledare::{Cell, Geometry, Library, Rect, Shape, cell};

/// The library of one cell, `top`, of a shape `width` wide, on `pdk`.
fn library(top: &str, width: i64, pdk: &str) -> Vec<u8> {
    let shape = Shape {
        layer: "m1".to_string(),
        rect: buffa::MessageField::some(Rect {
            x0: 0,
            y0: 0,
            x1: width,
            y1: 1,
            ..Default::default()
        }),
        ..Default::default()
    };
    Library {
        cells: vec![Cell {
            name: top.to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![shape],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        top: top.to_string(),
        pdk: pdk.to_string(),
        ..Default::default()
    }
    .encode_to_vec()
}

fn of_bytes(bytes: Vec<u8>, source: &str) -> Child {
    let library = Tree::decoded(&bytes).expect("decoded");
    Child::new(library, bytes, source.to_string())
}

fn child(top: &str, width: i64, pdk: &str, source: &str) -> Child {
    of_bytes(library(top, width, pdk), source)
}

fn varint(mut value: u64) -> Vec<u8> {
    let mut written = Vec::new();
    while value >= 0x80 {
        written.push((value as u8) | 0x80);
        value >>= 7;
    }
    written.push(value as u8);
    written
}

/// Field `number`, length-delimited, of `bytes`.
fn delimited(number: u64, bytes: &[u8]) -> Vec<u8> {
    [
        varint(number << 3 | 2),
        varint(bytes.len() as u64),
        bytes.to_vec(),
    ]
    .concat()
}

/// An unknown varint field, `number`, of `value`.
fn unknown(number: u64, value: u64) -> Vec<u8> {
    [varint(number << 3), varint(value)].concat()
}

/// A library of top `t` whose one cell has a dummy ideal resistor of
/// `ohms`, as their bits: Library.cells, Cell.geometry, Geometry.dummies,
/// Device.ideal_resistor, IdealResistor.ohms.
fn resistor(ohms: u64) -> Vec<u8> {
    let resistor = [vec![0x19], ohms.to_le_bytes().to_vec()].concat();
    let device = delimited(20, &resistor);
    let geometry = delimited(4, &device);
    let cell = [delimited(1, b"x"), delimited(2, &geometry)].concat();
    [delimited(1, &cell), delimited(2, b"t")].concat()
}

fn kept(given: Vec<Vec<u8>>) -> usize {
    Children::new(
        given
            .into_iter()
            .map(|bytes| of_bytes(bytes, "//b:t's layout")),
    )
    .len()
}

#[test]
fn a_child_given_twice_is_kept_once_and_found_by_its_module() {
    // child_cells_test.py's ChildCellsTest.test_a_row_of_cells_finds_a_cell_by_its_module,
    // its finding by the module (F-1b).
    let children = Children::new([
        child("inv", 1, "sky130A", "//b:inv's layout"),
        child("inv", 1, "sky130A", "//b:inv's layout"),
        // The same library from another source: another child, as the
        // Python's dataclass compared its source too, but one library of
        // the module, which `of_module` finds.
        child("inv", 1, "sky130A", "//c:inv's layout"),
        child("nand", 1, "sky130A", "//b:nand's layout"),
    ]);
    assert_eq!(children.len(), 3);
    let found = children.of_module("X1", "inv", "sky130A").expect("found");
    assert_eq!(children.child(found).source(), "//b:inv's layout");
    let found = children.of_module("X2", "nand", "sky130A").expect("found");
    assert_eq!(children.child(found).source(), "//b:nand's layout");
}

#[test]
fn the_child_found_by_its_module_holds_the_library_given() {
    // child_cells_test.py's ChildCellsTest.test_a_row_of_cells_finds_a_cell_by_its_module's
    // `found.library == given.library`, after review (F-1b): the whole
    // library found, in the Python's three ways of giving the module's
    // cells, beside another module's: once from what drew them, once from
    // another source alone (as given by their module alone), and from both,
    // equal copies, of which the first is found.
    let expected =
        Library::decode_from_slice(&library("stage_x2", 2, "gf180mcuD")).expect("a library");
    for sources in [
        &["//test:stage's layout"][..],
        &["//test:stage's cells"],
        &["//test:stage's layout", "//test:stage's cells"],
    ] {
        let mut given = vec![child("stage", 1, "gf180mcuD", "//test:stage's layout")];
        given.extend((sources.iter()).map(|&source| child("stage_x2", 2, "gf180mcuD", source)));
        let children = Children::new(given);
        assert_eq!(children.len(), 1 + sources.len(), "{sources:?}");
        let found = (children.of_module("X2", "stage_x2", "gf180mcuD")).expect("found");
        assert_eq!(children.child(found).source(), sources[0]);
        assert_eq!(
            children.child(found).library(),
            Some(&expected),
            "{sources:?}"
        );
        assert_ne!(children.child(found).library(), children.child(0).library());
    }
}

#[test]
fn a_module_of_no_cells_two_different_or_of_another_pdk_is_refused_in_the_pythons_words() {
    // child_cells_test.py's ChildCellsTest.test_what_finding_a_cell_by_its_module_refuses,
    // and the refusal of ChildCellsTest.test_a_declared_child_that_draws_a_placed_module_again
    // (F-1b).
    let children = Children::new([
        child("inv", 1, "sky130A", "//b:inv's layout"),
        child("inv", 2, "sky130A", "//c:inv's layout"),
        child("buf", 1, "gf180mcuD", "//b:buf's layout"),
    ]);
    assert_eq!(
        children
            .of_module("X1", "nand", "sky130A")
            .expect_err("refused"),
        "X1: no cells of its module, nand, are given. A layout places a block as the cell that \
         the block's own layout drew, given to it as data, found by its module's name in a row \
         of cells: name the block's target in the parent's `children` (ledare_block), whose \
         layout's cells the build then gives the parent's layout"
    );
    assert_eq!(
        children
            .of_module("X2", "inv", "sky130A")
            .expect_err("refused"),
        "X2: the cells given of its module, inv, differ, from //b:inv's layout and from \
         //c:inv's layout, and a layout holds one cell of a name: two different cells are \
         named inv"
    );
    assert_eq!(
        children
            .of_module("X3", "buf", "sky130A")
            .expect_err("refused"),
        "X3 (buf): the cells given of it, from //b:buf's layout, are drawn on gf180mcuD, not \
         on sky130A"
    );
}

#[test]
fn libraries_are_equal_as_upb_compares_them() {
    let base = Library {
        top: "t".to_string(),
        ..Default::default()
    }
    .encode_to_vec();
    let with = |fields: &[(u64, u64)]| -> Vec<u8> {
        let mut bytes = base.clone();
        for &(number, value) in fields {
            bytes.extend(unknown(number, value));
        }
        bytes
    };
    // Unknown fields of two numbers in either order: upb sorts them.
    assert_eq!(
        kept(vec![
            with(&[(1000, 1), (1001, 2)]),
            with(&[(1001, 2), (1000, 1)])
        ]),
        1
    );
    // Of one number in another order: its sort is stable.
    assert_eq!(
        kept(vec![
            with(&[(1000, 1), (1000, 2)]),
            with(&[(1000, 2), (1000, 1)])
        ]),
        2
    );
    // A varint written in more bytes than it needs is its value.
    let mut long = base.clone();
    long.extend([varint(1000 << 3), vec![0x81, 0x00]].concat());
    assert_eq!(kept(vec![long, with(&[(1000, 1)])]), 1);
    // upb's merge, of 1005, 1001 and 1007: the first half, 1005, ends
    // before the second, and the rest of the second is copied from where
    // the first ended, 1001 again, so that 1007's value is never compared:
    // the hermetic interpreter's protobuf holds the two equal.
    assert_eq!(
        kept(vec![
            with(&[(1005, 1), (1001, 2), (1007, 3)]),
            with(&[(1005, 1), (1001, 2), (1007, 4)]),
        ]),
        1
    );
    // Where the field that stands in is a group, upb compares its fields
    // twice, and the key once, the second time empty: groups by tag 1001,
    // 1002, 1001, 1001*, 1002 and 1001, 1001, 1002, 1004*, 1001*, where *
    // holds field 1 = 1, are two children in Python (cell_tree_test.py's
    // `UpbTest`) and one here, the key's one departure from upb.
    let groups = |tags: &[(u64, bool)]| -> Vec<u8> {
        let mut bytes = base.clone();
        for &(number, holds) in tags {
            bytes.extend(varint(number << 3 | 3));
            if holds {
                bytes.extend(unknown(1, 1));
            }
            bytes.extend(varint(number << 3 | 4));
        }
        bytes
    };
    let first = [
        (1001, false),
        (1002, false),
        (1001, false),
        (1001, true),
        (1002, false),
    ];
    let second = [
        (1001, false),
        (1001, false),
        (1002, false),
        (1004, true),
        (1001, true),
    ];
    assert_eq!(kept(vec![groups(&first), groups(&second)]), 1);
    // Sorted already, they aren't sorted, and the third is compared.
    assert_eq!(
        kept(vec![
            with(&[(1001, 2), (1005, 1), (1007, 3)]),
            with(&[(1001, 2), (1005, 1), (1007, 4)]),
        ]),
        2
    );
    // A group's fields are sorted in turn.
    let group = |fields: &[(u64, u64)]| -> Vec<u8> {
        let mut bytes = base.clone();
        bytes.extend(varint(1010 << 3 | 3));
        for &(number, value) in fields {
            bytes.extend(unknown(number, value));
        }
        bytes.extend(varint(1010 << 3 | 4));
        bytes
    };
    assert_eq!(
        kept(vec![group(&[(1, 1), (2, 2)]), group(&[(2, 2), (1, 1)])]),
        1
    );
    assert_eq!(
        kept(vec![group(&[(1, 1), (2, 2)]), group(&[(1, 1), (2, 3)])]),
        2
    );
    // A double by its bits: a NaN equals a NaN of its bits, not another,
    // and -0.0 isn't 0.0.
    let nan = f64::NAN.to_bits();
    assert_eq!(kept(vec![resistor(nan), resistor(nan)]), 1);
    assert_eq!(kept(vec![resistor(nan), resistor(nan | 1)]), 2);
    assert_eq!(kept(vec![resistor((-0.0f64).to_bits()), resistor(0)]), 2);
    // A cell's unknown field is compared as the cell's.
    let cell = |value: u64| -> Vec<u8> {
        let cell = [delimited(1, b"x"), unknown(1000, value)].concat();
        [delimited(1, &cell), delimited(2, b"t")].concat()
    };
    assert_eq!(kept(vec![cell(1), cell(1)]), 1);
    assert_eq!(kept(vec![cell(1), cell(2)]), 2);
    // A field set twice is its last; a message twice, the two merged.
    let twice = [delimited(2, b"s"), delimited(2, b"t")].concat();
    assert_eq!(kept(vec![twice, delimited(2, b"t")]), 1);
    let device = |name: &[u8]| delimited(4, &delimited(1, name));
    let cell = |geometries: &[Vec<u8>]| -> Vec<u8> {
        let mut cell = delimited(1, b"x");
        for geometry in geometries {
            cell.extend(delimited(2, geometry));
        }
        [delimited(1, &cell), delimited(2, b"t")].concat()
    };
    assert_eq!(
        kept(vec![
            cell(&[device(b"a"), device(b"b")]),
            cell(&[[device(b"a"), device(b"b")].concat()]),
        ]),
        1
    );
}

#[test]
fn identical_copies_compare_once_each() {
    // 10,000 copies of one library, of a NaN, from one source: each kept
    // once, compared with the first alone, where the buffa messages'
    // inequality of NaN kept each and compared each with every one before.
    const N: usize = 10_000;
    let bytes = resistor(f64::NAN.to_bits());
    let given: Vec<Child> = (0..N)
        .map(|_| of_bytes(bytes.clone(), "//b:t's layout"))
        .collect();
    COMPARED.with(|compared| compared.set(0));
    let children = Children::new(given);
    assert_eq!(children.len(), 1);
    assert_eq!(COMPARED.with(|compared| compared.get()), N - 1);
}

#[test]
fn many_children_are_kept_and_found_by_their_key() {
    // 5,000 children of their own modules, and 5,000 of one library from
    // 5,000 sources: each kept and found with a comparison or none, where
    // the Python's `not in` read every child before each, 12,497,500.
    const N: usize = 5_000;
    let given: Vec<Child> = (0..N)
        .map(|at| child(&format!("m{at}"), 1, "sky130A", "//b:layout"))
        .chain((0..N).map(|at| child("inv", 1, "sky130A", &format!("//s{at}:inv's layout"))))
        .collect();
    COMPARED.with(|compared| compared.set(0));
    let children = Children::new(given);
    for at in 0..N {
        children
            .of_module("X", &format!("m{at}"), "sky130A")
            .expect("found");
    }
    children.of_module("X", "inv", "sky130A").expect("found");
    let compared = COMPARED.with(|compared| compared.get());
    assert_eq!(children.len(), 2 * N);
    // Each of the library given 5,000 times finds its first, once, and
    // compares with each other key of the hash's tag in its group too: the
    // hasher's keys are random, each process's own, so that some runs find
    // one or two such keys there, and each of the 4,999 compares once more
    // for each (about 5,900 comparisons, else 10,900 or 15,900, in 350
    // runs). Far below the Python's 12,497,500 at any of them.
    assert!((N - 1..10 * N).contains(&compared), "{compared}");
}

#[test]
fn a_childs_tree_is_made_when_first_asked() {
    // An empty library and one whose top cell isn't there are given as
    // the Python gave them; the tree refuses them when asked, as
    // `from_library` refused them when a row placed them.
    let empty = Library::default().encode_to_vec();
    let absent = Library {
        top: "absent".to_string(),
        ..Default::default()
    }
    .encode_to_vec();
    let mut children = Children::new([
        of_bytes(empty, "//a:a's layout"),
        of_bytes(absent, "//b:b's layout"),
        child("inv", 1, "sky130A", "//c:inv's layout"),
    ]);
    assert_eq!(children.len(), 3);
    assert!(children.tree(0).is_err());
    assert!(children.tree(1).is_err());
    let found = children.of_module("X", "inv", "sky130A").expect("found");
    assert_eq!(children.tree(found).expect("made").library().top, "inv");
    // Made once: asked again, the same tree.
    let first: *const Tree = children.tree(found).expect("made");
    let again: *const Tree = children.tree(found).expect("made");
    assert_eq!(first, again);
}

#[test]
fn the_builds_schema_has_no_maps_nor_groups() {
    library_key::Schema::of(library_key::DESCRIPTORS)
        .expect("the key reads every field of cell.proto's");
}
