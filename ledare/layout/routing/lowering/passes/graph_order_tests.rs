// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Holder selection compares unsigned areas across the full i64 domain,
//! and a native object of a dotted net is keyed by its whole net.

use super::*;

thread_local! {
    /// The objects that the holders read of a shape's layer and of every
    /// layer, each reading of each counted (`Holders::holder`).
    pub(super) static READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The holder of `shape` among `objects`, as the holders of `objects` find
/// it.
fn holder(objects: &Ordered<String, Object>, shape: &Shape, places: &Places) -> String {
    Holders::of(objects, places).holder(shape).to_string()
}

/// [`holder`] as it read every object for a shape: the reference that the
/// holders are held to.
fn holder_of_every_object(
    objects: &Ordered<String, Object>,
    shape: &Shape,
    places: &Places,
) -> String {
    let rect = &shape.rect;
    objects
        .iter()
        .filter(|(_, o)| {
            let b = &o.rect;
            let of_layer = o.layers.is_empty() || o.layers.contains(&shape.layer);
            !o.no_layers
                && of_layer
                && b.x0 <= rect.x0
                && b.y0 <= rect.y0
                && b.x1 >= rect.x1
                && b.y1 >= rect.y1
        })
        .map(|(name, o)| {
            let b = &o.rect;
            let span = |low: i64, high: i64| (i128::from(high) - i128::from(low)).unsigned_abs();
            let area = span(b.x0, b.x1) * span(b.y0, b.y1);
            (area, places.of(name), name)
        })
        .min()
        .map_or_else(|| UNHELD.to_string(), |(_, _, name)| name.clone())
}

/// A deterministic stream of numbers, for the objects and shapes that a
/// test generates.
struct Stream(u64);

impl Stream {
    /// The next number from 0 up to `n`, not `n`.
    fn below(&mut self, n: i64) -> i64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        i64::try_from((self.0 >> 33) % u64::try_from(n).unwrap()).unwrap()
    }
}

#[test]
fn the_holders_find_the_holder_that_reading_every_object_finds() {
    // Objects of one layer, of several, of every layer and of none, small
    // ones, ones as wide as a row and ones of the same rectangle, some
    // keyed as native objects and some as the graph's; and shapes of each
    // layer, of a layer that no object lists and of no layer, inside them,
    // across their edges and apart: each shape's holder is the one that
    // reading every object for it finds.
    let layers = ["m1", "m2", "m3", "via1", "capm"];
    let mut stream = Stream(7);
    let (mut held, mut unheld) = (0, 0);
    for case in 0..200 {
        let rect = |stream: &mut Stream| -> Rect {
            let wide = match stream.below(6) {
                0 => 0,
                1 => 1 + stream.below(20),
                2 => 1 + stream.below(40_000),
                _ => 1 + stream.below(2_000),
            };
            let tall = match stream.below(5) {
                0 => 0,
                1 => 1 + stream.below(20_000),
                _ => 1 + stream.below(2_000),
            };
            let x0 = stream.below(8_000) - 4_000;
            let y0 = stream.below(8_000) - 4_000;
            Rect::new(x0, y0, x0 + wide, y0 + tall)
        };
        let mut objects = Ordered::new();
        let mut places = Places::default();
        let mut rects = Vec::new();
        for k in 0..stream.below(60) {
            // One in five stands where an earlier one does, so that their
            // keys and names tell them apart.
            let at = if rects.is_empty() || stream.below(5) > 0 {
                rect(&mut stream)
            } else {
                rects[usize::try_from(stream.below(i64::try_from(rects.len()).unwrap())).unwrap()]
            };
            rects.push(at);
            let listed: Vec<String> = match stream.below(7) {
                0 => Vec::new(),
                1 => vec!["m1".into(), "m3".into(), "m1".into()],
                2 => vec![String::new(), "m2".into()],
                _ => vec![layers[usize::try_from(stream.below(5)).unwrap()].to_string()],
            };
            let name = format!("o{k}");
            match stream.below(4) {
                0 => {
                    let place = usize::try_from(stream.below(4)).unwrap();
                    places
                        .native
                        .insert(name.clone(), (0, place, (0, 0, 1, 1), 0));
                }
                1 => {
                    let place = usize::try_from(stream.below(4)).unwrap();
                    places.graph.insert(name.clone(), place);
                }
                _ => {}
            }
            objects.insert(
                name,
                Object {
                    layers: listed,
                    no_layers: stream.below(8) == 0,
                    ..Object::of(at)
                },
            );
        }
        let holders = Holders::of(&objects, &places);
        for _ in 0..40 {
            let layer = match stream.below(8) {
                0 => "poly",
                1 => "",
                k => layers[usize::try_from(k % 5).unwrap()],
            };
            // Half of the shapes within an object, so that some are held.
            let at = if rects.is_empty() || stream.below(2) == 0 {
                rect(&mut stream)
            } else {
                let o = rects
                    [usize::try_from(stream.below(i64::try_from(rects.len()).unwrap())).unwrap()];
                let inset = |low: i64, high: i64, stream: &mut Stream| {
                    let a = low + stream.below(high - low + 1);
                    (a, a + stream.below(high - a + 1))
                };
                let (x0, x1) = inset(o.x0, o.x1, &mut stream);
                let (y0, y1) = inset(o.y0, o.y1, &mut stream);
                Rect::new(x0, y0, x1, y1)
            };
            let shape = on(layer, at);
            let found = holders.holder(&shape);
            assert_eq!(
                found,
                holder_of_every_object(&objects, &shape, &places),
                "case {case}: {shape:?}"
            );
            if found == UNHELD {
                unheld += 1;
            } else {
                held += 1;
            }
        }
    }
    assert!(held > 1500 && unheld > 1500, "{held} held, {unheld} unheld");
}

