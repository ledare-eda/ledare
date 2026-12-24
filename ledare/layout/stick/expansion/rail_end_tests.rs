// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of a strap's landing on a rail's end over the rail's metal taken on
//! to a column (rail_end.rs): its site, its alternatives, their names in the
//! orders, and their images under the symmetry statements.

use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing::node;

use crate::expand::fixtures::{closed, expanded, graph_sites, order_labels};

/// The names of `site`'s alternatives.
fn alternative_names(site: &graph_rust_proto::ledare::routing::Site) -> Vec<&str> {
    site.alternatives.iter().map(|a| a.name.as_str()).collect()
}

/// The kind of the graph's node `name`, of `expanded`: "via", "junction",
/// "pin" or "boundary", with its layer, its top's for a via; none where the
/// graph holds none.
fn node_kind(expanded: &Expanded, name: &str) -> Option<(&'static str, String)> {
    let graph = expanded.graph.as_option().expect("a graph");
    graph.nodes.iter().find_map(|n| match &n.kind {
        Some(node::Kind::Via(v)) if v.name == name => Some(("via", v.top.clone())),
        Some(node::Kind::Junction(j)) if j.name == name => Some(("junction", j.layer.clone())),
        Some(node::Kind::Pin(p)) if p.name == name => Some(("pin", String::new())),
        Some(node::Kind::Boundary(b)) if b.name == name => Some(("boundary", b.layer.clone())),
        _ => None,
    })
}

/// Whether the graph of `expanded` holds the segment `name`.
fn has_segment(expanded: &Expanded, name: &str) -> bool {
    let graph = expanded.graph.as_option().expect("a graph");
    graph.segments.iter().any(|s| s.name == name)
}

