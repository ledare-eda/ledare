//! The graph's order on testdata/drawing.txtpb's first request, its native
//! rows testdata/rows.txtpb's with an object of a bound's rectangle added
//! and its module given nets, one twice, on both PDKs: each object's,
//! layer's, net's and shape's place, each frame's, and the holder of shapes
//! drawn before the routing, the smallest object, then the first by its key,
//! then by its name; each the answer that graph_order.py gives on the same
//! request, from a scratch run of it.

use buffa::Message;
use circuit_rust_proto::ledare::Netlist;
use geometry::Rect;
use message_cases_rust_proto::ledare::lowering::MessageCases;
use placing::Expr;

use super::*;

fn runfile(variable: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).expect("an rlocation path");
    std::fs::read(runfiles.rlocation(&path).expect("the file")).expect("its bytes")
}

fn tech(name: &str) -> Tech {
    let pdk = pdk_rust_proto::ledare::Pdk::decode_from_slice(&runfile(&name.to_uppercase()))
        .expect("the descriptor decodes");
    Tech::new(pdk).expect("the rules")
}

/// The written first request, its rows the written rows with `a.copy`, a
/// support of `metal.upper.a`'s rectangle, and its nets x, a, vdd and a.
fn request() -> Request {
    let cases = MessageCases::decode_from_slice(&runfile("MESSAGE_CASES")).expect("the cases");
    let mut request =
        messages::request_of_message(&cases.drawings[0].drawing.first).expect("the request");
    let mut rows = messages::rows_messages::rows_of_message(&cases.rows[0].rows).expect("rows");
    rows.objects.insert(
        "a.copy".to_string(),
        Object {
            rect: Rect::new(-100, 300, 100, 600),
            layers: Vec::new(),
            spaces: Ordered::new(),
            row: "upper".into(),
            role: Some(Role::Support),
            net: "a".into(),
        },
    );
    request.placed.native_rows = Some(rows);
    request.circuit.module.body = Some(module::Body::Netlist(Box::new(Netlist {
        nets: ["x", "a", "vdd", "a"].map(String::from).to_vec(),
        ..Default::default()
    })));
    request
}

fn footprint(owner: &str, layer: &str) -> Footprint {
    let zero = Expr::new("$zero", 0);
    Footprint {
        owner: owner.into(),
        layer: layer.into(),
        net: String::new(),
        x0: zero.clone(),
        y0: zero.clone(),
        x1: zero.clone(),
        y1: zero,
        joins: Default::default(),
        of: Vec::new(),
    }
}

fn native(row: usize, role: usize, edges: Edges, net: usize) -> Key {
    Key::Native((row, role, edges, net))
}

#[test]
fn the_graph_order_places_each_object_layer_and_net() {
    let request = request();
    for (pdk, m1, via1, m2, layers) in [("sky130A", 6, 7, 8, 17), ("gf180mcuD", 4, 5, 6, 15)] {
        let places = places(&request, &request.graph, &tech(pdk));
        let graph: Vec<(&str, usize)> = ["pa", "pb", "v", "u", "w"]
            .iter()
            .map(|n| (*n, places.graph[*n]))
            .collect();
        assert_eq!(
            graph,
            [("pa", 0), ("pb", 1), ("v", 2), ("u", 3), ("w", 4)],
            "{pdk}"
        );
        assert_eq!(places.graph.len(), 5);
        assert_eq!(places.layers.len(), layers, "{pdk}");
        assert_eq!(
            (places.layer("m1"), places.layer("via1"), places.layer("m2")),
            (m1, via1, m2)
        );
        assert_eq!((places.layer("diff"), places.layer("nope")), (0, layers));
        assert_eq!(
            (
                places.net("x"),
                places.net("a"),
                places.net("vdd"),
                places.net("")
            ),
            (0, 3, 2, 3),
            "{pdk}"
        );
        for (name, key) in [
            ("row.upper", native(0, 0, (0, -20, 1000, 780), 3)),
            ("native.upper.rail", native(0, 1, (0, 680, 1000, 780), 2)),
            ("metal.upper.a", native(0, 2, (400, 180, 600, 480), 3)),
            ("native.upper.a.sd.0", native(0, 3, (350, 80, 650, 580), 3)),
            ("keep", native(2, 4, (0, 0, 10, 10), 3)),
            ("a.copy", native(0, 3, (400, 180, 600, 480), 3)),
            ("v", Key::Graph(2)),
            ("w", Key::Graph(4)),
            ("nothing", Key::Other("nothing".into())),
        ] {
            assert_eq!(places.of(name), key, "{pdk} {name}");
        }
        assert_eq!(places.native.len(), 6);
        assert_eq!(places.frames["row.upper"], (-500, 120));
        assert_eq!(places.frames["a.copy"], (-500, 120));
        assert_eq!(places.frames["keep"], (0, 0));
        assert_eq!(places.frames.len(), 6);
        assert_eq!(
            places.shape(&footprint("w", "m2"), None),
            ShapeKey::Routing(Key::Graph(4), m2)
        );
        assert_eq!(
            places.shape(&footprint("v", "via1"), None),
            ShapeKey::Routing(Key::Graph(2), via1)
        );
        let rail = Shape::new("m1", Rect::new(-500, 800, 500, 900), "vdd");
        assert_eq!(
            places.shape(&footprint("native.upper.rail", ""), Some(&rail)),
            ShapeKey::Base(
                native(0, 1, (0, 680, 1000, 780), 2),
                m1,
                (0, 680, 1000, 780),
                2
            )
        );
        let other = Shape::new("poly", Rect::new(0, 0, 5, 5), "zz");
        assert_eq!(
            places.shape(&footprint("other", ""), Some(&other)),
            ShapeKey::Base(Key::Other("other".into()), 2, (0, 0, 5, 5), 3)
        );
    }
}

