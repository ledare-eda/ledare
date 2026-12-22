// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Physical cases derive native conductor membership: the joints of the
//! shapes drawn before the routing and of the objects.

use failures::{Lack, Lacking};
use graph_order::UNHELD;

use crate::testing::request_testing::graph::pin::NativeArea;
use crate::testing::request_testing::{pin, via};
use crate::testing::{Physical, fixed_box, metal, named_lack, names, request_testing};

use super::*;

#[test]
fn native_identity_follows_touching_metal_and_only_one_routing_hop() {
    let mut scene = Physical::new("gf180mcuD");
    scene.pin("a", Rect::new(100, 100, 300, 300), "n");
    scene.base = vec![
        Shape::new("m1", Rect::new(0, 0, 1000, 400), "n"),
        Shape::new("m1", Rect::new(1000, 0, 1400, 2000), "n"),
    ];
    let gap = scene.tech.space("m1", None).unwrap() - scene.tech.grid();
    let run = metal("run", (100, 100, 1400, 400), &["a", "w"]);
    let pad = metal("w", (600 - gap, 800, 1000 - gap, 1200), &["w"]);
    let fill = metal("fill", (1000 - gap, 800, 1000, 1200), &["w"]);
    // B touches A on x=1000: the run's end w joins B through pin a.
    // The explicit strip covers the pad's entire facing gap to B.
    assert!(scene.proof(&[run.clone(), pad], &[fill]).is_empty());
    // Propagation stops after the run. A pad at a second end x still
    // needs ordinary space from B, despite sharing its net.
    let second = metal("x", (600 - gap, 800, 1000 - gap, 1200), &["x"]);
    let on = fixed_box("on", "m2", "n", (100, 100, 1400, 400), &["w", "x"]);
    let found = scene.proof(&[run, on, second], &[]);
    assert_eq!(names(&found), vec![named_lack("x", "m1", UNHELD)]);
    assert!(matches!(&found[0].1, Lacking::Unseparated(u) if u.one_net));
}

/// Pin a's terminal on A, n's m1 from (0, 0) to (1000, 400); B, n's m1
/// touching A's right edge at x = 1000; another net's m1 touching A's top
/// edge at y = 400; and n's m2 over the whole of A.
fn pin_piece_and_its_neighbours() -> Physical {
    let mut scene = Physical::new("gf180mcuD");
    scene.pin("a", Rect::new(100, 100, 300, 300), "n");
    let a = Rect::new(0, 0, 1000, 400);
    scene.base = vec![
        Shape::new("m1", a, "n"),
        Shape::new("m1", Rect::new(1000, 0, 1400, 2000), "n"),
        Shape::new("m1", Rect::new(0, 400, 1000, 800), "other"),
        Shape::new("m2", a, "n"),
    ];
    scene
}

#[test]
fn a_pins_native_piece_takes_no_metal_of_another_net_or_layer() {
    let scene = pin_piece_and_its_neighbours();
    let joints = native_joints(
        &scene.tech,
        &scene.graph,
        &scene.terminals,
        &[],
        &scene.base,
        &BTreeSet::new(),
    )
    .expect("native conductors");
    // A piece is the shapes of one net on one layer that touch, joined in
    // turn. Pin a's terminal, n's on m1, lies on A, so A's piece joins a;
    // B touches A, of its net and layer, so it is of that piece. The other
    // net's m1 touches A too, but of another net it is a piece of its own,
    // which holds no pin; n's m2 lies over A, but on m2, where no pin's
    // terminal is, it is a piece of its own too.
    let pin_a = BTreeSet::from(["a".to_string()]);
    assert_eq!(
        joints,
        vec![pin_a.clone(), pin_a, BTreeSet::new(), BTreeSet::new()]
    );
}

