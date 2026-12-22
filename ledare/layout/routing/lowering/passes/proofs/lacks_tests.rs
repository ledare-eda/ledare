// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Physical cases derive plate enclosure, rooms and arrays' gaps, and ordered
//! public lack diagnostics.

use failures::{CornerKind, Lack, Lacking};

use crate::testing::request_testing::graph::pin::NativeArea;
use crate::testing::request_testing::pin;
use crate::testing::{Physical, fixed_box, metal, named_lack, names, optional_lack};

use super::*;

#[test]
fn old_cuts_never_authorize_a_join_and_keep_the_selected_array_clearance() {
    let mut scene = Physical::new("gf180mcuD");
    let cut = scene
        .tech
        .pdk()
        .layout
        .cuts
        .iter()
        .find(|c| c.name == "via1")
        .unwrap();
    let (size, space) = (cut.size_nm, cut.space_nm);
    scene.base = vec![Shape::new("via1", Rect::new(0, 0, size, size), "n")];
    // Even a purported pin on the old cut cannot merge it with a routed
    // cut: only conductors carry native joints. Test overlap, just under
    // ordinary cut space, its boundary, then the stronger array boundary.
    scene.graph.nodes.push(pin("p", "p", NativeArea::OFF));
    scene.terminals.insert("p".into(), scene.base[0].clone());
    for (array, same_net) in [(false, true), (true, true), (true, false)] {
        scene.base[0].net = if same_net { "n" } else { "other" }.into();
        let required = if array {
            space + 2 * scene.tech.grid()
        } else {
            space
        };
        if array {
            scene
                .clustered
                .gaps
                .insert("via1".into(), (required, required.into()));
            scene.clustered.before.insert(
                ("v".into(), "via1".into()),
                results::Before {
                    holders: BTreeSet::from([UNHELD.into()]),
                    crowded: false,
                },
            );
        }
        for gap in [-size, required - scene.tech.grid(), required] {
            let f = fixed_box(
                "v",
                "via1",
                "n",
                (size + gap, 0, 2 * size + gap, size),
                &["p"],
            );
            let found = scene.proof(&[f], &[]);
            assert_eq!(
                names(&found),
                optional_lack(gap < required, named_lack("v", "via1", UNHELD))
            );
            if gap < required {
                assert!(matches!(&found[0].1, Lacking::Unseparated(u)
                    if u.one_net == same_net && u.by == if array { By::Array } else { By::None }
                    && u.gap == if array { required } else { 0 }));
            }
        }
    }
}

#[test]
fn an_end_pads_room_keeps_the_grown_plates_space_from_its_own_net() {
    // A gf180mcuD unit, 5 um square, its bottom plate of net b enclosing
    // its top plate by 0.6 um and a leg 0.46 um long below it, whose foot
    // stands where the decks' plate ends, 1.06 um past the top plate. A
    // via's m4 pad of net b stands 1.275 um below the foot, past the
    // capacitor's 1.2 um; the room of the end pads that G13 draws at its
    // cuts reaches nearer, as G13's reading of two cuts side by side did
    // (commit 41121506a's turned units). The proof holds the room as it holds the pad,
    // the plate's own net too: 1.14 um short of it, 1.2 um not.
    let mut scene = Physical::new("gf180mcuD");
    scene.base = vec![
        Shape::new("capm", Rect::new(0, 0, 5000, 5000), "t"),
        Shape::new("m4", Rect::new(-600, -600, 5600, 5600), "b"),
        Shape::new("m4", Rect::new(2360, -1060, 2640, -600), "b"),
    ];
    let foot = -1060;
    let pad = fixed_box(
        "v",
        "m4",
        "b",
        (2050, foot - 1275 - 280, 2950, foot - 1275),
        &[],
    );
    assert_eq!(
        names(&scene.proof(std::slice::from_ref(&pad), &[])),
        Vec::<Lack>::new()
    );
    for (gap, short) in [(1140, true), (1200, false)] {
        let room = fixed_box(
            "v",
            "m4",
            "b",
            (2035, foot - gap - 550, 2965, foot - gap),
            &[],
        );
        let found = scene.proof_with_rooms(std::slice::from_ref(&pad), &[], &[room]);
        assert_eq!(
            names(&found),
            optional_lack(short, named_lack("v", "m4", UNHELD)),
            "a room {gap} nm below the foot"
        );
        if short {
            assert!(matches!(&found[0].1, Lacking::Unseparated(u)
                if u.by == By::BottomPlate && u.gap == 1200));
        }
    }
}