#[test]
fn a_routing_shape_comes_before_every_shape_drawn_before_it() {
    // As the Python's tuples compare, by their kind first.
    let request = request();
    let places = places(&request, &request.graph, &tech("sky130A"));
    let rail = Shape::new("m1", Rect::new(-500, 800, 500, 900), "vdd");
    let routing = places.shape(&footprint("nothing", "capm_via"), None);
    let base = places.shape(&footprint("pa", ""), Some(&rail));
    assert!(routing < base);
    assert!(Key::Graph(9) < native(0, 0, (0, 0, 0, 0), 0));
    assert!(native(9, 9, (9, 9, 9, 9), 9) < Key::Other(String::new()));
}

#[test]
fn a_shape_drawn_before_the_routing_is_held_by_the_smallest_object() {
    let request = request();
    let rows = request.placed.native_rows.as_ref().expect("rows");
    for pdk in ["sky130A", "gf180mcuD"] {
        let places = places(&request, &request.graph, &tech(pdk));
        for (rect, held) in [
            // metal.upper.a's and a.copy's rectangle, alike in area: the
            // first by its key, a box of metal before a support.
            (Rect::new(-100, 300, 100, 600), "metal.upper.a"),
            (Rect::new(-500, 800, 500, 900), "native.upper.rail"),
            (Rect::new(0, 0, 10, 10), "keep"),
            (Rect::new(1, 1, 2, 2), "keep"),
            (Rect::new(5000, 5000, 5001, 5001), UNHELD),
            (Rect::new(-150, 200, 150, 700), "native.upper.a.sd.0"),
        ] {
            assert_eq!(
                holder(&rows.objects, &rect, &places),
                held,
                "{pdk} {rect:?}"
            );
        }
        // Two objects of one rectangle that no row holds, by their names.
        let mut tied = Ordered::new();
        tied.insert("z".to_string(), Object::of(Rect::new(0, 0, 10, 10)));
        tied.insert("a".to_string(), Object::of(Rect::new(0, 0, 10, 10)));
        tied.insert(
            "row.upper".to_string(),
            rows.objects
                .get(&"row.upper".to_string())
                .expect("a bound")
                .clone(),
        );
        assert_eq!(holder(&tied, &Rect::new(1, 1, 2, 2), &places), "a");
    }
}

#[test]
fn a_request_without_rows_places_no_native_object() {
    let mut request = request();
    request.placed.native_rows = None;
    let places = places(&request, &request.graph, &tech("sky130A"));
    assert!(places.native.is_empty() && places.frames.is_empty());
    assert_eq!(places.of("row.upper"), Key::Other("row.upper".into()));
}

#[test]
fn a_holder_of_any_64_bit_rectangle_is_the_pythons() {
    // Rectangles across all of 64 bits, whose areas pass i128: the
    // Python's choices, from a scratch run of graph_order.py.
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
        assert_eq!(holder(&objects, &rect, &none), held, "{rect:?}");
    }
    // Of the two as large, the first by their native keys.
    let mut native = Places::default();
    native
        .native
        .insert("huge2".into(), (0, 0, (0, 0, 1, 1), 0));
    native.native.insert("huge".into(), (0, 1, (0, 0, 1, 1), 0));
    assert_eq!(
        holder(&objects, &Rect::new(-5, -5, 20, 20), &native),
        "huge2"
    );
}