#[test]
fn metal_over_a_pins_piece_on_another_layer_is_held_apart_from_the_pins_via() {
    let scene = pin_piece_and_its_neighbours();
    // v's m2 pad at pin a, joining a, touching n's m2 over A at x = 1000.
    // That m2 joins no pin (the test above), so the two share no joint and
    // the proof holds them m2's space apart, as two routed shapes of one
    // net: touching, they lack it. Were n's m2 of A's piece through A
    // below it, it would join a, the two would be one conductor, and
    // touching, they would leave no gap to fill and lack nothing. The
    // merged m2, (0, 0) to (1400, 400), has no corner to lack.
    let pad = fixed_box("v", "m2", "n", (1000, 0, 1400, 400), &["a"]);
    let found = scene.proof(&[pad], &[]);
    assert_eq!(names(&found), vec![named_lack("v", "m2", UNHELD)]);
    assert!(matches!(&found[0].1, Lacking::Unseparated(u) if u.one_net));
}

#[test]
fn an_access_landing_can_join_another_native_piece_only_on_its_layer_and_net() {
    use graph_rust_proto::ledare::routing::{NativeAccess, native_access};
    let mut scene = Physical::new("gf180mcuD");
    scene.pin("p", Rect::new(100, 100, 300, 300), "n");
    scene.graph.nodes.push(via("land", "m1", "m2", None, None));
    scene.graph.accesses.push(NativeAccess {
        name: "escape".into(),
        pin: "p".into(),
        landing: "land".into(),
        side: native_access::Side::UP.into(),
        ..Default::default()
    });
    let gap = scene.tech.space("m1", None).unwrap() - scene.tech.grid();
    let landing = metal("land", (1600 - gap, 0, 2000 - gap, 400), &["land"]);
    let bridge = metal("fill", (2000 - gap, 0, 2000, 400), &["land"]);
    for (layer, net, legal) in [
        ("m1", "n", true),
        ("m1", "other", false),
        ("m2", "n", false),
    ] {
        scene.base = vec![
            Shape::new("m1", Rect::new(0, 0, 1000, 400), "n"),
            Shape::new(layer, Rect::new(2000, 0, 2400, 400), net),
        ];
        let mut routed = landing.clone();
        routed.layer = layer.into();
        let mut fill = bridge.clone();
        fill.layer = layer.into();
        let found = scene.proof(&[routed], &[fill]);
        // The escape authorizes a join to all native n/m1 pieces, not to
        // another net or to metal above that layer, even at the same place.
        assert_eq!(
            names(&found),
            if legal {
                vec![]
            } else {
                vec![
                    named_lack("land", layer, UNHELD),
                    named_lack("fill", layer, UNHELD),
                ]
            }
        );
    }
}

#[test]
fn an_access_landing_joins_every_piece_of_its_pins_net_on_its_layer_and_no_other() {
    use graph_rust_proto::ledare::routing::{NativeAccess, native_access};
    // The escape lands pin p, n's on m1, at land. Four shapes are drawn
    // before the routing, apart from each other, so each is a piece of its
    // own: 0, n's m1 holding p; 1, n's m1 holding no pin; 2, other's m1;
    // and 3, n's m2. The landing joins the pieces of p's net on p's layer,
    // 0 and 1, so that the escape's pad there is one conductor with them.
    // Piece 0 also joins p, whose terminal lies on it. Piece 2 is of
    // another net and piece 3 on another layer, so neither joins anything.
    // Landings keyed by layer alone would join piece 2 too; keyed by net
    // alone, piece 3; joining only the pin's own piece would leave out
    // piece 1.
    let mut scene = Physical::new("gf180mcuD");
    scene.pin("p", Rect::new(100, 100, 300, 300), "n");
    scene.graph.nodes.push(via("land", "m1", "m2", None, None));
    scene.graph.accesses.push(NativeAccess {
        name: "escape".into(),
        pin: "p".into(),
        landing: "land".into(),
        side: native_access::Side::UP.into(),
        ..Default::default()
    });
    scene.base = vec![
        Shape::new("m1", Rect::new(0, 0, 1000, 400), "n"),
        Shape::new("m1", Rect::new(3000, 0, 4000, 400), "n"),
        Shape::new("m1", Rect::new(0, 2000, 1000, 2400), "other"),
        Shape::new("m2", Rect::new(3000, 2000, 4000, 2400), "n"),
    ];
    let joints = native_joints(
        &scene.tech,
        &scene.graph,
        &scene.terminals,
        &[],
        &scene.base,
        &BTreeSet::new(),
    )
    .expect("native conductors");
    let joined =
        |names: &[&str]| -> BTreeSet<String> { names.iter().map(|n| n.to_string()).collect() };
    assert_eq!(
        joints,
        vec![
            joined(&["land", "p"]),
            joined(&["land"]),
            joined(&[]),
            joined(&[]),
        ]
    );
}

