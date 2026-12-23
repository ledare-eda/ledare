// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of a diagram's ordered lists (ordered_lists.rs): what a list's
//! steps state, when two items further apart take an order of their own, and
//! a step that holds nothing.

use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing::{node, spatial_order::Direction};

use crate::expand::fixtures::{closed, expanded, graph_sites, made};

/// `text` with those of the via labels `vias` that `statements` doesn't name
/// taken off, as a via is labelled only where a statement names it.
fn labelled(text: String, vias: &[&str], statements: &str) -> String {
    let names: Vec<&str> = statements.split(|c: char| !c.is_alphanumeric()).collect();
    (vias.iter())
        .filter(|via| !names.contains(via))
        .fold(text, |text, via| text.replace(&format!("{via} := "), ""))
}

/// The diagram whose lists `statements` are, of one frame:
///
/// - `va`, `vb`, `vc` and `vq`, vias on m2 and m3, on m3 to m5, on m2 to m4
///   and on m3 and m4;
/// - `b`, a column on m5 that lands on m3 twice;
/// - `two`, a track of one wire on m2 and one on m4, neither with metal on
///   m3.
fn diagram(statements: &str) -> String {
    let text = format!(
        "layout(
    frames = [
        frame(
            columns = [
                left_end(pair, ground),
                pa := column(net(\"outn\")),
                b := column(net(\"tail\"), layer = \"m5\"),
                pc := column(net(\"outp\"), layer = \"m4\"),
                right_end(pair, ground),
                d1 := column(net(\"inp\"), layer = \"m5\"),
                d2 := column(net(\"inp\"), layer = \"m5\"),
                q := column(net(\"inn\"), layer = \"m4\"),
            ],
            rows = [
                ta := track(wire(net(\"outn\"), in_order(va := via(pa), contacts(pair)))),
                tb := track(wire(net(\"tail\"), in_order(vb := via(b), contacts(pair)), layer = \"m3\")),
                two := track(
                    wire(net(\"outn\"), contacts(pair), to = \"left\"),
                    wire(net(\"inp\"), d1, d2, layer = \"m4\"),
                ),
                tb2 := track(wire(net(\"tail\"), in_order(b, contacts(pair)), layer = \"m3\")),
                tq := track(wire(net(\"inn\"), vq := via(q), layer = \"m3\", to = \"right\")),
                tc := track(wire(net(\"outp\"), in_order(vc := via(pc), contacts(pair)))),
                pair := row(\"M1 M2\", sd = \"up\"),
                ground := rail(net(\"vss\")),
            ],
        ),
    ],
    statements = [
{statements}    ],
)
"
    );
    labelled(text, &["va", "vb", "vc", "vq"], statements)
}

/// The orders of `expanded`'s graph whose label starts with `word`, but
/// those that the written order binds: each one's label and layers.
fn stated(expanded: &Expanded, word: &str) -> Vec<(String, Vec<String>)> {
    let graph = expanded.graph.as_option().unwrap();
    let mut found: Vec<(String, Vec<String>)> = graph
        .orders
        .iter()
        .filter(|o| !o.own && o.label.starts_with(word))
        .map(|o| (o.label.clone(), o.layers.clone()))
        .collect();
    found.dedup();
    found
}

fn order(label: &str, layers: &[&str]) -> (String, Vec<String>) {
    let layers = layers.iter().map(|l| l.to_string()).collect();
    (label.to_string(), layers)
}

#[test]
fn items_apart_are_ordered_across_a_column_and_not_across_a_via() {
    // `va` and `vc` share m2, which neither `b` nor `vb` has. The via stands
    // at one height, below `va` and above `vc`. The column stands at none, so
    // the list orders `va` and `vc` themselves, though its steps, each of
    // which orders every landing of the column, give their order too.
    let list = "top_to_bottom(va, b, vc)";
    let found = expanded(&diagram(&format!("        {list},\n"))).unwrap();
    closed(&found);
    assert_eq!(
        stated(&found, "top_to_bottom"),
        [
            order(&format!("top_to_bottom(va, b) in {list}"), &["m3"]),
            order(&format!("top_to_bottom(b, vc) in {list}"), &["m3", "m4"]),
            order(&format!("top_to_bottom(va, vc) in {list}"), &["m2"]),
        ]
    );
    let list = "top_to_bottom(va, vb, vc)";
    let found = expanded(&diagram(&format!("        {list},\n"))).unwrap();
    closed(&found);
    assert_eq!(
        stated(&found, "top_to_bottom"),
        [
            order(&format!("top_to_bottom(va, vb) in {list}"), &["m3"]),
            order(&format!("top_to_bottom(vb, vc) in {list}"), &["m3", "m4"]),
        ]
    );
}

/// A column over the middle one of a row's three contacts rises from it, so
/// that its via has metal below the wire's.
#[test]
fn a_column_among_contacts_is_ordered_on_every_metal_that_it_rises_through() {
    for (statement, layers) in [
        ("top_to_bottom(x, h)", &["m2"][..]),
        ("top_to_bottom(c, h)", &["m2"]),
        ("top_to_bottom(x, low)", &["m1"]),
        ("top_to_bottom(x, h, layers = [\"m2\"])", &["m2"]),
    ] {
        let text = format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(tail, ground),
                c := column(net(\"tail\"), layer = \"m4\", centred_on = contact_set(tail, net(\"tail\"))),
                right_end(tail, ground),
                e := column(net(\"tail\"), layer = \"m4\"),
            ],
            rows = [
                t := track(wire(net(\"tail\"), among(contacts(tail), x := via(c)), e, layer = \"m3\")),
                h := track(wire(net(\"outn\"), to = [\"left\", \"right\"])),
                tail := row(\"M0\", sd = \"up\"),
                ground := rail(net(\"vss\")),
                low := track(wire(net(\"outp\"), layer = \"m1\", to = [\"left\", \"right\"])),
            ],
        ),
    ],
    statements = [
        {statement},
    ],
)
"
        );
        let found = expanded(&labelled(text, &["x"], statement)).unwrap();
        closed(&found);
        assert_eq!(
            stated(&found, "top_to_bottom"),
            [order(statement, layers)],
            "{statement}"
        );
    }
}

/// The two wires of `t` join column `c` at one via, which so has metal of
/// both: a list that names the m4 wire orders it on m2 too.
#[test]
fn a_wire_is_ordered_on_the_metal_of_the_other_wires_that_its_column_joins() {
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(pair, ground),
                right_end(pair, ground),
                c := column(net(\"outn\")),
                d := column(net(\"outn\"), layer = \"m4\"),
            ],
            rows = [
                t := track(
                    wire(net(\"outn\"), contacts(pair), c),
                    w := wire(net(\"outn\"), c, d, layer = \"m4\"),
                ),
                h := track(wire(net(\"outp\"), to = [\"left\", \"right\"])),
                pair := row(\"M1 M2\", sd = \"up\"),
                ground := rail(net(\"vss\")),
            ],
        ),
    ],
    statements = [
        top_to_bottom(w, h),
    ],
)
";
    let found = expanded(text).unwrap();
    closed(&found);
    assert_eq!(
        stated(&found, "top_to_bottom"),
        [order("top_to_bottom(w, h)", &["m2"])]
    );
}

#[test]
fn items_apart_are_ordered_across_a_track_of_two_wires() {
    // `va` stands above the track's m2 wire and `vq` below its m4 one, and
    // nothing holds the two wires at one height.
    let list = "top_to_bottom(va, two, vq)";
    let found = expanded(&diagram(&format!("        {list},\n"))).unwrap();
    closed(&found);
    assert_eq!(
        stated(&found, "top_to_bottom"),
        [
            order(&format!("top_to_bottom(va, two) in {list}"), &["m2"]),
            order(&format!("top_to_bottom(two, vq) in {list}"), &["m4"]),
            order(&format!("top_to_bottom(va, vq) in {list}"), &["m3"]),
        ]
    );
}

#[test]
fn a_column_stands_at_one_place_across_and_a_track_does_not() {
    // Left to right a column is what a via is up and down: `va` and `vc`
    // share m2 past `b`, and need no order there.
    let list = "left_to_right(va, b, vc)";
    let found = expanded(&diagram(&format!("        {list},\n"))).unwrap();
    closed(&found);
    assert_eq!(
        stated(&found, "left_to_right"),
        [
            order(&format!("left_to_right(va, b) in {list}"), &["m3"]),
            order(&format!("left_to_right(b, vc) in {list}"), &["m3", "m4"]),
        ]
    );
    let list = "left_to_right(va, two, vq)";
    let found = expanded(&diagram(&format!("        {list},\n"))).unwrap();
    closed(&found);
    assert_eq!(
        stated(&found, "left_to_right").last(),
        Some(&order(&format!("left_to_right(va, vq) in {list}"), &["m3"]))
    );
}

#[test]
fn a_list_of_named_layers_orders_on_those_alone() {
    // On m3 alone, `b` stands between the two.
    let list = "top_to_bottom(va, b, vc, layers = [\"m3\"])";
    let found = expanded(&diagram(&format!("        {list},\n"))).unwrap();
    assert_eq!(
        stated(&found, "top_to_bottom"),
        [
            order(&format!("top_to_bottom(va, b) in {list}"), &["m3"]),
            order(&format!("top_to_bottom(b, vc) in {list}"), &["m3"]),
        ]
    );
}

/// Two frames that the column `c` spans, with `x` a via of another column in
/// the lower one.
fn two_frames(statements: &str) -> String {
    let text = format!(
        "layout(
    frames = [
        frame(
            columns = [
                left_end(tail, first),
                right_end(tail, first),
                c := column(net(\"tail\")),
                e := column(net(\"bias\")),
            ],
            rows = [
                t1 := track(wire(net(\"tail\"), u := via(c), to = \"left\")),
                tail := row(\"M0\", sd = \"up\"),
                first := rail(net(\"vss\")),
            ],
        ),
        frame(
            columns = [
                left_end(pair, second),
                right_end(pair, second),
            ],
            rows = [
                t2 := track(wire(net(\"bias\"), x := via(e), to = \"right\")),
                t3 := track(wire(net(\"tail\"), v := via(c), to = \"right\")),
                pair := row(\"M1 M2\", sd = \"up\"),
                second := rail(net(\"vss\")),
            ],
        ),
    ],
    align = \"top\",
    statements = [
{statements}    ],
)
"
    );
    labelled(text, &["u", "x", "v"], statements)
}

#[test]
fn two_vias_of_one_column_order_it_wherever_they_stand_in_a_list() {
    let refused = expanded(&two_frames("        top_to_bottom(u, x),\n")).unwrap_err();
    assert!(
        refused
            .iter()
            .any(|m| m.contains("whose heights the text doesn't relate")
                && m.contains("write `top_to_bottom(x, y)`")),
        "{refused:?}"
    );
    // Neighbours or not, and on whatever layers.
    for list in [
        "top_to_bottom(u, v)",
        "top_to_bottom(u, x, v)",
        "top_to_bottom(u, x, v, layers = [\"m2\"])",
    ] {
        let found = expanded(&two_frames(&format!("        {list},\n"))).unwrap();
        closed(&found);
        let pieces: Vec<(String, String, String)> = made(&found)
            .segments
            .into_iter()
            .filter(|(name, ..)| name.starts_with("c/"))
            .map(|(_, _, start, end, direction, _)| (start, end, direction))
            .collect();
        assert_eq!(pieces, [("v".into(), "u".into(), "up".into())], "{list}");
        assert!(
            !stated(&found, "top_to_bottom")
                .iter()
                .any(|(label, _)| label.starts_with("top_to_bottom(u, v)")),
            "{list}: the column's own piece holds them"
        );
    }
}

#[test]
fn a_stepped_stack_stands_at_one_height_but_where_the_list_orders_its_lower_via() {
    // `t`'s gate strap escapes across `h`'s m1 wire, so its via stack may
    // step. `p` and `s` share m2 with the stack and m4 past it. A list
    // without `layers` orders the stack's upper via alone, on the track, and
    // one that names m2 its lower one too, which stands where the lowering
    // lifts it.
    let text = |list: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(tail, ground),
                right_end(tail, ground),
                cb := column(net(\"bias\")),
                ch := column(net(\"outn\")),
                cp := column(net(\"outp\"), layer = \"m4\"),
                cs := column(net(\"inp\"), layer = \"m4\"),
            ],
            rows = [
                tp := track(wire(net(\"outp\"), p := via(cp), to = \"right\")),
                tail := row(\"M0\", sd = \"up\"),
                h := track(wire(net(\"outn\"), ch, layer = \"m1\", to = [\"left\", \"right\"])),
                t := track(wire(net(\"bias\"), gate(tail), cb, layer = \"m3\")),
                ts := track(wire(net(\"inp\"), s := via(cs), to = \"right\")),
                ground := rail(net(\"vss\")),
            ],
        ),
    ],
    statements = [
        {list},
    ],
)
"
        )
    };
    let apart = |list: &str| {
        let found = expanded(&text(list)).unwrap();
        closed(&found);
        assert_eq!(graph_sites(&found).len(), 1, "a stepped stack");
        stated(&found, "top_to_bottom")
            .into_iter()
            .filter(|(label, _)| label.starts_with("top_to_bottom(p, s)"))
            .collect::<Vec<_>>()
    };
    assert_eq!(apart("top_to_bottom(p, t, s)"), []);
    let list = "top_to_bottom(p, t, s, layers = [\"m2\", \"m4\"])";
    assert_eq!(
        apart(list),
        [order(&format!("top_to_bottom(p, s) in {list}"), &["m4"])]
    );
}

#[test]
fn a_step_past_a_stepped_stack_holds_by_its_upper_via() {
    // `h` has metal on m1 alone, which only the stacks' free lower vias
    // share with it: the list holds it between the tracks, whose own order
    // on m3 the steps give already, as each stands at one height.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower, ground),
                right_end(upper, lower, ground),
                cb := column(net(\"bias\")),
                ci := column(net(\"inp\")),
            ],
            rows = [
                upper := row(\"M1\", sd = \"up\"),
                t1 := track(wire(net(\"bias\"), gate(lower), cb, layer = \"m3\")),
                h := track(wire(net(\"outn\"), layer = \"m1\", to = [\"left\", \"right\"])),
                t2 := track(wire(net(\"inp\"), gate(upper), ci, layer = \"m3\")),
                lower := row(\"M0\", sd = \"down\"),
                ground := rail(net(\"vss\")),
            ],
        ),
    ],
    statements = [
        top_to_bottom(t1, h, t2),
    ],
)
";
    let found = expanded(text).unwrap();
    closed(&found);
    assert_eq!(graph_sites(&found).len(), 2);
    let list = "top_to_bottom(t1, h, t2)";
    assert_eq!(
        stated(&found, "top_to_bottom"),
        [
            order(&format!("top_to_bottom(t1, h) in {list}"), &[]),
            order(&format!("top_to_bottom(h, t2) in {list}"), &[]),
        ]
    );
}

#[test]
fn a_list_is_recorded_whole_with_what_the_graph_holds_of_each_item() {
    // The graph has no order of `u` and `v`, which the column's pieces hold.
    let text = two_frames("        top_to_bottom(u, x, v, layers = [\"m2\"]),\n");
    let found = expanded(&text).unwrap();
    let [list] = &found.ordered_lists[..] else {
        panic!("{:?}", found.ordered_lists);
    };
    assert_eq!(list.direction, Direction::TOP_TO_BOTTOM);
    assert_eq!(
        &text[list.start as usize..list.end as usize],
        "top_to_bottom(u, x, v, layers = [\"m2\"])"
    );
    assert_eq!(list.layers, ["m2"]);
    let items: Vec<(&str, usize, usize)> = (list.items.iter())
        .map(|i| (i.label.as_str(), i.nodes.len(), i.segments.len()))
        .collect();
    assert_eq!(items, [("u", 1, 0), ("x", 1, 0), ("v", 1, 0)]);
    let graph = found.graph.as_option().unwrap();
    for item in &list.items {
        let via = &item.nodes[0];
        assert!(graph.nodes.iter().any(|n| matches!(&n.kind,
            Some(node::Kind::Via(v)) if v.name == *via)));
    }

    // A column is its nodes and its segments.
    let found = expanded(&diagram("        left_to_right(va, b),\n")).unwrap();
    let list = &found.ordered_lists[0];
    assert_eq!(list.direction, Direction::LEFT_TO_RIGHT);
    assert_eq!(list.items[1].label, "b");
    assert!(list.items[1].nodes.len() > 1 && !list.items[1].segments.is_empty());
}

#[test]
fn a_list_of_a_column_and_contacts_is_recorded_with_each_contact() {
    // `q` stands right of the row and `p` left of it, where they state what holds
    // already.
    let set = "contact_set(pair, net(\"tail\"))";
    for (list, column, at) in [
        (format!("left_to_right({set}, q)"), "q", 0),
        (format!("left_to_right({set}, q, why = \"a, (b\")"), "q", 0),
        (format!("left_to_right(p, {set})"), "p", 1),
    ] {
        let text = diagram(&format!("        {list},\n"))
            .replace(
                "columns = [\n",
                "columns = [\np := column(net(\"inn\"), layer = \"m4\"),\n",
            )
            .replace("via(q), layer", "p, via(q), layer");
        let found = expanded(&text).unwrap();
        let [recorded] = &found.ordered_lists[..] else {
            panic!("{:?}", found.ordered_lists);
        };
        assert_eq!(recorded.direction, Direction::LEFT_TO_RIGHT);
        let labels: Vec<&str> = recorded.items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!((labels[at], labels[1 - at]), (set, column));
        let contacts = &recorded.items[at];
        assert!(contacts.nodes.is_empty() && contacts.segments.is_empty());
        assert!(!contacts.contacts.is_empty());
        assert!((contacts.contacts.iter()).all(|c| c.starts_with("pair.tail.")));
        assert!(!recorded.items[1 - at].nodes.is_empty());
    }
}