#[test]
fn the_holders_find_the_holder_that_reading_every_object_finds_at_the_edges() {
    // An object holds a shape whose edges are its own, and none a nm past
    // one; ends that run backwards, the shape's and the object's, hold as
    // reading every object holds them; and so across the whole of 64 bits.
    let (min, max) = (i64::MIN, i64::MAX);
    let object = |rect: Rect| {
        let mut objects = Ordered::new();
        objects.insert("o".to_string(), Object::of(rect));
        objects
    };
    let none = Places::default();
    let cases = [
        // The object's own rectangle, a point of it, and its corners.
        (Rect::new(0, 0, 100, 100), Rect::new(0, 0, 100, 100), true),
        (Rect::new(0, 0, 100, 100), Rect::new(0, 0, 0, 0), true),
        (
            Rect::new(0, 0, 100, 100),
            Rect::new(100, 100, 100, 100),
            true,
        ),
        // A nm past each side.
        (Rect::new(0, 0, 100, 100), Rect::new(-1, 0, 100, 100), false),
        (Rect::new(0, 0, 100, 100), Rect::new(0, 0, 101, 100), false),
        (Rect::new(0, 0, 100, 100), Rect::new(0, -1, 100, 100), false),
        (Rect::new(0, 0, 100, 100), Rect::new(0, 0, 100, 101), false),
        // Beside it, edge to edge, and apart.
        (
            Rect::new(0, 0, 100, 100),
            Rect::new(100, 0, 200, 100),
            false,
        ),
        (
            Rect::new(0, 0, 100, 100),
            Rect::new(500, 0, 600, 100),
            false,
        ),
        // A shape whose ends across run backwards: held where its start
        // is no sooner than the object's and its end no later, as the
        // comparisons read them.
        (Rect::new(0, 0, 100, 100), Rect::new(60, 0, 40, 100), true),
        (Rect::new(50, 0, 100, 100), Rect::new(60, 0, 40, 100), true),
        (Rect::new(70, 0, 100, 100), Rect::new(60, 0, 40, 100), false),
        (Rect::new(0, 0, 30, 100), Rect::new(60, 0, 40, 100), false),
        // An object whose ends run backwards holds what lies between them
        // the other way.
        (Rect::new(40, 0, 60, 100), Rect::new(50, 0, 50, 100), true),
        (Rect::new(60, 0, 40, 100), Rect::new(50, 0, 50, 100), false),
        (Rect::new(60, 0, 40, 100), Rect::new(60, 0, 40, 100), true),
        (Rect::new(60, 0, 40, 100), Rect::new(70, 0, 30, 100), true),
        // The whole of 64 bits, and its ends.
        (
            Rect::new(min, min, max, max),
            Rect::new(min, min, max, max),
            true,
        ),
        (
            Rect::new(min, min, max, max),
            Rect::new(max, max, max, max),
            true,
        ),
        (
            Rect::new(min, min, max, max),
            Rect::new(min, min, min, min),
            true,
        ),
        (
            Rect::new(min, 0, min, 100),
            Rect::new(min, 0, min, 100),
            true,
        ),
        (
            Rect::new(max, 0, max, 100),
            Rect::new(max, 0, max, 100),
            true,
        ),
        (
            Rect::new(min + 1, 0, max, 100),
            Rect::new(min, 0, max, 100),
            false,
        ),
        (
            Rect::new(min, 0, max - 1, 100),
            Rect::new(min, 0, max, 100),
            false,
        ),
        (
            Rect::new(max, 0, min, 100),
            Rect::new(max, 0, min, 100),
            true,
        ),
    ];
    for (k, (of, shape, held)) in cases.iter().enumerate() {
        let objects = object(*of);
        let shape = on("m1", *shape);
        let found = holder(&objects, &shape, &none);
        assert_eq!(
            found,
            holder_of_every_object(&objects, &shape, &none),
            "case {k}"
        );
        assert_eq!(found != UNHELD, *held, "case {k}");
    }
}