/// Sol's re-review of #301: a rail `g` taken on beyond its left end to `v`,
/// and a strap on `strap` from another column `u` to `g`, landing on its
/// left end, the columns on `column`, `options` of `v`'s join on `g` and
/// `to` written in `g`'s options.
fn one_rail(column: &str, strap: &str, join: &str, to: &str) -> String {
    format!(
        "layout(
    frames = [
        frame(
            columns = [
                u := column(net(\"vss\"), layer = \"{column}\", to = \"top\"),
                v := column(net(\"vss\"), layer = \"{column}\", to = \"top\"),
                left_end(n, g),
                right_end(n, g),
            ],
            rows = [
                n := row(\"M0\", sd = \"down\"),
                g := rail(net(\"vss\"), contacts(n), {join}{to}),
            ],
        ),
    ],
    straps = [strap(net(\"vss\"), u, g, layer = \"{strap}\")],
)
"
    )
}

#[test]
fn a_straps_landing_over_a_rail_taken_on_is_a_site_of_its_column() {
    // `v` on m2 under a strap on m3: the text's pieces, or `v` on the
    // strap by a via up from m2 at its station, which is a junction on m2
    // that `v`'s own segment keeps ending at.
    let found = expanded(&one_rail("m2", "m3", "v", "")).expect("expanded");
    closed(&found);
    let [site] = graph_sites(&found) else {
        panic!("one site: {:?}", graph_sites(&found))
    };
    assert_eq!(site.name, "strap.vss.u-g/g.run_on");
    assert_eq!(site.family, constructions::RAIL_END);
    assert_eq!(site.slots, ["v@g.station_via"]);
    assert_eq!(
        alternative_names(site),
        ["separate_left", "on_strap_from_below"]
    );
    assert_eq!(node_kind(&found, "v@g"), Some(("junction", "m2".into())));
    assert!(has_segment(&found, "v/g-top"));
    // The rail's metal taken on, the strap's piece and the rail's end's pin
    // are the alternatives' now.
    assert!(!has_segment(&found, "g/left_end-v"));
    assert!(!has_segment(&found, "strap.vss.u-g/u-g"));
    assert_eq!(node_kind(&found, "g.left_end"), None);
    let separate = &site.alternatives[0];
    let ends: Vec<(&str, &str, &str, bool)> = separate
        .segments
        .iter()
        .map(|s| {
            (
                s.layer.as_str(),
                s.start.as_str(),
                s.end.as_str(),
                s.continues,
            )
        })
        .collect();
    assert_eq!(
        ends,
        [
            ("m3", "u@strap.vss.u-g", "strap.vss.u-g/g", false),
            (
                "m1",
                "g.left_end",
                "strap.vss.u-g/g.run_on.separate_left.v.v",
                true
            ),
        ]
    );
    assert!(separate.nodes.iter().any(|n| matches!(
        &n.kind,
        Some(node::Kind::Pin(p)) if p.name == "g.left_end"
    )));
    let on = &site.alternatives[1];
    let Some(node::Kind::Via(u)) = &on.nodes[0].kind else {
        panic!("a via: {:?}", on.nodes)
    };
    assert_eq!(
        (u.bottom.as_str(), u.top.as_str(), u.at.as_deref()),
        ("m2", "m3", Some("v@g"))
    );
    assert!(on.segments.iter().all(|s| s.layer == "m3"));
    assert!(found.constructions.contains(&site.name));
}

#[test]
fn a_column_on_the_straps_layer_joins_its_run_through_its_station() {
    // `v` and the strap both on m3: the strap's run passes through `v`'s
    // station, with no via; a `cuts` of `v`'s join, which asks a via there,
    // names its slot and leaves that alternative out.
    let found = expanded(&one_rail("m3", "m3", "v", "")).expect("expanded");
    closed(&found);
    let [site] = graph_sites(&found) else {
        panic!("one site")
    };
    assert_eq!(alternative_names(site), ["separate_left", "on_strap"]);
    let on = &site.alternatives[1];
    assert!(on.nodes.is_empty());
    let ends: Vec<(&str, &str)> = on
        .segments
        .iter()
        .map(|s| (s.start.as_str(), s.end.as_str()))
        .collect();
    assert_eq!(
        ends,
        [("u@strap.vss.u-g", "v@g"), ("v@g", "strap.vss.u-g/g")]
    );
    let cut = expanded(&one_rail("m3", "m3", "via(v, cuts = \"one\")", "")).expect("expanded");
    closed(&cut);
    let [site] = graph_sites(&cut) else {
        panic!("one site")
    };
    assert_eq!(alternative_names(site), ["separate_left"]);
    let named: Vec<String> = cut
        .statements
        .iter()
        .map(expanded_text::statement_text)
        .filter(|t| t.contains("v@g"))
        .collect();
    assert!(
        !named.is_empty() && named.iter().all(|t| t.contains("v@g.station_via")),
        "{named:?}"
    );
}

#[test]
fn a_rail_taken_on_to_its_edge_there_keeps_the_texts_pieces() {
    // The rail's metal runs on past `v` to the cell's left edge, which no
    // alternative but the text's takes on: no site.
    let found = expanded(&one_rail("m2", "m3", "v", ", to = \"left\"")).expect("expanded");
    closed(&found);
    assert!(graph_sites(&found).is_empty());
    assert!(has_segment(&found, "g/left_end-v"));
    assert_eq!(node_kind(&found, "v@g"), Some(("via", "m2".into())));
}

#[test]
fn columns_beyond_one_end_are_one_site_chained_along_the_line() {
    // frontend/check_fixtures/strap_end_run_on.stk, which the front end
    // refused: `g2` taken on beyond its left end to `u` and `v`, under the
    // strap from `g1`, and beyond its right end to `w`, under the strap to
    // `g3`; the columns on m3, above the straps' m2.
    let found = expanded(
        r#"layout(
    frames = [
        frame(
            columns = [
                left_end(n1, g1),
                right_end(n1, g1),
            ],
            rows = [
                n1 := row("M0", sd = "down"),
                g1 := rail(net("vss"), contacts(n1)),
            ],
        ),
        frame(
            columns = [
                u := column(net("vss"), to = "top"),
                v := column(net("vss"), to = "top"),
                left_end(n2, g2),
                right_end(n2, g2),
                w := column(net("vss"), to = "top"),
            ],
            rows = [
                n2 := row("M1 M2", sd = "down"),
                g2 := rail(net("vss"), u, v, w),
            ],
        ),
        frame(
            columns = [
                left_end(n3, g3),
                right_end(n3, g3),
            ],
            rows = [
                n3 := row("M0", sd = "down"),
                g3 := rail(net("vss"), contacts(n3)),
            ],
        ),
    ],
    straps = [
        strap(net("vss"), g1, g2, layer = "m2"),
        strap(net("vss"), g2, g3, layer = "m2"),
    ],
)
"#,
    )
    .expect("expanded");
    closed(&found);
    let [left, right] = graph_sites(&found) else {
        panic!("two sites: {:?}", graph_sites(&found))
    };
    assert_eq!(left.slots, ["u@g2.station_via", "v@g2.station_via"]);
    assert_eq!(
        alternative_names(left),
        ["separate_left", "on_strap_from_above"]
    );
    assert_eq!(
        alternative_names(right),
        ["separate_right", "on_strap_from_above"]
    );
    let between = "strap.vss.g1-g2/g2.run_on.between.0";
    assert_eq!(node_kind(&found, between), Some(("junction", "m2".into())));
    let runs: Vec<(&str, &str)> = left.alternatives[0]
        .segments
        .iter()
        .filter(|s| s.continues)
        .map(|s| (s.start.as_str(), s.end.as_str()))
        .collect();
    assert_eq!(
        runs,
        [
            (
                "strap.vss.g1-g2/g2.run_on.separate_left.v.v",
                "strap.vss.g1-g2/g2.run_on.separate_left.u.v"
            ),
            ("g2.left_end", "strap.vss.g1-g2/g2.run_on.separate_left.v.v"),
        ]
    );
    let straps: Vec<(&str, &str)> = left.alternatives[1]
        .segments
        .iter()
        .map(|s| (s.start.as_str(), s.end.as_str()))
        .collect();
    assert_eq!(
        straps,
        [
            (
                "strap.vss.g1-g2/g1",
                "strap.vss.g1-g2/g2.run_on.on_strap_from_above.u.u"
            ),
            ("strap.vss.g1-g2/g2.run_on.on_strap_from_above.u.u", between),
            (between, "strap.vss.g1-g2/g2.run_on.on_strap_from_above.v.u"),
            (
                "strap.vss.g1-g2/g2.run_on.on_strap_from_above.v.u",
                "strap.vss.g1-g2/g2"
            ),
        ]
    );
    // The columns' order on m2, the pads of the vias at their stations,
    // names their slots.
    let orders = order_labels(&found);
    let graph = found.graph.as_option().expect("a graph");
    let station_orders: Vec<&Vec<String>> = graph
        .orders
        .iter()
        .filter(|o| o.layers == ["m2"])
        .map(|o| &o.items)
        .collect();
    assert!(
        station_orders
            .iter()
            .any(|items| items.contains(&"u@g2.station_via".to_string())),
        "{orders:?}"
    );
}

/// Two frames whose rails `g` and `g2` a strap on `layer` joins end to
/// end, `g` taken on beyond its right end to `u` and `g2` beyond its left
/// end to `v`, each a column on m2 under the strap's span, which it
/// doesn't list.
fn span_of_two_ends(layer: &str) -> String {
    format!(
        r#"layout(
    frames = [
        frame(
            columns = [
                left_end(n1, g),
                right_end(n1, g),
                u := column(net("vss"), layer = "m2", to = "top"),
            ],
            rows = [
                n1 := row("M0", sd = "down"),
                g := rail(net("vss"), u),
            ],
        ),
        frame(
            columns = [
                v := column(net("vss"), layer = "m2", to = "top"),
                left_end(n2, g2),
                right_end(n2, g2),
            ],
            rows = [
                n2 := row("M1", sd = "down"),
                g2 := rail(net("vss"), v),
            ],
        ),
    ],
    straps = [strap(net("vss"), g, g2, layer = "{layer}")],
)
"#
    )
}

#[test]
fn columns_beyond_both_ends_of_one_span_are_one_site() {
    // Each landing would make a site of the whole span with its own column
    // alone, which keeps the other's off the strap: one site holds both,
    // each column on its own rail's metal taken on, or both on the strap.
    let found = expanded(&span_of_two_ends("m2")).expect("expanded");
    closed(&found);
    let [site] = graph_sites(&found) else {
        panic!("one site: {:?}", graph_sites(&found))
    };
    let name = "strap.vss.g-g2/g.run_on";
    assert_eq!(site.name, name);
    assert_eq!(site.slots, ["u@g.station_via", "v@g2.station_via"]);
    assert_eq!(alternative_names(site), ["separate", "on_strap"]);
    // Each rail's metal taken on from its own end to its own column.
    let runs: Vec<(&str, &str)> = site.alternatives[0]
        .segments
        .iter()
        .filter(|s| s.continues)
        .map(|s| (s.start.as_str(), s.end.as_str()))
        .collect();
    assert_eq!(
        runs,
        [
            ("g.right_end", "strap.vss.g-g2/g.run_on.separate.u.v"),
            ("g2.left_end", "strap.vss.g-g2/g.run_on.separate.v.v"),
        ]
    );
    // The strap's run through both stations, from one landing to the other.
    let between = format!("{name}.between.0");
    let straps: Vec<(&str, &str)> = site.alternatives[1]
        .segments
        .iter()
        .map(|s| (s.start.as_str(), s.end.as_str()))
        .collect();
    assert_eq!(
        straps,
        [
            ("strap.vss.g-g2/g", "u@g"),
            ("u@g", between.as_str()),
            (between.as_str(), "v@g2"),
            ("v@g2", "strap.vss.g-g2/g2"),
        ]
    );
    // The rails' pieces beyond their ends and the span leave the graph, and
    // so do the rails' ends' pins, which the separate alternative holds.
    let graph = found.graph.as_option().expect("a graph");
    assert!(
        !graph.segments.iter().any(|s| s.name == "strap.vss.g-g2"
            || s.start == "g.right_end"
            || s.start == "g2.left_end"),
        "{:?}",
        graph.segments.iter().map(|s| &s.name).collect::<Vec<_>>()
    );
    // Columns on m2 under a strap on m3: the via up from each.
    let found = expanded(&span_of_two_ends("m3")).expect("expanded");
    closed(&found);
    let [site] = graph_sites(&found) else {
        panic!("one site: {:?}", graph_sites(&found))
    };
    assert_eq!(alternative_names(site), ["separate", "on_strap_from_below"]);
}

#[test]
fn a_wide_rails_metal_taken_on_is_a_site_too() {
    let found = expanded(
        r#"layout(
    frames = [
        frame(
            columns = [
                left_end(n1, g1),
                right_end(n1, g1),
            ],
            rows = [
                n1 := row("M0", sd = "down"),
                g1 := rail(net("vss"), contacts(n1)),
            ],
        ),
        frame(
            columns = [
                v := column(net("vss"), to = "top"),
                left_end(n2, g2),
                right_end(n2, g2),
            ],
            rows = [
                n2 := row("M1 M2", sd = "down"),
                g2 := rail(net("vss"), v, width = 2000),
            ],
        ),
    ],
    straps = [
        strap(net("vss"), g1, g2, layer = "m2"),
    ],
)
"#,
    )
    .expect("expanded");
    closed(&found);
    let [site] = graph_sites(&found) else {
        panic!("one site")
    };
    let run = site.alternatives[0]
        .segments
        .iter()
        .find(|s| s.continues)
        .expect("the rail's metal taken on");
    assert_eq!(run.start, "g2.left_end");
}

#[test]
fn an_order_of_the_straps_piece_names_the_landing_across_y() {
    // A track below the row is ordered above the strap's piece on the
    // rail's line (`top_to_bottom(t, g)`), as in `landings_strap_over`: the order
    // names the landing's via, which stands on the run's straight line.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(n1, g1),
                right_end(n1, g1),
            ],
            rows = [
                n1 := row(\"M0\", sd = \"down\"),
                g1 := rail(net(\"vss\"), contacts(n1)),
            ],
        ),
        frame(
            columns = [
                v := column(net(\"vss\"), layer = \"m2\", to = \"top\"),
                left_end(n, g),
                right_end(n, g),
            ],
            rows = [
                n := row(\"M0\", below = [t := track(wire(net(\"tail\"), contacts(n)))], sd = \"down\"),
                g := rail(net(\"vss\"), contacts(n), v),
            ],
        ),
    ],
    straps = [strap(net(\"vss\"), g1, g, layer = \"m3\")],
)
";
    let found = expanded(text).expect("expanded");
    closed(&found);
    assert_eq!(graph_sites(&found).len(), 1);
    let graph = found.graph.as_option().expect("a graph");
    let above: Vec<&Vec<String>> = graph
        .orders
        .iter()
        .filter(|o| o.label == "top_to_bottom(t, g)")
        .map(|o| &o.items)
        .collect();
    assert!(
        above
            .iter()
            .any(|items| items.contains(&"strap.vss.g1-g/g".to_string())),
        "{above:?}"
    );
    assert!(
        !above
            .iter()
            .any(|items| items.contains(&"strap.vss.g1-g/g1-g".to_string())),
        "{above:?}"
    );
}

#[test]
fn a_mirror_x_makes_the_two_ends_sites_each_others_images() {
    // One rail taken on beyond each end, `u` left and `w` right, each under
    // a strap from a column beyond it, `a` and `b`, which the statement
    // pairs: the two sites are images, `separate_left` of `separate_right`.
    let text = "layout(
    frames = [
        frame(
            columns = [
                a := column(net(\"vss\"), layer = \"m2\", to = \"top\"),
                u := column(net(\"vss\"), layer = \"m2\", to = \"top\"),
                left_end(n, g),
                right_end(n, g),
                w := column(net(\"vss\"), layer = \"m2\", to = \"top\"),
                b := column(net(\"vss\"), layer = \"m2\", to = \"top\"),
            ],
            rows = [
                n := row(\"M0\", sd = \"down\"),
                g := rail(net(\"vss\"), contacts(n), u, w),
            ],
            symmetry = [mirror_x(columns = {a: b, u: w})],
        ),
    ],
    straps = [
        strap(net(\"vss\"), a, g, layer = \"m3\"),
        strap(net(\"vss\"), g, b, layer = \"m3\"),
    ],
)
";
    let found = expanded(text).expect("expanded");
    closed(&found);
    let [left, right] = graph_sites(&found) else {
        panic!("two sites: {:?}", graph_sites(&found))
    };
    let [image] = &left.images[..] else {
        panic!("one image: {:?}", left.images)
    };
    assert_eq!(image.site, right.name);
    let separate = image
        .alternatives
        .iter()
        .find(|m| m.alternative == "separate_left")
        .expect("the text's pieces");
    assert_eq!(separate.image, "separate_right");
    assert_eq!(right.images.len(), 1);
}

#[test]
fn a_mirror_y_makes_a_site_on_its_axis_its_own_image() {
    // A rail between two rows, taken on to `v` under a strap from `u`, the
    // frame mirrored top to bottom about the rail: the site maps onto
    // itself.
    let text = "layout(
    frames = [
        frame(
            columns = [
                u := column(net(\"vss\"), layer = \"m2\", to = [\"top\", \"bottom\"]),
                v := column(net(\"vss\"), layer = \"m2\", to = [\"top\", \"bottom\"]),
                left_end(upper, g, lower),
                right_end(upper, g, lower),
            ],
            rows = [
                upper := row(\"M0\", sd = \"down\"),
                g := rail(net(\"vss\"), contacts(upper), contacts(lower), v),
                lower := row(\"M0\", sd = \"up\"),
            ],
            symmetry = [mirror_y()],
        ),
    ],
    straps = [strap(net(\"vss\"), u, g, layer = \"m3\")],
)
";
    let found = expanded(text).expect("expanded");
    closed(&found);
    let [site] = graph_sites(&found) else {
        panic!("one site: {:?}", graph_sites(&found))
    };
    let [image] = &site.images[..] else {
        panic!("one image: {:?}", site.images)
    };
    assert_eq!(image.site, site.name);
    assert!(image.alternatives.iter().all(|m| m.alternative == m.image));
}

#[test]
fn rail_end_construction_preserves_midline_bound_line_and_landmark_segments() {
    // 1. Local `line_at(midline(span), y = 0)` on a rail-end strap keeps the
    //    strap's segment in `graph.segments` rather than rewriting it into a
    //    rail-end site that drops the referenced segment.
    let with_line_at = r#"layout(
    frames = [
        frame(
            columns = [
                u := column(net("vss"), layer = "m2", to = "top"),
                v := column(net("vss"), layer = "m2", to = "top"),
                left_end(n, g),
                right_end(n, g),
            ],
            rows = [
                n := row("M0", sd = "down"),
                g := rail(net("vss"), contacts(n), v),
            ],
        ),
    ],
    straps = [span := strap(net("vss"), u, g, layer = "m3")],
    statements = [line_at(midline(span), y = 0)],
)
"#;
    let found = expanded(with_line_at).expect("line_at on rail-end strap expands");
    closed(&found);
    assert!(
        graph_sites(&found).is_empty(),
        "rail-end construction must not remove segment referenced by line_at"
    );
    assert!(has_segment(&found, "strap.vss.u-g/u-g"));
    assert!(
        found.bound_lines.iter().any(|bl| {
            matches!(
                &bl.source,
                Some(lowering_rust_proto::ledare::lowering::bound_line::Source::Single(t))
                    if matches!(
                        &t.kind,
                        Some(lowering_rust_proto::ledare::lowering::line_term::Kind::Segment(s))
                            if s == "strap.vss.u-g/u-g"
                    )
            )
        }),
        "bound_lines must reference strap.vss.u-g/u-g: {:?}",
        found.bound_lines
    );

    // 2. An authored `interface` landmark referencing `midline(span)` (without
    //    `line_at`) likewise protects `strap.vss.u-g/u-g` from removal.
    let with_landmark = r#"layout(
    interface = interface(
        exports = [
            expose(port("bias"), p_bias),
            expose(port("inn"), p_inn),
            expose(port("inp"), p_inp),
            expose(port("mid"), p_mid),
            expose(port("outn"), p_outn),
            expose(port("outp"), p_outp),
            expose(port("vdd"), p_vdd),
            expose(port("vss"), u),
        ],
        landmarks = {
            "bus": midline(span),
        },
    ),
    frames = [
        frame(
            columns = [
                u := column(net("vss"), layer = "m2", to = "top"),
                v := column(net("vss"), layer = "m2", to = "top"),
                left_end(n, g),
                right_end(n, g),
                p_bias := column(net("bias"), layer = "m3", to = ["top", "bottom"]),
                p_inn := column(net("inn"), layer = "m3", to = ["top", "bottom"]),
                p_inp := column(net("inp"), layer = "m3", to = ["top", "bottom"]),
                p_mid := column(net("mid"), layer = "m3", to = ["top", "bottom"]),
                p_outn := column(net("outn"), layer = "m3", to = ["top", "bottom"]),
                p_outp := column(net("outp"), layer = "m3", to = ["top", "bottom"]),
                p_vdd := column(net("vdd"), layer = "m3", to = ["top", "bottom"]),
            ],
            rows = [
                n := row("M0", sd = "down"),
                g := rail(net("vss"), contacts(n), v),
            ],
        ),
    ],
    straps = [span := strap(net("vss"), u, g, layer = "m3")],
)
"#;
    let found_lm = expanded(with_landmark).expect("landmark on rail-end strap expands");
    closed(&found_lm);
    assert!(
        graph_sites(&found_lm).is_empty(),
        "rail-end construction must not remove segment referenced by interface landmark"
    );
    assert!(has_segment(&found_lm, "strap.vss.u-g/u-g"));
}

/// A rail `g` taken on beyond its right end to `v`, and a strap from there over a
/// cell's pin of the next frame, with the column `c` there, as `joins` lists them.
fn over_a_pin(joins: &str) -> String {
    format!(
        "layout(
    align = \"bottom\",
    frames = [
        frame(
            columns = [
                left_end(n, g),
                right_end(n, g),
                v := column(net(\"vss\"), to = \"bottom\"),
            ],
            rows = [n := row(\"M0\", sd = \"down\"), g := rail(net(\"vss\"), contacts(n), v)],
        ),
        frame(
            columns = [
                left_end(strips),
                c := column(net(\"vss\"), layer = \"m5\", to = \"top\"),
                right_end(strips),
            ],
            rows = [strips := cell(part(\"XV\"))],
        ),
    ],
    straps = [strap(net(\"vss\"), g, {joins}, layer = \"m4\")],
)
"
    )
}

#[test]
fn an_open_column_of_the_strap_keeps_the_rails_metal_as_written() {
    // With `c` right of the pin, the strap runs from the rail's end straight to
    // the pin, and `v` may join it there. With `c`'s side open, `c` may land
    // between the two, so the rail's metal is taken on to `v` as the text writes.
    let sites = |joins: &str| {
        let found = expanded(&over_a_pin(joins)).unwrap_or_else(|said| panic!("{joins}: {said:?}"));
        closed(&found);
        let sites: Vec<String> = graph_sites(&found).iter().map(|s| s.name.clone()).collect();
        (sites, has_segment(&found, "g/right_end-v"))
    };
    let (held, taken_on) = sites("in_order(contacts(strips), c)");
    assert_eq!((held.len(), taken_on), (1, false), "{held:?}");
    let (open, taken_on) = sites("contacts(strips), c");
    assert_eq!((open.len(), taken_on), (0, true), "{open:?}");
}
