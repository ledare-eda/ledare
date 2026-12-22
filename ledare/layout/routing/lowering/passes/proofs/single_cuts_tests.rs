// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A drawing's connections by one cut against the solve's.

use crate::testing::request_testing;
use crate::testing::request_testing::request;

use super::*;

#[test]
fn drawn_single_cuts_are_checked_against_targets_and_statements() {
    // A hand-made drawing on sky130A: via v's one cut joining a's m1 and
    // m2, via w's two joining b's, as the single-cut pass's targets count v
    // or not, a statement names it, the solve chose two cuts at v, the
    // targets count w, which draws none by one cut, or a statement keeps
    // single cuts on v's net a.
    let mut m = request_testing::first("sky130A");
    m.placed.get_or_insert_default().shapes.clear();
    let req = request(&m);
    let tech = Tech::new(req.rules.clone()).expect("the rules");
    let first_cut = tech.stack("m1", "m2").expect("a stack")[0];
    let cut = tech.pdk().layout.cuts[first_cut].name.clone();
    let mut nodes: Ordered<String, Node> = Ordered::new();
    for name in ["v", "w"] {
        nodes.insert(
            name.into(),
            request_testing::via(name, "m1", "m2", None, None),
        );
    }
    let drawn_shape = |layer: &str, r: (i64, i64, i64, i64), net: &str| {
        Shape::new(layer, Rect::new(r.0, r.1, r.2, r.3), net)
    };
    let shapes: Vec<(String, Shape)> = vec![
        ("v".into(), drawn_shape("m1", (0, 0, 400, 400), "a")),
        ("v".into(), drawn_shape("m2", (0, 0, 400, 400), "a")),
        ("v".into(), drawn_shape(&cut, (100, 100, 250, 250), "a")),
        ("w".into(), drawn_shape("m1", (1000, 0, 1400, 400), "b")),
        ("w".into(), drawn_shape("m2", (1000, 0, 1400, 400), "b")),
        ("w".into(), drawn_shape(&cut, (1100, 100, 1250, 250), "b")),
        ("w".into(), drawn_shape(&cut, (1100, 260, 1250, 390), "b")),
    ];
    let set =
        |items: &[&str]| -> BTreeSet<String> { items.iter().map(|s| s.to_string()).collect() };
    let targets = |items: &[&str]| -> Ordered<String, BTreeSet<String>> {
        let mut found = Ordered::new();
        for v in items {
            found.insert(v.to_string(), set(&[cut.as_str()]));
        }
        found
    };
    type Case<'a> = (
        &'a str,
        Ordered<String, BTreeSet<String>>,
        BTreeSet<String>,
        Vec<(String, Way)>,
    );
    let cases: Vec<Case<'_>> = vec![
        ("counted", targets(&["v"]), set(&[]), vec![]),
        ("not given", targets(&[]), set(&[]), vec![]),
        ("stated", targets(&[]), set(&["v"]), vec![]),
        (
            "two chosen",
            targets(&["v"]),
            set(&[]),
            vec![("v".into(), Way::X)],
        ),
        ("counted none", targets(&["w"]), set(&[]), vec![]),
        ("a stated net", targets(&[]), set(&[]), vec![]),
    ];
    let mut found = Vec::new();
    for (name, targets, stated, chosen) in cases {
        let drawn = Drawn {
            points: Vec::new(),
            shapes: shapes.clone(),
            constraints: 0,
            runs: Vec::new(),
            access_bounds: Vec::new(),
            orders: Vec::new(),
            pins: Vec::new(),
            to_edges: Vec::new(),
            meeting: Vec::new(),
            kept: Vec::new(),
            cuts_kept: Vec::new(),
            vias_found: BTreeSet::new(),
            named_cuts: Vec::new(),
            single_vias: Vec::new(),
            orders_found: Vec::new(),
            end_rooms: Vec::new(),
            discovery: Default::default(),
            objective: Default::default(),
            decided: None,
            decided_points: Vec::new(),
            work: Default::default(),
            // Each via chosen its room of its own, as its report gives it.
            choices: results::Choices {
                rooms: chosen
                    .into_iter()
                    .map(|(via, way)| results::RoomTaken {
                        choice: via.clone(),
                        vias: vec![results::RoomVia {
                            via: via.clone(),
                            net: "a".into(),
                            cuts: set(&[cut.as_str()]),
                        }],
                        way,
                        mode: results::RoomMode::Auto,
                        free: via,
                        stated: false,
                    })
                    .collect(),
                ..Default::default()
            },
        };
        let mut on = req.clone();
        if name == "a stated net" {
            on.stated = vec![statements::Stated::SingleCuts(statements::SingleCuts {
                nets: vec!["a".into()],
                why: "a trade-off".into(),
                at: Vec::new(),
            })];
        }
        let said = match check_single_cuts(&on, &tech, &drawn, &nodes, &targets, &stated) {
            Ok(()) => "ok".to_string(),
            Err(text) => format!("fault: {text}"),
        };
        found.push((name, said));
    }
    // On each metal, v's lone via1 is contained in [0,400]^2, while
    // w's two are in [1000,1400] x [0,400]. Thus the only connection by
    // ONE cut is v/via1. The circuit name pair prefixes every fault.
    // counted: targets={v:via1}, matching the drawing. not given: v is
    // absent from both targets and stated, so name it as unaccounted for.
    // stated: v is exempt. two chosen: Way::X counts zero single cuts at
    // v, but the drawing has via1, hence the counted-none mismatch.
    // counted none: w draws two, contributes no mismatch, but leaves v
    // unaccounted for, exactly as not given. a stated net: net a removes
    // v from the single-cut comparison entirely. Ignoring chosen axes or
    // treating every target as a drawn single would miss these differences.
    let expected: Vec<(&str, String)> = [
    ("counted", "ok"),
    ("not given", "fault: pair: the connections by one cut that the lowering drew aren't those that its solve counted, a fault of the lowering: v (via1), which the single-cut pass didn't give"),
    ("stated", "ok"),
    ("two chosen", "fault: pair: the connections by one cut that the lowering drew aren't those that its solve counted, a fault of the lowering: v: the solve counted none by one cut, the drawing makes via1"),
    ("counted none", "fault: pair: the connections by one cut that the lowering drew aren't those that its solve counted, a fault of the lowering: v (via1), which the single-cut pass didn't give"),
    ("a stated net", "ok"),
    ]
    .iter()
    .map(|(n, t): &(&str, &str)| (*n, t.to_string()))
    .collect();
    assert_eq!(found, expected);
}
