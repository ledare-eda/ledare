// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Holder selection compares unsigned areas across the full i64 domain,
//! and a native object of a dotted net is keyed by its whole net.

use super::*;

#[test]
fn a_holder_compares_areas_across_the_full_coordinate_range() {
    // (2^64-1)^2 exceeds i128 but fits u128. The 10x10 object wins
    // wherever it contains the shape; the huge objects otherwise tie by
    // name, until native roles give huge2 the earlier place.
    let (min, max) = (i64::MIN, i64::MAX);
    let mut objects = Ordered::new();
    objects.insert(
        "huge2".to_string(),
        Object::of(Rect::new(min, min, max, max)),
    );
    objects.insert("small".to_string(), Object::of(Rect::new(0, 0, 10, 10)));
    objects.insert(
        "huge".to_string(),
        Object::of(Rect::new(min, min, max, max)),
    );
    let none = Places::default();
    for (rect, held) in [
        (Rect::new(1, 1, 2, 2), "small"),
        (Rect::new(-5, -5, 20, 20), "huge"),
        (Rect::new(min, min, max, max), "huge"),
    ] {
        assert_eq!(holder(&objects, &on("m1", rect), &none), held, "{rect:?}");
    }
    // Of the two as large, the first by their native keys.
    let mut native = Places::default();
    native
        .native
        .insert("huge2".into(), (0, 0, (0, 0, 1, 1), 0));
    native.native.insert("huge".into(), (0, 1, (0, 0, 1, 1), 0));
    assert_eq!(
        holder(&objects, &on("m1", Rect::new(-5, -5, 20, 20)), &native),
        "huge2"
    );
}

#[test]
fn an_object_of_no_layer_holds_no_shape_though_it_comes_first() {
    // A row of cells' bound that stands for no layer, and
    // its cell's m3 plate, one rectangle: the bound comes first by its
    // native key, but stands for no layer, so the plate's object holds the
    // plate's shape; an ordinary bound there holds it.
    let rect = Rect::new(0, 0, 4000, 4000);
    let mut native = Places::default();
    native.native.insert(
        "row.cells".into(),
        (0, role_place(Some(Role::Bound)), (0, 0, 4000, 4000), 0),
    );
    native.native.insert(
        "metal.cells.X1.0".into(),
        (0, role_place(Some(Role::Metal)), (0, 0, 4000, 4000), 0),
    );
    for (no_layers, held) in [(true, "metal.cells.X1.0"), (false, "row.cells")] {
        let mut objects = Ordered::new();
        objects.insert(
            "row.cells".to_string(),
            Object {
                role: Some(Role::Bound),
                row: "cells".into(),
                no_layers,
                ..Object::of(rect)
            },
        );
        objects.insert(
            "metal.cells.X1.0".to_string(),
            Object {
                layers: vec!["m3".into()],
                ..metal("cells", "y", rect)
            },
        );
        assert_eq!(
            holder(&objects, &on("m3", rect), &native),
            held,
            "{no_layers}"
        );
    }
    // Alone, it holds nothing.
    let mut alone = Ordered::new();
    alone.insert(
        "row.cells".to_string(),
        Object {
            no_layers: true,
            ..Object::of(rect)
        },
    );
    assert_eq!(holder(&alone, &on("m3", rect), &native), UNHELD);
}

#[test]
fn an_object_holds_only_the_shapes_of_its_own_layers() {
    // A cell's two pins of one port at one rectangle, on m2 and on m3, and
    // the row's bound of the cell's other layers around them: each plate is
    // held by the object of its own layer, whichever comes first by name or
    // key, and a via there by the bound, which stands for the cuts. A shape
    // of a layer that none stands for is held by none.
    let plate = Rect::new(0, 0, 4000, 4000);
    let mut native = Places::default();
    native.native.insert(
        "row.cells".into(),
        (0, role_place(Some(Role::Bound)), (0, 0, 5000, 5000), 0),
    );
    for (k, object) in ["metal.cells.X4.0", "metal.cells.X4.1"].iter().enumerate() {
        native.native.insert(
            (*object).into(),
            (0, role_place(Some(Role::Metal)), (0, 0, 4000, 4000), k),
        );
    }
    let mut objects = Ordered::new();
    objects.insert(
        "row.cells".to_string(),
        Object {
            role: Some(Role::Bound),
            row: "cells".into(),
            layers: vec!["m1".into(), "via2".into(), "via3".into()],
            ..Object::of(Rect::new(0, 0, 5000, 5000))
        },
    );
    for (object, layer) in [("metal.cells.X4.0", "m2"), ("metal.cells.X4.1", "m3")] {
        objects.insert(
            object.to_string(),
            Object {
                layers: vec![layer.into()],
                ..metal("cells", "a", plate)
            },
        );
    }
    for (layer, held) in [
        ("m2", "metal.cells.X4.0"),
        ("m3", "metal.cells.X4.1"),
        ("via2", "row.cells"),
        ("m4", UNHELD),
    ] {
        assert_eq!(
            holder(&objects, &on(layer, plate), &native),
            held,
            "{layer}"
        );
    }
    // An object that lists no layers stands for every layer, and holds
    // each where it is the smallest.
    objects.insert("any".to_string(), Object::of(plate));
    assert_eq!(holder(&objects, &on("m4", plate), &native), "any");
}