#[test]
fn a_sites_access_landing_joins_no_piece_of_another_pin_alone() {
    use graph_rust_proto::ledare::routing::{NativeAccess, native_access};
    // Two rows' straps of n facing each other, pieces 0 and 1, holding the
    // pins p and q, each with an access to a landing of its own, and
    // piece 2, n's m1 holding no pin. Of a plain graph, each landing joins
    // every piece of n on m1 (the test above). Of a site's own access
    // (`narrowed`), its landing joins its own pin's piece and a piece of
    // no pin, but not the strap that holds another pin, q's, which the
    // site's escape from p is joined to by nothing but the net: the decide
    // pass keeps its pad apart from that strap.
    let mut scene = Physical::new("gf180mcuD");
    scene.pin("p", Rect::new(100, 100, 300, 300), "n");
    scene.pin("q", Rect::new(100, 3100, 300, 3300), "n");
    for (access, pin, landing, side) in [
        ("from_p", "p", "lp", native_access::Side::UP),
        ("from_q", "q", "lq", native_access::Side::DOWN),
    ] {
        scene.graph.nodes.push(via(landing, "m1", "m2", None, None));
        scene.graph.accesses.push(NativeAccess {
            name: access.into(),
            pin: pin.into(),
            landing: landing.into(),
            side: side.into(),
            ..Default::default()
        });
    }
    scene.base = vec![
        Shape::new("m1", Rect::new(0, 0, 1000, 400), "n"),
        Shape::new("m1", Rect::new(0, 3000, 1000, 3400), "n"),
        Shape::new("m1", Rect::new(3000, 1500, 4000, 1900), "n"),
    ];
    let joined =
        |names: &[&str]| -> BTreeSet<String> { names.iter().map(|n| n.to_string()).collect() };
    let joints = |narrowed: &[&str]| {
        native_joints(
            &scene.tech,
            &scene.graph,
            &scene.terminals,
            &[],
            &scene.base,
            &joined(narrowed),
        )
        .expect("native conductors")
    };
    assert_eq!(
        joints(&[]),
        vec![
            joined(&["lp", "lq", "p"]),
            joined(&["lp", "lq", "q"]),
            joined(&["lp", "lq"]),
        ]
    );
    assert_eq!(
        joints(&["from_p"]),
        vec![
            joined(&["lp", "lq", "p"]),
            joined(&["lq", "q"]),
            joined(&["lp", "lq"]),
        ]
    );
    assert_eq!(
        joints(&["from_p", "from_q"]),
        vec![
            joined(&["lp", "p"]),
            joined(&["lq", "q"]),
            joined(&["lp", "lq"]),
        ]
    );
}

