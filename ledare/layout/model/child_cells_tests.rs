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
    let mut children = Children::new([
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
        let mut children = Children::new(given);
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
    let mut children = Children::new([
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
    // Unsorted unknown fields of 1005, 1001 and 1007: protobuf 37.0 fixed
    // upb's merge sort, so 1007's value is compared whether sorted or not.
    assert_eq!(
        kept(vec![
            with(&[(1005, 1), (1001, 2), (1007, 3)]),
            with(&[(1005, 1), (1001, 2), (1007, 4)]),
        ]),
        2
    );
    // Groups in differing orders/contents stay distinct without upb's old copy.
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
    assert_eq!(kept(vec![groups(&first), groups(&second)]), 2);
    // Sorted already, the third is compared as well.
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
    let mut children = Children::new(given);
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

fn checked_iface_for(
    bytes: &[u8],
    target_label: &str,
    form: physical_interface_rust_proto::ledare::ConnectForm,
) -> (PhysicalInterface, ExpectedInterfaceIdentity) {
    use buffa::{EnumValue, MessageField};
    use physical_interface_rust_proto::ledare::{
        ConnectRequirement, InterfaceIdentity, InterfacePort, Requirement, RequirementOrigin, Site,
        requirement, requirement_origin,
    };

    let tree = Tree::read(bytes.to_vec()).expect("tree");
    let fp = physical_interface::top_cell_fingerprint(&tree).expect("fp");
    let bounds = physical_interface::Region::from_rects([geometry::Rect::new(0, 0, 1, 1)]).unwrap();
    let iface = PhysicalInterface {
        format_version: physical_interface::FORMAT_VERSION,
        semantics_version: physical_interface::SEMANTICS_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            target_label: target_label.to_string(),
            pdk: tree.library().pdk.clone(),
            pdk_rules_digest: physical_interface::sha256_hex(b"pdk-v1"),
            circuit_digest: physical_interface::sha256_hex(b"ckt-v1"),
            top_cell: tree.library().top.clone(),
            cell_fingerprint: fp,
            declarations_digest: physical_interface::sha256_hex(format!("{form:?}").as_bytes()),
            unchecked: false,
            ..Default::default()
        }),
        outline: MessageField::some(Rect {
            x0: 0,
            y0: 0,
            x1: 1,
            y1: 1,
            ..Default::default()
        }),
        ports: vec![InterfacePort {
            name: "y".to_string(),
            single_unnamed_site: false,
            sites: vec![Site {
                key: "main".to_string(),
                layer: "m1".to_string(),
                region: MessageField::some(bounds.to_proto()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        requirements: vec![Requirement {
            port: "y".to_string(),
            origin: MessageField::some(RequirementOrigin {
                source: Some(requirement_origin::Source::Own(Box::default())),
                ..Default::default()
            }),
            kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
                form: EnumValue::from(form),
                site_keys: vec!["main".to_string()],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let expected = physical_interface::expected_identity_of(&iface).expect("expected");
    (iface, expected)
}

#[test]
fn distinct_field_bindings_share_tree_for_identical_geometry_with_different_policies() {
    use physical_interface_rust_proto::ledare::ConnectForm;

    let bytes = library("inv_same", 10, "sky130A");
    let (iface_all, exp_all) = checked_iface_for(
        &bytes,
        "@@//pkg:inv_strict",
        ConnectForm::CONNECT_FORM_ALL_OF,
    );
    let (iface_one, exp_one) = checked_iface_for(
        &bytes,
        "@@//pkg:inv_relaxed",
        ConnectForm::CONNECT_FORM_ANY_OF,
    );

    let c1 = Child::with_binding(
        Tree::decoded(&bytes).unwrap(),
        bytes.clone(),
        "@@//pkg:inv_strict's layout".to_string(),
        ChildBinding {
            field: "first".to_string(),
            target_label: "@@//pkg:inv_strict".to_string(),
            interface: Some(iface_all),
            expected: Some(exp_all),
        },
    );
    let c2 = Child::with_binding(
        Tree::decoded(&bytes).unwrap(),
        bytes.clone(),
        "@@//pkg:inv_relaxed's layout".to_string(),
        ChildBinding {
            field: "second".to_string(),
            target_label: "@@//pkg:inv_relaxed".to_string(),
            interface: Some(iface_one),
            expected: Some(exp_one),
        },
    );

    let mut children = Children::new([c1, c2]);
    // Both distinct bindings are retained.
    assert_eq!(children.len(), 2);

    // Explicit field lookups succeed and resolve distinct bindings.
    let first_idx = children
        .of_field("XA", "first", "inv_same", "sky130A")
        .expect("first field");
    let second_idx = children
        .of_field("XB", "second", "inv_same", "sky130A")
        .expect("second field");
    assert_ne!(first_idx, second_idx);
    assert_eq!(children.child(first_idx).label(), "@@//pkg:inv_strict");
    assert_eq!(children.child(second_idx).label(), "@@//pkg:inv_relaxed");

    // Byte-identical libraries share ONE parsed Tree allocation.
    let p1: *const Tree = children.tree(first_idx).expect("tree 1");
    let p2: *const Tree = children.tree(second_idx).expect("tree 2");
    assert_eq!(
        p1, p2,
        "identical libraries must share parsed Tree geometry"
    );

    // Unqualified module lookup fails naming both competing target labels!
    let err = children
        .of_module("XA", "inv_same", "sky130A")
        .expect_err("ambiguous module lookup must be refused");
    assert!(err.contains("@@//pkg:inv_strict"), "{err}");
    assert!(err.contains("@@//pkg:inv_relaxed"), "{err}");
}

#[test]
fn of_module_succeeds_for_aliases_with_identical_geometry_and_public_semantics() {
    use physical_interface_rust_proto::ledare::ConnectForm;

    let bytes = library("inv_alias", 10, "sky130A");
    let (iface_a, exp_a) = checked_iface_for(
        &bytes,
        "@@//repo_a/inv:inv",
        ConnectForm::CONNECT_FORM_ALL_OF,
    );
    let (iface_b, exp_b) = checked_iface_for(
        &bytes,
        "@@repo_b//inv:inv",
        ConnectForm::CONNECT_FORM_ALL_OF,
    );

    let c1 = Child::with_binding(
        Tree::decoded(&bytes).unwrap(),
        bytes.clone(),
        "@@//repo_a/inv:inv's layout".to_string(),
        ChildBinding {
            field: "a".to_string(),
            target_label: "@@//repo_a/inv:inv".to_string(),
            interface: Some(iface_a),
            expected: Some(exp_a),
        },
    );
    let c2 = Child::with_binding(
        Tree::decoded(&bytes).unwrap(),
        bytes.clone(),
        "@@repo_b//inv:inv's layout".to_string(),
        ChildBinding {
            field: "b".to_string(),
            target_label: "@@repo_b//inv:inv".to_string(),
            interface: Some(iface_b),
            expected: Some(exp_b),
        },
    );

    let mut children = Children::new([c1, c2]);
    // Both kept as distinct field bindings, and unqualified module lookup
    // succeeds because geometry and canonical public semantics match.
    assert_eq!(children.len(), 2);
    let found = children
        .of_module("XA", "inv_alias", "sky130A")
        .expect("identical public semantics allowed");
    assert_eq!(children.child(found).label(), "@@//repo_a/inv:inv");
}

#[test]
fn of_field_rejects_swapped_contracts_stale_fingerprints_wrong_pdk_and_unchecked_external_gds() {
    use cell_rust_proto::ledare::{ExternalGds, Pin};
    use physical_interface_rust_proto::ledare::ConnectForm;

    let bytes = library("inv_check", 10, "sky130A");
    let (iface_strict, exp_strict) =
        checked_iface_for(&bytes, "@@//pkg:inv", ConnectForm::CONNECT_FORM_ALL_OF);
    let (iface_relaxed, _) =
        checked_iface_for(&bytes, "@@//pkg:inv", ConnectForm::CONNECT_FORM_ANY_OF);

    // 1. Swapped policy on identical geometry.
    let swapped = Child::with_binding(
        Tree::decoded(&bytes).unwrap(),
        bytes.clone(),
        "@@//pkg:inv's layout".to_string(),
        ChildBinding {
            field: "stage".to_string(),
            target_label: "@@//pkg:inv".to_string(),
            interface: Some(iface_relaxed),
            expected: Some(exp_strict.clone()),
        },
    );
    let mut children = Children::new([swapped]);
    let err = children
        .of_field("XA", "stage", "inv_check", "sky130A")
        .expect_err("swapped contract must fail");
    assert!(err.contains("interface_digest"), "{err}");

    // 2. Stale fingerprint (different geometry bytes than interface).
    let stale_bytes = library("inv_check", 20, "sky130A");
    let stale = Child::with_binding(
        Tree::decoded(&stale_bytes).unwrap(),
        stale_bytes,
        "@@//pkg:inv's layout".to_string(),
        ChildBinding {
            field: "stage".to_string(),
            target_label: "@@//pkg:inv".to_string(),
            interface: Some(iface_strict.clone()),
            expected: Some(exp_strict.clone()),
        },
    );
    let mut children = Children::new([stale]);
    let err = children
        .of_field("XA", "stage", "inv_check", "sky130A")
        .expect_err("stale fingerprint must fail");
    assert!(err.contains("cell_fingerprint"), "{err}");

    // 3. Wrong PDK.
    let valid = Child::with_binding(
        Tree::decoded(&bytes).unwrap(),
        bytes.clone(),
        "@@//pkg:inv's layout".to_string(),
        ChildBinding {
            field: "stage".to_string(),
            target_label: "@@//pkg:inv".to_string(),
            interface: Some(iface_strict),
            expected: Some(exp_strict),
        },
    );
    let mut children = Children::new([valid]);
    let err = children
        .of_field("XA", "stage", "inv_check", "gf180mcuD")
        .expect_err("wrong PDK must fail");
    assert!(err.contains("drawn on sky130A, not on gf180mcuD"), "{err}");

    // 4. Unchecked ExternalGds projection is explicitly refused.
    let ext_lib = Library {
        cells: vec![Cell {
            name: "ext_top".to_string(),
            body: Some(cell::Body::ExternalGds(Box::new(ExternalGds {
                gds: b"EXT_GDS".to_vec(),
                cell: "ext_top".to_string(),
                pins: vec![Pin {
                    net: "y".to_string(),
                    layer: "m2".to_string(),
                    rect: buffa::MessageField::some(Rect {
                        x0: 0,
                        y0: 0,
                        x1: 100,
                        y1: 100,
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        top: "ext_top".to_string(),
        pdk: "sky130A".to_string(),
        ..Default::default()
    };
    let ext_bytes = ext_lib.encode_to_vec();
    let ext_tree = Tree::read(ext_bytes.clone()).unwrap();
    let (ext_iface, _) =
        physical_interface::project_external_gds(&ext_tree, "@@//ext:macro", "sky130A").unwrap();
    let ext_exp = physical_interface::expected_identity_of(&ext_iface).unwrap();
    let ext_child = Child::with_binding(
        Tree::decoded(&ext_bytes).unwrap(),
        ext_bytes,
        "@@//ext:macro's layout".to_string(),
        ChildBinding {
            field: "ext".to_string(),
            target_label: "@@//ext:macro".to_string(),
            interface: Some(ext_iface),
            expected: Some(ext_exp),
        },
    );
    let mut children = Children::new([ext_child]);
    let err = children
        .of_field("XE", "ext", "ext_top", "sky130A")
        .expect_err("unchecked external GDS must be refused");
    assert!(err.contains("unchecked"), "{err}");
}

#[test]
fn of_field_rejects_swapped_interface_and_expectation_pair_from_another_target() {
    use physical_interface_rust_proto::ledare::ConnectForm;

    let bytes = library("inv_pair", 10, "sky130A");
    // Build a completely consistent (iface_b, exp_b) pair belonging to target B.
    let (iface_b, exp_b) =
        checked_iface_for(&bytes, "@@//pkg:target_b", ConnectForm::CONNECT_FORM_ANY_OF);

    // Attach target B's (iface_b, exp_b) pair to a binding whose selected
    // target_label is target A (on identical drawing geometry).
    let swapped_pair = Child::with_binding(
        Tree::decoded(&bytes).unwrap(),
        bytes.clone(),
        "@@//pkg:target_a's layout".to_string(),
        ChildBinding {
            field: "stage".to_string(),
            target_label: "@@//pkg:target_a".to_string(),
            interface: Some(iface_b.clone()),
            expected: Some(exp_b),
        },
    );
    let mut children = Children::new([swapped_pair]);
    let err = children
        .of_field("XA", "stage", "inv_pair", "sky130A")
        .expect_err("swapped (interface, expectation) pair from target_b must be rejected");
    assert!(err.contains("@@//pkg:target_b"), "{err}");
    assert!(err.contains("@@//pkg:target_a"), "{err}");

    // Also reject when only iface_b (no expected) disagrees with binding.target_label.
    let iface_only_wrong = Child::with_binding(
        Tree::decoded(&bytes).unwrap(),
        bytes,
        "@@//pkg:target_a's layout".to_string(),
        ChildBinding {
            field: "stage".to_string(),
            target_label: "@@//pkg:target_a".to_string(),
            interface: Some(iface_b),
            expected: None,
        },
    );
    let mut children = Children::new([iface_only_wrong]);
    let err = children
        .of_field("XA", "stage", "inv_pair", "sky130A")
        .expect_err("interface from target_b must not satisfy binding for target_a");
    assert!(err.contains("@@//pkg:target_b"), "{err}");
    assert!(err.contains("@@//pkg:target_a"), "{err}");
}

#[test]
fn of_field_and_of_module_reject_interface_without_expected_identity() {
    use physical_interface_rust_proto::ledare::ConnectForm;

    let bytes = library("inv_no_exp", 10, "sky130A");
    let (mut mutated_iface, expected) =
        checked_iface_for(&bytes, "@@//pkg:inv", ConnectForm::CONNECT_FORM_ALL_OF);
    // Mutate `can_leave_open` on the checked leaf so any self-derived fallback
    // would have silently accepted the tampered policy.
    mutated_iface.ports[0].can_leave_open = true;

    let without_expected = Child::with_binding(
        Tree::decoded(&bytes).unwrap(),
        bytes.clone(),
        "@@//pkg:inv's layout".to_string(),
        ChildBinding {
            field: "stage".to_string(),
            target_label: "@@//pkg:inv".to_string(),
            interface: Some(mutated_iface),
            expected: None,
        },
    );
    let mut children = Children::new([without_expected]);
    let err = children
        .of_field("XA", "stage", "inv_no_exp", "sky130A")
        .expect_err("PhysicalInterface without ExpectedInterfaceIdentity must be rejected");
    assert!(err.contains("ExpectedInterfaceIdentity"), "{err}");

    let err = children
        .of_module("XA", "inv_no_exp", "sky130A")
        .expect_err("of_module must reject PhysicalInterface without ExpectedInterfaceIdentity");
    assert!(err.contains("ExpectedInterfaceIdentity"), "{err}");

    let without_iface = Child::with_binding(
        Tree::decoded(&bytes).unwrap(),
        bytes,
        "@@//pkg:inv's layout".to_string(),
        ChildBinding {
            field: "stage".to_string(),
            target_label: "@@//pkg:inv".to_string(),
            interface: None,
            expected: Some(expected),
        },
    );
    let mut children = Children::new([without_iface]);
    let err = children
        .of_field("XA", "stage", "inv_no_exp", "sky130A")
        .expect_err("ExpectedInterfaceIdentity without PhysicalInterface must be rejected");
    assert!(err.contains("PhysicalInterface"), "{err}");

    let err = children
        .of_module("XA", "inv_no_exp", "sky130A")
        .expect_err("of_module must reject ExpectedInterfaceIdentity without PhysicalInterface");
    assert!(err.contains("PhysicalInterface"), "{err}");
}

#[test]
fn of_module_and_of_field_reject_mutated_checked_interface_and_stale_pdk_rules() {
    use cell_rust_proto::ledare::{ExternalGds, Pin};
    use physical_interface_rust_proto::ledare::ConnectForm;

    let bytes = library("inv_checked", 10, "sky130A");
    let (iface_valid, exp_valid) =
        checked_iface_for(&bytes, "@@//pkg:inv", ConnectForm::CONNECT_FORM_ALL_OF);

    // 1. Mutate `can_leave_open` while retaining the original ExpectedInterfaceIdentity.
    let mut mutated_iface = iface_valid.clone();
    mutated_iface.ports[0].can_leave_open = true;

    let mutated = Child::with_binding(
        Tree::decoded(&bytes).unwrap(),
        bytes.clone(),
        "@@//pkg:inv's layout".to_string(),
        ChildBinding {
            field: "stage".to_string(),
            target_label: "@@//pkg:inv".to_string(),
            interface: Some(mutated_iface),
            expected: Some(exp_valid.clone()),
        },
    );
    let mut children = Children::new([mutated]);
    let err = children
        .of_field("XA", "stage", "inv_checked", "sky130A")
        .expect_err("of_field must reject mutated checked interface");
    assert!(err.contains("interface_digest"), "{err}");
    let err = children
        .of_module("XA", "inv_checked", "sky130A")
        .expect_err("unqualified of_module must also reject mutated checked interface");
    assert!(err.contains("interface_digest"), "{err}");

    // 2. When two candidates share geometry and one has a mutated interface,
    //    unqualified of_module validates EVERY candidate and rejects it.
    let (iface_a, exp_a) =
        checked_iface_for(&bytes, "@@//pkg:inv_a", ConnectForm::CONNECT_FORM_ALL_OF);
    let good_cand = Child::with_binding(
        Tree::decoded(&bytes).unwrap(),
        bytes.clone(),
        "@@//pkg:inv_a's layout".to_string(),
        ChildBinding {
            field: "a".to_string(),
            target_label: "@@//pkg:inv_a".to_string(),
            interface: Some(iface_a),
            expected: Some(exp_a),
        },
    );
    let (mut bad_b_iface, exp_b) =
        checked_iface_for(&bytes, "@@//pkg:inv_b", ConnectForm::CONNECT_FORM_ALL_OF);
    bad_b_iface.ports[0].can_leave_open = true;
    let bad_cand = Child::with_binding(
        Tree::decoded(&bytes).unwrap(),
        bytes.clone(),
        "@@//pkg:inv_b's layout".to_string(),
        ChildBinding {
            field: "b".to_string(),
            target_label: "@@//pkg:inv_b".to_string(),
            interface: Some(bad_b_iface),
            expected: Some(exp_b),
        },
    );
    let mut mixed_children = Children::new([good_cand, bad_cand]);
    let err = mixed_children
        .of_module("XA", "inv_checked", "sky130A")
        .expect_err("of_module must validate every matching candidate");
    assert!(err.contains("interface_digest"), "{err}");

    // 3. Stale pdk_rules_digest is rejected by both of_field and of_module when
    //    active PDK descriptor digest is configured on Children.
    let valid_child = Child::with_binding(
        Tree::decoded(&bytes).unwrap(),
        bytes.clone(),
        "@@//pkg:inv's layout".to_string(),
        ChildBinding {
            field: "stage".to_string(),
            target_label: "@@//pkg:inv".to_string(),
            interface: Some(iface_valid.clone()),
            expected: Some(exp_valid),
        },
    );
    let mut pdk_checked = Children::new([valid_child]);
    let matching_pdk_digest = iface_valid
        .identity
        .as_option()
        .unwrap()
        .pdk_rules_digest
        .clone();
    pdk_checked.set_pdk_rules_digest(matching_pdk_digest);
    assert_eq!(
        pdk_checked.of_field("XA", "stage", "inv_checked", "sky130A"),
        Ok(0)
    );
    assert_eq!(pdk_checked.of_module("XA", "inv_checked", "sky130A"), Ok(0));

    pdk_checked.set_pdk_rules_digest(physical_interface::sha256_hex(b"modified-pdk"));
    let err = pdk_checked
        .of_field("XA", "stage", "inv_checked", "sky130A")
        .expect_err("of_field must reject stale pdk_rules_digest");
    assert!(err.contains("pdk_rules_digest"), "{err}");
    let err = pdk_checked
        .of_module("XA", "inv_checked", "sky130A")
        .expect_err("of_module must reject stale pdk_rules_digest");
    assert!(err.contains("pdk_rules_digest"), "{err}");

    // 4. Unqualified of_module also refuses ExternalGds projections.
    let ext_lib = Library {
        cells: vec![Cell {
            name: "ext_mod".to_string(),
            body: Some(cell::Body::ExternalGds(Box::new(ExternalGds {
                gds: b"EXT_GDS".to_vec(),
                cell: "ext_mod".to_string(),
                pins: vec![Pin {
                    net: "y".to_string(),
                    layer: "m2".to_string(),
                    rect: buffa::MessageField::some(Rect {
                        x0: 0,
                        y0: 0,
                        x1: 100,
                        y1: 100,
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        top: "ext_mod".to_string(),
        pdk: "sky130A".to_string(),
        ..Default::default()
    };
    let ext_bytes = ext_lib.encode_to_vec();
    let ext_tree = Tree::read(ext_bytes.clone()).unwrap();
    let (ext_iface, _) =
        physical_interface::project_external_gds(&ext_tree, "@@//ext:mod", "sky130A").unwrap();
    let ext_exp = physical_interface::expected_identity_of(&ext_iface).unwrap();
    let ext_child = Child::with_binding(
        Tree::decoded(&ext_bytes).unwrap(),
        ext_bytes,
        "@@//ext:mod's layout".to_string(),
        ChildBinding {
            field: "ext".to_string(),
            target_label: "@@//ext:mod".to_string(),
            interface: Some(ext_iface),
            expected: Some(ext_exp),
        },
    );
    let mut ext_children = Children::new([ext_child]);
    let err = ext_children
        .of_module("XE", "ext_mod", "sky130A")
        .expect_err("unqualified of_module must refuse ExternalGds projection");
    assert!(err.contains("unchecked"), "{err}");
}

#[test]
fn duplicate_bound_child_with_stale_expectation_fails_regardless_of_order() {
    use physical_interface_rust_proto::ledare::ConnectForm;

    let bytes = library("inv_order", 10, "sky130A");
    let (iface, valid_exp) =
        checked_iface_for(&bytes, "@@//pkg:inv", ConnectForm::CONNECT_FORM_ALL_OF);
    let mut stale_exp = valid_exp.clone();
    stale_exp.top_cell = "stale_top".to_string();

    let make_child = |field: &str, expected: Option<ExpectedInterfaceIdentity>| {
        Child::with_binding(
            Tree::decoded(&bytes).unwrap(),
            bytes.clone(),
            "@@//pkg:inv's layout".to_string(),
            ChildBinding {
                field: field.to_string(),
                target_label: "@@//pkg:inv".to_string(),
                interface: Some(iface.clone()),
                expected,
            },
        )
    };

    // Stale expected.top_cell (sharing identical interface_digest) must NOT collapse
    // into the valid entry in either insertion order, for both field-bound and
    // empty-field bindings.
    for stale_first in [true, false] {
        let pair = if stale_first {
            [
                make_child("stage", Some(stale_exp.clone())),
                make_child("stage", Some(valid_exp.clone())),
            ]
        } else {
            [
                make_child("stage", Some(valid_exp.clone())),
                make_child("stage", Some(stale_exp.clone())),
            ]
        };
        let mut children = Children::new(pair);
        let err = children
            .of_field("X1", "stage", "inv_order", "sky130A")
            .expect_err("duplicate with stale expected.top_cell must fail of_field");
        assert!(err.contains("competing bindings"), "{err}");
        let err = children
            .of_module("X1", "inv_order", "sky130A")
            .expect_err("duplicate with stale expected.top_cell must fail of_module");
        assert!(err.contains("stale_top"), "{err}");

        // Empty-field checked duplicate with stale expected.top_cell also fails of_module in both orders.
        let unqual_pair = if stale_first {
            [
                make_child("", Some(stale_exp.clone())),
                make_child("", Some(valid_exp.clone())),
            ]
        } else {
            [
                make_child("", Some(valid_exp.clone())),
                make_child("", Some(stale_exp.clone())),
            ]
        };
        let mut unqual_children = Children::new(unqual_pair);
        assert!(!unqual_children.has_field_bindings());
        let err = unqual_children
            .of_module("X1", "inv_order", "sky130A")
            .expect_err("empty-field duplicate with stale expected.top_cell must fail of_module");
        assert!(err.contains("stale_top"), "{err}");
    }
}

#[test]
fn duplicate_legacy_field_entries_with_differing_diagnostic_source_deduplicate() {
    let bytes = library("inv_legacy_dup", 100, "sky130A");
    let a = Child::with_binding(
        Tree::decoded(&bytes).unwrap(),
        bytes.clone(),
        "@@//a:first".to_string(),
        ChildBinding {
            field: "first".to_string(),
            target_label: "@@//a:first".to_string(),
            interface: None,
            expected: None,
        },
    );
    let b = Child::with_binding(
        Tree::decoded(&bytes).unwrap(),
        bytes,
        "//a:b|c".to_string(),
        ChildBinding {
            field: "first".to_string(),
            target_label: "//a:b|c".to_string(),
            interface: None,
            expected: None,
        },
    );
    let mut children = Children::new([a, b]);
    assert_eq!(
        children.of_field("X1", "first", "inv_legacy_dup", "sky130A"),
        Ok(0)
    );
}

#[test]
fn duplicate_checked_bindings_with_equivalent_region_subdivisions_deduplicate() {
    use physical_interface_rust_proto::ledare::{ConnectForm, RegionSlab, YInterval};

    let bytes = library("inv_subdiv", 100, "sky130A");
    let (mut whole, _) = checked_iface_for(
        &bytes,
        "@@//pkg:inv_subdiv",
        ConnectForm::CONNECT_FORM_ALL_OF,
    );
    whole.outline.as_option_mut().unwrap().x1 = 100;
    whole.outline.as_option_mut().unwrap().y1 = 100;
    whole.ports[0].sites[0]
        .region
        .as_option_mut()
        .unwrap()
        .slabs = vec![RegionSlab {
        x0: 0,
        x1: 100,
        y_intervals: vec![YInterval {
            y0: 0,
            y1: 100,
            ..Default::default()
        }],
        ..Default::default()
    }];
    let expected = physical_interface::expected_identity_of(&whole).unwrap();
    let mut split = whole.clone();
    split.ports[0].sites[0]
        .region
        .as_option_mut()
        .unwrap()
        .slabs = vec![
        RegionSlab {
            x0: 0,
            x1: 40,
            y_intervals: vec![YInterval {
                y0: 0,
                y1: 100,
                ..Default::default()
            }],
            ..Default::default()
        },
        RegionSlab {
            x0: 40,
            x1: 100,
            y_intervals: vec![YInterval {
                y0: 0,
                y1: 100,
                ..Default::default()
            }],
            ..Default::default()
        },
    ];
    assert_eq!(
        expected,
        physical_interface::expected_identity_of(&split).unwrap()
    );

    let a = Child::with_binding(
        Tree::decoded(&bytes).unwrap(),
        bytes.clone(),
        "@@//pkg:inv_subdiv's layout".to_string(),
        ChildBinding {
            field: "first".to_string(),
            target_label: "@@//pkg:inv_subdiv".to_string(),
            interface: Some(whole),
            expected: Some(expected.clone()),
        },
    );
    let b = Child::with_binding(
        Tree::decoded(&bytes).unwrap(),
        bytes,
        "@@//pkg:inv_subdiv's layout".to_string(),
        ChildBinding {
            field: "first".to_string(),
            target_label: "@@//pkg:inv_subdiv".to_string(),
            interface: Some(split),
            expected: Some(expected),
        },
    );
    let mut children = Children::new([a, b]);
    assert_eq!(
        children.of_field("X1", "first", "inv_subdiv", "sky130A"),
        Ok(0)
    );
    assert_eq!(children.of_module("X1", "inv_subdiv", "sky130A"), Ok(0));
}