/// A shape on `layer` at `rect`, of no net.
fn on(layer: &str, rect: Rect) -> Shape {
    Shape::new(layer, rect, "")
}

/// The gf180mcuD rules, whose cuts give the layers' places.
fn tech() -> Tech {
    use buffa::Message;
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("GF180MCUD").expect("an rlocation path");
    let file = runfiles.rlocation(&path).expect("the descriptor");
    let bytes = std::fs::read(file).expect("its bytes");
    let pdk = pdk_rust_proto::ledare::Pdk::decode_from_slice(&bytes).expect("a descriptor");
    Tech::new(pdk).expect("the rules")
}

/// A native row's object: a box of `net`'s m1 metal in row `row` at `rect`.
fn metal(row: &str, net: &str, rect: Rect) -> Object {
    Object {
        rect,
        layers: vec!["m1".into()],
        spaces: Ordered::new(),
        row: row.into(),
        role: Some(Role::Metal),
        net: net.into(),
        no_layers: false,
        crosses: Vec::new(),
        net_spaces: Ordered::new(),
    }
}

/// A row of one frame, `name`, at `offset`, holding no contacts.
fn row(name: &str, offset: i64) -> lowered_rows::Row {
    lowered_rows::Row {
        name: name.into(),
        offset,
        envelope: Rect::new(0, offset, 2000, offset + 1000),
        frame: String::new(),
        rail: None,
        contacts: Vec::new(),
        clearance: 0,
    }
}

/// A request whose schematic's nets are `nets` and whose native rows are
/// `rows`, holding `objects`, the graph empty.
fn native_request(
    nets: &[&str],
    rows: Vec<lowered_rows::Row>,
    objects: Ordered<String, Object>,
) -> Request {
    use circuit_rust_proto::ledare::{Module, Netlist};
    let netlist = Netlist {
        nets: nets.iter().map(|n| n.to_string()).collect(),
        ..Default::default()
    };
    Request {
        rules: Default::default(),
        circuit: request::Circuit {
            name: "dotted".into(),
            module: Module {
                name: "dotted".into(),
                body: Some(module::Body::Netlist(Box::new(netlist))),
                ..Default::default()
            },
            edges: Ordered::new(),
            cut: false,
        },
        stated: Vec::new(),
        placed: request::Placed {
            shapes: Vec::new(),
            extent: None,
            abutting: Default::default(),
            pin_positions: Ordered::new(),
            matched_terminals: Default::default(),
            frozen: false,
            native_rows: Some(Rows {
                rows,
                frames: Vec::new(),
                pins: Ordered::new(),
                objects,
                anchors: Ordered::new(),
                owners: Ordered::new(),
                edges: Ordered::new(),
                reaches: Vec::new(),
                stepped: Vec::new(),
                least: Vec::new(),
                beyond: Vec::new(),
                stated: Vec::new(),
                frame_gaps: Vec::new(),
                align: None,
                shapes: Vec::new(),
                matched_groups: Vec::new(),
                placed_channels: Vec::new(),
            }),
        },
        graph: Graph::default(),
        pins: Ordered::new(),
        objects: None,
        widen: false,
        completion: request::Rule::Rule,
    }
}

#[test]
fn a_native_object_of_a_dotted_net_is_keyed_by_its_whole_nets_place() {
    // Net names may hold dots. Row loads, the second from the top, below
    // taps, at offset 2000, holds two boxes of m1 metal at one rectangle,
    // one of a.b's and one of z's, as a resistor row from a.b to z and
    // back draws them. The schematic's nets, sorted: a.b, vss, z.
    let at = Rect::new(100, 2100, 300, 2500);
    let mut objects = Ordered::new();
    objects.insert("metal.loads.a.b".to_string(), metal("loads", "a.b", at));
    objects.insert("metal.loads.z".to_string(), metal("loads", "z", at));
    let request = native_request(
        &["a.b", "vss", "z"],
        vec![row("taps", 3000), row("loads", 2000)],
        objects.clone(),
    );
    let places = places(&request, &Graph::default(), &tech());
    // Each key: its row's place, loads 1 after taps 0; a box of metal's
    // role, 2 after the bound's 0 and the rail's 1; its rectangle less its
    // frame's place, (0, 2000) where no frame is named, so (100, 100, 300,
    // 500); and its whole net's place among the nets, a.b 0 and z 2. Keyed
    // by the part after a.b's last dot, b, which is no net, a.b's would be
    // 3, the place after every net's, and it would follow z's.
    let frame = (100, 100, 300, 500);
    assert_eq!(places.native["metal.loads.a.b"], (1, 2, frame, 0));
    assert_eq!(places.native["metal.loads.z"], (1, 2, frame, 2));
    // So the graph's order takes a.b's box first, the two alike but for
    // their nets, and of the two as small that contain a shape there, the
    // holder is a.b's.
    assert!(places.of("metal.loads.a.b") < places.of("metal.loads.z"));
    assert_eq!(
        holder(
            &objects,
            &on("m1", Rect::new(150, 2200, 250, 2400)),
            &places
        ),
        "metal.loads.a.b"
    );
}
