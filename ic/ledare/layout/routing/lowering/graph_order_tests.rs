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
                stated: Vec::new(),
                frame_gaps: Vec::new(),
                align: None,
                shapes: Vec::new(),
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
        holder(&objects, &Rect::new(150, 2200, 250, 2400), &places),
        "metal.loads.a.b"
    );
}