#[test]
fn plate_obstacles_require_enclosure_and_a_bottom_plate_keeps_its_space_from_every_net() {
    let mut scene = Physical::new("sky130A");
    scene.base = vec![Shape::new("capm", Rect::new(0, 0, 2000, 2000), "c")];
    for (layer, r, legal) in [
        ("poly", (500, 500, 1500, 1500), false),
        ("m1", (-500, -500, 2500, 2500), true),
    ] {
        let found = scene.proof(&[fixed_box("route", layer, "n", r, &[])], &[]);
        // The top plate projects onto the route's layer. Straddling the
        // projection is forbidden; enclosing all four edges is permitted.
        assert_eq!(
            names(&found),
            optional_lack(!legal, named_lack("route", layer, UNHELD))
        );
        if !legal {
            assert!(
                matches!(&found[0].1, Lacking::Unseparated(u) if u.by == By::TopPlate && !u.one_net)
            );
        }
    }
    // The bottom plate's m3, 2.99 um square, under sky130A's HugeM (3 um,
    // inclusive), so that no wide metal's space asks more than the plate's.
    scene
        .base
        .push(Shape::new("m3", Rect::new(-495, -495, 2495, 2495), "n"));
    for net in ["n", "other"] {
        for gap in [1200 - scene.tech.grid(), 1200] {
            let f = fixed_box("route", "m3", net, (2495 + gap, 0, 2995 + gap, 500), &[]);
            let found = scene.proof(&[f], &[]);
            // A bottom plate's 1200 nm holds every net's m3 that doesn't
            // touch it, its own net's too, as sky130A's capm.2b_a holds
            // every met3 polygon that doesn't interact with the plate.
            assert_eq!(
                names(&found),
                optional_lack(gap != 1200, named_lack("route", "m3", UNHELD)),
                "{net} at {gap}"
            );
            if gap < 1200 {
                assert!(matches!(&found[0].1, Lacking::Unseparated(u)
                if u.by == By::BottomPlate
                    && u.statement == if net == "n" { "whatever the net" } else { "" }));
            }
        }
    }
    // GF's top metal has different width and space. At a point contact
    // both checks report their own rule, rather than copying one figure.
    let gf = Physical::new("gf180mcuD");
    let found = gf.proof(
        &[
            fixed_box("u", "m5", "n", (0, 0, 1000, 1000), &["j"]),
            fixed_box("v", "m5", "n", (1000, 1000, 2000, 2000), &["j"]),
        ],
        &[],
    );
    assert_eq!(
        found
            .iter()
            .map(|(_, why)| match why {
                Lacking::Corner(c) => (c.kind, c.figure),
                _ => panic!("a corner"),
            })
            .collect::<Vec<_>>(),
        vec![(CornerKind::Space, 460), (CornerKind::Width, 440)]
    );
}

#[test]
fn the_report_names_the_smallest_containing_holder_then_its_native_order_or_name() {
    let mut scene = Physical::new("gf180mcuD");
    scene.base = vec![Shape::new("m1", Rect::new(0, 0, 400, 400), "other")];
    for (name, r) in [
        ("large", Rect::new(-100, -100, 500, 500)),
        ("z", Rect::new(0, 0, 400, 400)),
        ("a", Rect::new(0, 0, 400, 400)),
        ("tiny", Rect::new(0, 0, 100, 100)),
    ] {
        scene.objects.insert(name.into(), Object::of(r));
    }
    let f = metal("route", (0, 0, 400, 400), &[]);
    // tiny cannot contain the shape. a and z tie at 400² < 600², so
    // their names decide unless native places give z the earlier role.
    assert_eq!(
        names(&scene.proof(std::slice::from_ref(&f), &[])),
        vec![named_lack("route", "m1", "a")]
    );
    scene
        .places
        .native
        .insert("z".into(), (0, 2, (0, 0, 400, 400), 0));
    scene
        .places
        .native
        .insert("a".into(), (0, 3, (0, 0, 400, 400), 0));
    assert_eq!(
        names(&scene.proof(&[f], &[])),
        vec![named_lack("route", "m1", "z")]
    );
    // Once the smaller containing candidates are absent, the larger
    // container wins; the tiny non-container still cannot hold the shape.
    let large = scene.objects.get("large").unwrap().clone();
    let tiny = scene.objects.get("tiny").unwrap().clone();
    scene.objects = Ordered::new();
    scene.objects.insert("large".into(), large);
    scene.objects.insert("tiny".into(), tiny);
    assert_eq!(
        names(&scene.proof(&[metal("route", (0, 0, 400, 400), &[])], &[])),
        vec![named_lack("route", "m1", "large")]
    );
    // Without a containing object, an overlapping old shape remains a
    // public lack against existing geometry; completion cannot invent one.
    scene.objects = Ordered::new();
    assert_eq!(
        names(&scene.proof(&[metal("route", (0, 0, 400, 400), &[])], &[])),
        vec![named_lack("route", "m1", UNHELD)]
    );
}

#[test]
fn only_facing_layers_contribute_ordered_lacks_including_contact_and_tap() {
    let mut scene = Physical::new("gf180mcuD");
    let footprints: Vec<_> = [
        ("rail", "m1"),
        ("top", "m2"),
        ("cut", "contact"),
        ("tap", "tap"),
        ("wire", "m1"),
    ]
    .into_iter()
    .map(|(owner, layer)| fixed_box(owner, layer, owner, (0, 0, 400, 400), &[]))
    .collect();
    let found = scene.proof(&footprints, &[]);
    // m1 faces m1; CO.8 spaces a contact from a tap. m2 faces neither
    // m1 nor the contact/tap. List order is the input pair order.
    assert_eq!(
        names(&found),
        vec![
            named_lack("rail", "m1", "wire"),
            Lack {
                second_layer: "tap".into(),
                ..named_lack("cut", "contact", "tap")
            }
        ]
    );
    // Pair the three routed metals against native shapes too: nwell faces none,
    // m1 faces each routed m1, and m2 faces only the routed m2. Native
    // shapes are unnamed here, so their reported owner is UNHELD.
    scene.base = ["m1", "nwell", "m2"]
        .into_iter()
        .map(|layer| Shape::new(layer, Rect::new(0, 0, 400, 400), "native"))
        .collect();
    let mut expected = vec![named_lack("rail", "m1", "wire")];
    expected.extend([
        named_lack("rail", "m1", UNHELD),
        named_lack("top", "m2", UNHELD),
        named_lack("wire", "m1", UNHELD),
    ]);
    let found = scene.proof(
        &[
            footprints[0].clone(),
            footprints[1].clone(),
            footprints[4].clone(),
        ],
        &[],
    );
    assert_eq!(names(&found), expected);
    assert!(
        found[1..]
            .iter()
            .all(|(_, why)| matches!(why, Lacking::Unseparated(u) if !u.one_net))
    );
}