#[test]
fn a_native_fill_does_not_propagate_conductor_identity_to_a_second_hop() {
    let mut scene = Physical::new("gf180mcuD");
    scene.pin("a", Rect::new(3600, 0, 3900, 400), "n");
    scene.pin("c", Rect::new(-800, -2000, -300, -1500), "n");
    let (width, gap) = (
        scene.tech.width("m1").unwrap(),
        scene.tech.space("m1", None).unwrap() - scene.tech.grid(),
    );
    scene.base = vec![Shape::new("m1", Rect::new(0, 0, 4000, 400), "n")];
    let original = vec![
        metal(
            "f",
            (3600, 200, 3600 + width, 400 + gap + width),
            &["a", "n"],
        ),
        metal(
            "g",
            (-gap - width, 400 + gap, 3600 + width, 400 + gap + width),
            &["n", "m"],
        ),
        metal(
            "h",
            (-gap - width, -2000, -gap, 400 + gap + width),
            &["m", "c"],
        ),
    ];
    let mut fill = metal("fill.g", (0, 400, 3600 + width, 400 + gap), &["n", "m"]);
    fill.of = vec!["g".into()];
    let found = scene.proof(&original, &[fill]);
    // f adds n to the piece through a. g shares n; h shares only m, so
    // it remains separate from native metal, despite touching g's fill.
    assert_eq!(
        names(&found),
        vec![
            Lack {
                second_fill: "fill.g".into(),
                ..named_lack("h", "m1", "g")
            },
            named_lack("h", "m1", UNHELD),
        ]
    );
    assert!(matches!(&found[0].1, Lacking::Unfilled(u)
        if u.gap == gap && u.across == Some(gap) && u.fill));
    assert!(matches!(&found[1].1, Lacking::Unseparated(u) if u.one_net));
}

#[test]
fn an_objects_joints_are_its_own_pieces_pins_and_their_accesses_landings() {
    // A pin p on m3 of x, its metal 0 to 400, an access from it whose
    // landing is L, and m3 of x drawn before 2000 to 2400, which touches
    // nothing of p's. An object of x on m3 at p's metal joins p and L; one
    // at the other m3, of x on m3 too but of another piece, joins neither,
    // where every piece of the net on the layer has the landing of an access
    // from a pin of it among its joints (`native_joints`): the proof takes a
    // route as one conductor with an object only where it joins its piece.
    // An object of x at 1000 to 1400, which touches nothing of p's, joins
    // p and L through a bar of x drawn before, 300 to 1100, that overlaps
    // both; one at 1500 to 1900, which a bar of y, 1300 to 1600, touches
    // and joins to that object, joins neither: another net's metal joins no
    // piece of x.
    use request_testing::graph::NativeAccess;
    let graph = request_testing::graph::Graph {
        nodes: vec![
            pin("p", "P", NativeArea::OFF),
            via("L", "m3", "m4", None, None),
        ],
        accesses: vec![NativeAccess {
            name: "access".into(),
            pin: "p".into(),
            landing: "L".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let at = |x0: i64| Rect::new(x0, 0, x0 + 400, 400);
    let mut terminals = Ordered::new();
    terminals.insert("p".to_string(), Shape::new("m3", at(0), "x"));
    let base = [
        Shape::new("m3", at(0), "x"),
        Shape::new("m3", at(2000), "x"),
        Shape::new("m3", Rect::new(300, 100, 1100, 300), "x"),
        Shape::new("m3", Rect::new(1300, 100, 1600, 300), "y"),
    ];
    let mut objects = Ordered::new();
    for (name, x0) in [
        ("near", 0),
        ("far", 2000),
        ("bridged", 1000),
        ("beyond", 1500),
    ] {
        let mut o = Object::of(at(x0));
        o.layers = vec!["m3".into()];
        o.net = "x".into();
        o.spaces.insert("m3".to_string(), 500);
        objects.insert(name.to_string(), o);
    }
    let found = object_joints(&graph, &terminals, &base, &objects);
    let joints = |name: &str| -> Vec<&str> {
        found
            .get(name)
            .expect("its joints")
            .iter()
            .map(String::as_str)
            .collect()
    };
    assert_eq!(joints("near"), ["L", "p"]);
    assert_eq!(joints("bridged"), ["L", "p"]);
    for name in ["far", "beyond"] {
        assert!(joints(name).is_empty(), "{name}: {:?}", joints(name));
    }
}