#[test]
fn an_object_that_lists_a_layer_twice_holds_a_shape_whose_ends_run_backwards_up() {
    // An object that lists the layer of no name, twice, its ends running
    // backwards up, and a shape whose ends run backwards up past them: the
    // object holds the shape of no layer, as the comparisons read their
    // ends, and none of m1, as reading every object answers.
    let mut objects = Ordered::new();
    objects.insert(
        "twice".to_string(),
        Object {
            layers: vec![String::new(), String::new()],
            ..Object::of(Rect::new(0, 3, 10, 1))
        },
    );
    let none = Places::default();
    let at = Rect::new(2, 4, 8, 0);
    for (layer, held) in [("", "twice"), ("m1", UNHELD)] {
        let shape = on(layer, at);
        assert_eq!(holder(&objects, &shape, &none), held, "{layer:?}");
        assert_eq!(
            holder_of_every_object(&objects, &shape, &none),
            held,
            "{layer:?}"
        );
    }
    // And ends that run backwards up alone, the shape's, the object's and
    // both, as those across do.
    let cases = [
        (Rect::new(0, 0, 100, 100), Rect::new(0, 60, 100, 40), true),
        (Rect::new(0, 50, 100, 100), Rect::new(0, 60, 100, 40), true),
        (Rect::new(0, 70, 100, 100), Rect::new(0, 60, 100, 40), false),
        (Rect::new(0, 60, 100, 40), Rect::new(0, 50, 100, 50), false),
        (Rect::new(0, 60, 100, 40), Rect::new(0, 70, 100, 30), true),
    ];
    for (k, (of, shape, held)) in cases.iter().enumerate() {
        let mut objects = Ordered::new();
        objects.insert("o".to_string(), Object::of(*of));
        let shape = on("m1", *shape);
        let found = holder(&objects, &shape, &none);
        assert_eq!(
            found,
            holder_of_every_object(&objects, &shape, &none),
            "case {k}"
        );
        assert_eq!(found != UNHELD, *held, "case {k}");
    }
}

#[test]
fn the_objects_are_kept_when_the_first_shape_asks() {
    // The holders of a set of objects keep nothing of them until a shape
    // asks for its holder: a reader with no shape to ask of, as the array
    // rule's where no cut is drawn before the routing, reads no object.
    let mut objects = Ordered::new();
    objects.insert("o".to_string(), Object::of(Rect::new(0, 0, 100, 100)));
    let none = Places::default();
    let holders = Holders::of(&objects, &none);
    assert!(holders.kept.get().is_none());
    assert_eq!(holders.holder(&on("m1", Rect::new(10, 10, 20, 20))), "o");
    assert!(holders.kept.get().is_some());
    // No object at all holds nothing.
    let empty = Ordered::new();
    assert_eq!(
        Holders::of(&empty, &none).holder(&on("m1", Rect::new(0, 0, 1, 1))),
        UNHELD
    );
}

#[test]
fn a_shape_reads_the_objects_of_its_layer_across_it_alone() {
    // A layout that places blocks: forty by forty squares of m1, each an
    // object, and as many of m2 where they stand, in a row's bound of the
    // layers below and a box of every layer. A shape in a square of m1
    // reads the box and the forty squares of m1 of its column, where
    // reading every object read
    // 3,202; one of a layer that only the bound lists reads the bound and
    // the box of every layer, which holds it, the first of the two by name;
    // one of a layer that none lists, the box alone.
    let mut objects = Ordered::new();
    objects.insert(
        "row.cells".to_string(),
        Object {
            layers: vec!["poly".into()],
            ..Object::of(Rect::new(0, 0, 16_000, 16_000))
        },
    );
    objects.insert(
        "box".to_string(),
        Object::of(Rect::new(0, 0, 16_000, 16_000)),
    );
    for row in 0..40 {
        for column in 0..40 {
            let (x, y) = (400 * column, 400 * row);
            for layer in ["m1", "m2"] {
                objects.insert(
                    format!("{layer}.{row}.{column}"),
                    Object {
                        layers: vec![layer.into()],
                        ..Object::of(Rect::new(x, y, x + 100, y + 100))
                    },
                );
            }
        }
    }
    let none = Places::default();
    let holders = Holders::of(&objects, &none);
    let read = |shape: &Shape| -> (String, usize) {
        let before = READ.with(std::cell::Cell::get);
        let found = holders.holder(shape).to_string();
        (found, READ.with(std::cell::Cell::get) - before)
    };
    let inside = Rect::new(2_810, 5_220, 2_890, 5_280);
    assert_eq!(read(&on("m1", inside)), ("m1.13.7".to_string(), 41));
    assert_eq!(read(&on("m2", inside)), ("m2.13.7".to_string(), 41));
    assert_eq!(read(&on("poly", inside)), ("box".to_string(), 2));
    assert_eq!(read(&on("via1", inside)), ("box".to_string(), 1));
    // Between two columns, further from either than the squares' class
    // of lengths reaches (below 128 nm), a shape of m1 reads the box alone,
    // which holds it.
    let between = Rect::new(3_010, 5_220, 3_090, 5_280);
    assert_eq!(read(&on("m1", between)), ("box".to_string(), 1));
    for shape in [on("m1", inside), on("poly", inside), on("m1", between)] {
        assert_eq!(
            holders.holder(&shape),
            holder_of_every_object(&objects, &shape, &none)
        );
    }
}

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
        markers: Vec::new(),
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
                marker_bounds: Vec::new(),
                viewed: Ordered::default(),
                stated: Vec::new(),
                frame_gaps: Vec::new(),
                align: None,
                shapes: Vec::new(),
                matched_groups: Vec::new(),
                placed_channels: Vec::new(),
            }),
            bound_lines: Vec::new(),
        },
        graph: Graph::default(),
        pins: Ordered::new(),
        objects: None,
        widen: false,
        completion: request::Rule::Rule,
        parts: Default::default(),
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
