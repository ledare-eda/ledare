// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of what the expansion names and gives the provenance of, on small
//! diagrams: its wires, columns and free ends, a rail's exports, a column's
//! width, and the index of the frames, tracks and columns.

use std::sync::Arc;

use buffa::Message;
use cell_rust_proto::ledare::Library;
use circuit_rust_proto::ledare::Package;
use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing::{native_access, node};
use pdk_rust_proto::ledare::Pdk as PdkDescriptor;
use placed_rust_proto::ledare::rows::object::Role;
use stick_frontend::{
    DescriptorPool, DynamicMessage, Facts, Pdk, PdkLayers, Schema, evaluate, read, resolve,
    switches,
};

use crate::expand::fixtures::{
    MESSAGE, closed, expanded, expanded_on_rows, frames, layout, runfile,
};

#[test]
fn a_wire_without_a_label_is_named_by_its_track_and_net() {
    let found = expanded(&layout(
        "pair, ground",
        "                t := track(wire(net(\"tail\"), contacts(pair))),
                pair := row(\"M1 M2\", sd = \"up\"),
                ground := rail(net(\"vss\")),
",
    ))
    .unwrap();
    closed(&found);
    let graph = found.graph.as_option().unwrap();
    assert!(!graph.accesses.is_empty());
    for access in &graph.accesses {
        assert_eq!(access.name, format!("t.tail/{}", access.pin));
        assert_eq!(access.landing, format!("t.tail/{}.via", access.pin));
    }
}

#[test]
fn two_wires_of_a_net_on_a_track_are_named_by_their_first_joins_too() {
    let found = expanded(&layout(
        "pair, ground",
        "                pair := row(\"M1 M2 | M2 M1\", sd = \"down\"),
                t := track(
                    wire(net(\"tail\"), contacts(left(pair))),
                    wire(net(\"tail\"), contacts(right(pair)), layer = \"m3\"),
                ),
                ground := rail(net(\"vss\")),
",
    ))
    .unwrap();
    closed(&found);
    let graph = found.graph.as_option().unwrap();
    let wires: Vec<&str> = graph
        .accesses
        .iter()
        .map(|a| a.name.split_once('/').unwrap().0)
        .collect();
    assert!(wires.contains(&"t.tail.pair.left"), "{wires:?}");
    assert!(wires.contains(&"t.tail.pair.right"), "{wires:?}");
}

#[test]
fn contacts_of_the_rows_either_side_share_the_vias_where_they_face() {
    let found = expanded(&layout(
        "pair, tail, ground",
        "                pair := row(\"M1 M2\", sd = \"down\"),
                t := track(wire(net(\"tail\"), contacts(pair), contacts(tail))),
                tail := row(\"M0\", sd = \"up\"),
                ground := rail(net(\"vss\")),
",
    ))
    .unwrap();
    closed(&found);
    let graph = found.graph.as_option().unwrap();
    let down = graph
        .accesses
        .iter()
        .filter(|a| a.side.as_known() == Some(native_access::Side::DOWN))
        .count();
    let up = graph
        .accesses
        .iter()
        .filter(|a| a.side.as_known() == Some(native_access::Side::UP))
        .count();
    assert!(down > 0 && up > 0, "{:?}", graph.accesses);
    let landings: std::collections::BTreeSet<&str> =
        graph.accesses.iter().map(|a| a.landing.as_str()).collect();
    assert!(landings.len() < graph.accesses.len(), "{landings:?}");
    // Each access's envelope is every via of the wire's contacts.
    for access in &graph.accesses {
        assert_eq!(access.envelope.len(), landings.len());
    }
}

#[test]
fn a_gate_join_makes_accesses_alone() {
    let found = expanded(&layout(
        "pair, ground",
        "                pair := row(\"M1 M2\", above = [t := track(wire(net(\"inp\"), gate(pair)))], sd = \"down\"),
                ground := rail(net(\"vss\")),
",
    ))
    .unwrap();
    closed(&found);
    let graph = found.graph.as_option().unwrap();
    assert!(!graph.accesses.is_empty());
    for access in &graph.accesses {
        assert!(access.envelope.is_empty());
        assert_eq!(
            access.side.as_known(),
            Some(native_access::Side::UP),
            "up, to the track above"
        );
    }
}

#[test]
fn a_free_end_reaches_toward_its_images_from_its_side_of_the_wire() {
    // A free end needs a symmetry statement, whose correspondence holds it.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(pair, ground),
                inp_col := column(net(\"inp\")),
                inn_col := column(net(\"inn\")),
                right_end(pair, ground),
            ],
            rows = [
                t_in := track(wire(net(\"inp\"), inp_col, free_end(\"right\")), wire(net(\"inn\"), inn_col, free_end(\"left\"))),
                pair := row(\"M1 | M2\", sd = \"up\"),
                t_gates := track(
                    wire(net(\"inp\"), among(gate(pair), inp_col)),
                    wire(net(\"inn\"), among(gate(pair), inn_col)),
                ),
                ground := rail(net(\"vss\")),
            ],
            symmetry = [mirror_x(nets = {net(\"inp\"): net(\"inn\")}, columns = {inp_col: inn_col})],
        ),
    ],
)
";
    let found = expanded(text).unwrap();
    closed(&found);
    let graph = found.graph.as_option().unwrap();
    let reaching: Vec<&str> = graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(node::Kind::Junction(j)) if j.reaching => Some(j.name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(reaching, ["t_in.inp.right", "t_in.inn.left"]);
    let pieces: Vec<(&str, &str, &str)> = graph
        .segments
        .iter()
        .filter(|s| s.name.starts_with("t_in."))
        .map(|s| (s.name.as_str(), s.start.as_str(), s.end.as_str()))
        .collect();
    assert_eq!(
        pieces,
        [
            ("t_in.inp/inp_col-right", "inp_col@t_in", "t_in.inp.right"),
            ("t_in.inn/left-inn_col", "t_in.inn.left", "inn_col@t_in"),
        ]
    ); // The two ends are each other's images.
    let held = graph.correspondences[0]
        .pairs
        .iter()
        .any(|p| (p.first.as_str(), p.second.as_str()) == ("t_in.inp.right", "t_in.inn.left"));
    assert!(held, "{:?}", graph.correspondences);
}

#[test]
fn a_column_runs_up_from_each_join_to_the_next_and_on_to_its_edge() {
    let found = expanded(
        &layout(
            "pair, tail, ground",
            "                t_out := track(wire(net(\"outn\"), in_order(contacts(pair), outn_col))),
                pair := row(\"M1 M2\", sd = \"up\"),
                t_low := track(wire(net(\"outn\"), outn_col, end_col)),
                tail := row(\"M0\", sd = \"up\"),
                ground := rail(net(\"vss\")),
",
        )
        .replace(
            "                right_end(pair, tail, ground),",
            "                right_end(pair, tail, ground),
                outn_col := column(net(\"outn\"), to = \"top\"),
                end_col := column(net(\"outn\"), layer = \"m2\"),",
        ),
    )
    .unwrap();
    closed(&found);
    let graph = found.graph.as_option().unwrap();
    let column: Vec<(&str, &str, &str)> = graph
        .segments
        .iter()
        .filter(|s| s.name.starts_with("outn_col/"))
        .map(|s| (s.name.as_str(), s.start.as_str(), s.end.as_str()))
        .collect();
    assert_eq!(
        column,
        [
            ("outn_col/t_out-top", "outn_col@t_out", "outn_col.top"),
            ("outn_col/t_low-t_out", "outn_col@t_low", "outn_col@t_out"),
        ]
    );
    // A column on the wire's own layer joins it at a junction.
    assert!(graph.nodes.iter().any(|n| matches!(
        &n.kind,
        Some(node::Kind::Junction(j)) if j.name == "end_col@t_low"
    )));
}

/// The exports of a tap rail of vss below `M0` with a column beyond its
/// left end, its `to` as `to_opt` and its port expression as `port_expr`:
/// each export's segment, whether it is its run and its parts.
fn rail_exports(to_opt: &str, port_expr: &str) -> Vec<(String, bool, Vec<String>)> {
    let found = expanded(
        &layout(
            "tail, ground",
            &format!(
                "                tail := row(\"M0\", sd = \"down\"),
                ground := rail(net(\"vss\"), contacts(tail), far, {to_opt}),
"
            ),
        )
        .replace(
            "                left_end(tail, ground),",
            "                far := column(net(\"vss\"), to = \"bottom\"),
                left_end(tail, ground),",
        )
        .replace(
            "    ],\n)",
            &format!("    ],\n    interface = interface(exports = [expose(port(\"vss\"), {port_expr})]),\n)"),
        ),
    )
    .unwrap();
    closed(&found);
    found
        .graph
        .as_option()
        .unwrap()
        .exports
        .iter()
        .map(|e| (e.segment.clone(), e.run, e.parts.clone()))
        .collect()
}

#[test]
fn a_tap_rail_exported_to_both_edges_is_one_pin_from_edge_to_edge() {
    // Its piece at the left edge, and as its parts the piece from its left
    // end to the column beyond it, its pin at that end, which is all of its
    // metal, and its piece to the right edge: one rectangle, which a
    // parent's rows read as a rail.
    let strings = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    assert_eq!(
        rail_exports("to = [\"left\", \"right\"]", "ground"),
        [(
            "ground/far-left".to_string(),
            false,
            strings(&[
                "ground/left_end-far",
                "ground.left_end",
                "ground/right_end-right"
            ]),
        )]
    );
    // To one edge, `edge_part` takes the piece at that edge alone.
    assert_eq!(
        rail_exports("to = \"right\"", "edge_part(ground, \"right\")"),
        [("ground/right_end-right".to_string(), false, Vec::new())]
    );
    assert_eq!(
        rail_exports("to = \"left\"", "edge_part(ground, \"left\")"),
        [("ground/far-left".to_string(), false, Vec::new())]
    );
    // `edge_part(ground, "right")` takes the piece at that edge alone, whatever its `to`.
    assert_eq!(
        rail_exports("to = [\"left\", \"right\"]", "edge_part(ground, \"right\")"),
        [("ground/right_end-right".to_string(), false, Vec::new())]
    );
}

#[test]
fn a_columns_width_is_each_of_its_segments_and_none_leaves_the_least() {
    let found = expanded(
        &layout(
            "pair, tail, ground",
            "                t_out := track(wire(net(\"outn\"), in_order(contacts(pair), outn_col))),
                pair := row(\"M1 M2\", sd = \"up\"),
                t_low := track(wire(net(\"outn\"), outn_col, least_col)),
                tail := row(\"M0\", sd = \"up\"),
                ground := rail(net(\"vss\")),
",
        )
        .replace(
            "                right_end(pair, tail, ground),",
            "                right_end(pair, tail, ground),
                outn_col := column(net(\"outn\"), min_width = 330, to = \"top\"),
                least_col := column(net(\"outn\"), min_width = None, to = \"bottom\"),",
        ),
    )
    .unwrap();
    closed(&found);
    let graph = found.graph.as_option().unwrap();
    let widths: Vec<(&str, i64)> = graph
        .segments
        .iter()
        .filter(|s| s.name.starts_with("outn_col/") || s.name.starts_with("least_col/"))
        .map(|s| (s.name.as_str(), s.width))
        .collect();
    assert_eq!(
        widths,
        [
            ("outn_col/t_out-top", 330),
            ("outn_col/t_low-t_out", 330),
            ("least_col/bottom-t_low", 0),
        ]
    );
}

#[test]
fn a_column_under_its_layers_least_width_is_refused() {
    let found = expanded(
        &layout(
            "pair, tail, ground",
            "                t_out := track(wire(net(\"outn\"), in_order(contacts(pair), outn_col))),
                pair := row(\"M1 M2\", sd = \"up\"),
                tail := row(\"M0\", sd = \"up\"),
                ground := rail(net(\"vss\")),
",
        )
        .replace(
            "                right_end(pair, tail, ground),",
            "                right_end(pair, tail, ground),
                outn_col := column(net(\"outn\"), min_width = 100, to = \"top\"),",
        ),
    );
    let Err(messages) = found else {
        panic!("a column 100 nm wide expanded");
    };
    assert!(
        messages
            .iter()
            .any(|m| m.contains("`outn_col` is 100 nm wide, under m3's least width")),
        "{messages:?}"
    );
}

/// A run lands on a contact once: a strap or a wire whose joins share one is
/// refused at the later join, once for all that they share.
#[test]
fn a_run_that_takes_a_contact_twice_is_refused() {
    let strapped = |loads: &str, joins: &str| {
        layout(
            "top, load",
            &format!(
                "                top := rail(net(\"vdd\")),
                load := row(\"{loads}\", sd = \"down\"),
"
            ),
        )
        .replace(
            "            ],
        ),
",
            &format!(
                "            ],
            straps = [strap(net(\"outn\"), {joins})],
        ),
"
            ),
        )
    };
    let wired = |joins: &str| {
        layout(
            "pair, ground",
            &format!(
                "                pair := row(\"M1 | M2\", sd = \"down\"),
                t := track(wire(net(\"tail\"), {joins})),
                ground := rail(net(\"vss\")),
"
            ),
        )
        .replace(
            "                right_end(pair, ground),",
            "                c := column(net(\"tail\"), to = \"bottom\"),
                right_end(pair, ground),",
        )
    };
    let strap_twice = "the strap strap.outn.load-load.gate takes `load`'s contacts of \"outn\" twice: it \
                       lands on a contact once, so take them by one join";
    for (text, message) in [
        (
            strapped("M3 M4", "contacts(load), gate(load), contacts(load)"),
            strap_twice,
        ),
        // The contact and the gate strap have one middle, so the strap would
        // go from the one to the other and back.
        (
            strapped("M4 M3 M3 M4", "contacts(load), gate(load), contacts(load)"),
            strap_twice,
        ),
        (
            wired("among(contacts(pair), contacts(pair), c)"),
            "the wire of \"tail\" on `t` takes `pair`'s contacts of \"tail\" twice: it lands on \
             a contact once, so take them by one join",
        ),
        (
            wired("among(contacts(pair), contacts(left(pair)), c)"),
            "the wire of \"tail\" on `t` takes a contact twice, by `pair`'s contacts of \
             \"tail\" and by `pair`'s contacts of \"tail\" in its left half: it lands on a \
             contact once, so take each by one join",
        ),
        (
            wired("in_order(contacts(left(pair)), c, contacts(right(pair)))"),
            "the wire of \"tail\" on `t` takes the contact on the axis twice, by `pair`'s \
             contacts of \"tail\" in its left half and by `pair`'s contacts of \"tail\" in its \
             right half, written apart: it lands on a contact once, so write the two joins next \
             to each other",
        ),
    ] {
        assert_eq!(expanded(&text).err(), Some(vec![message.to_string()]));
    }
}

/// A width that the drawing would round out, 281 nm on gf180mcuD's 5 nm
/// grid, drawn 290 nm, past the room that the lowering keeps for the
/// column's end pads: refused, as the lowering refuses a `width`
/// statement's.
#[test]
fn a_column_an_odd_number_of_grid_steps_wide_is_refused() {
    let found = expanded(
        &layout(
            "pair, tail, ground",
            "                t_out := track(wire(net(\"outn\"), in_order(contacts(pair), outn_col))),
                pair := row(\"M1 M2\", sd = \"up\"),
                tail := row(\"M0\", sd = \"up\"),
                ground := rail(net(\"vss\")),
",
        )
        .replace(
            "                right_end(pair, tail, ground),",
            "                right_end(pair, tail, ground),
                outn_col := column(net(\"outn\"), min_width = 281, to = \"top\"),",
        ),
    );
    let Err(messages) = found else {
        panic!("a column 281 nm wide expanded");
    };
    assert!(
        messages
            .iter()
            .any(|m| m
                .contains("`outn_col` is 281 nm wide: a column's width is a multiple of 10 nm")),
        "{messages:?}"
    );
}

#[test]
fn the_index_gives_each_track_and_column_of_a_frame_with_its_nodes() {
    let found = expanded(
        &layout(
            "pair, tail, ground",
            "                pair := row(
                    \"M1 M2\",
                    below = [t_own := track(wire(net(\"outn\"), in_order(contacts(pair), outn_col)))],
                    sd = \"down\",
                ),
                t_low := track(wire(net(\"outn\"), outn_col, end_col)),
                tail := row(\"M0\", sd = \"up\"),
                ground := rail(net(\"vss\")),
",
        )
        .replace(
            "                right_end(pair, tail, ground),",
            "                right_end(pair, tail, ground),
                outn_col := column(net(\"outn\"), to = \"top\"),
                end_col := column(net(\"outn\"), layer = \"m2\"),",
        ),
    )
    .unwrap();
    closed(&found);
    let [frame] = &found.frames[..] else {
        panic!("one frame: {:?}", found.frames);
    };
    assert_eq!(frame.label, "");
    // The layout's one frame, which the declarations name none, at its
    // definition.
    assert_eq!(frame.name, "");
    assert!(frame.start < frame.end);
    // A row's own track in its place among the lines, top to bottom.
    let tracks: Vec<&str> = frame.tracks.iter().map(|t| t.label.as_str()).collect();
    assert_eq!(tracks, ["t_own", "t_low"]);
    let low = &frame.tracks[1].wires[..];
    assert_eq!(low.len(), 1);
    assert_eq!(
        (
            low[0].name.as_str(),
            low[0].net.as_str(),
            low[0].layer.as_str()
        ),
        ("t_low.outn", "outn", "m2")
    );
    assert_eq!(low[0].stops, ["outn_col@t_low", "end_col@t_low"]);
    // Every node that the index names is the graph's.
    let graph = found.graph.as_option().unwrap();
    let names: std::collections::BTreeSet<&str> =
        graph.nodes.iter().filter_map(|n| node_name(n)).collect();
    let columns: Vec<(&str, &[String])> = frame
        .columns
        .iter()
        .map(|c| (c.label.as_str(), &c.nodes[..]))
        .collect();
    assert_eq!(
        columns,
        [
            (
                "outn_col",
                &[
                    "outn_col.top".to_string(),
                    "outn_col@t_own".to_string(),
                    "outn_col@t_low".to_string()
                ][..]
            ),
            ("end_col", &["end_col@t_low".to_string()][..]),
        ]
    );
    for name in frame
        .tracks
        .iter()
        .flat_map(|t| &t.wires)
        .flat_map(|w| &w.stops)
        .chain(frame.columns.iter().flat_map(|c| &c.nodes))
    {
        assert!(
            names.contains(name.as_str()),
            "{name} is no node of the graph"
        );
    }
}

#[test]
fn the_index_gives_each_frame_its_declared_name_and_its_definitions_range() {
    // Two frames side by side: named by their labels where they have them,
    // else by their top labelled bands' labels, as the declarations name
    // them, each at its definition, the label among it.
    let frame = |label: &str, top: &str, row: &str, bottom: &str, device: &str| {
        format!(
            "        {label}frame(
            columns = [
                left_end({top}, {row}, {bottom}),
                right_end({top}, {row}, {bottom}),
            ],
            rows = [
                {top} := rail(net(\"vss\")),
                {row} := row(\"{device}\", sd = \"up\"),
                {bottom} := rail(net(\"vss\")),
            ],
        ),
"
        )
    };
    // Of two devices that no group matches.
    let unlabelled = frames(&format!(
        "{}{}",
        frame("", "power", "a", "ground", "M0"),
        frame("", "power2", "b", "ground2", "M9")
    ));
    let labelled = unlabelled
        .replacen("        frame(", "        first := frame(", 1)
        .replacen("        frame(", "        second := frame(", 1)
        .replace(
            "    align = \"bottom\",\n",
            "    align = \"bottom\",\n    statements = [\n        \
             exact_gap(first, second, 2000),\n    ],\n",
        );
    for (text, labels, names, starts) in [
        (
            &unlabelled,
            ["", ""],
            ["power", "power2"],
            ["frame(", "frame("],
        ),
        (
            &labelled,
            ["first", "second"],
            ["first", "second"],
            ["first := frame(", "second := frame("],
        ),
    ] {
        let found = expanded(text).unwrap();
        closed(&found);
        let said: Vec<(&str, &str, &str)> = found
            .frames
            .iter()
            .map(|f| {
                let range = &text[f.start as usize..f.end as usize];
                (f.label.as_str(), f.name.as_str(), range)
            })
            .collect();
        assert_eq!(said.len(), 2, "{said:?}");
        for (k, (label, name, range)) in said.iter().enumerate() {
            assert_eq!((*label, *name), (labels[k], names[k]), "{said:?}");
            assert!(range.starts_with(starts[k]), "{range}");
            assert!(range.ends_with(')'), "{range}");
        }
    }
}

#[test]
fn every_object_of_the_placed_rows_has_its_bands_definition_as_its_provenance() {
    // A row's bound, its contacts' and gate straps' supports and its
    // metal, and a tap's bound and rail, whatever names them, nothing here
    // naming the row's supports or metal: each found by its row and its
    // role, at its band's definition, with its row.
    let text = layout(
        "pair, ground",
        "                pair := row(
                    \"M1 M2\",
                    below = [t := track(wire(net(\"tail\"), contacts(pair)))],
                    sd = \"down\",
                ),
                ground := rail(net(\"vss\")),
",
    );
    let (found, rows) = expanded_on_rows(&text, |_| {}, &crate::Free::Nothing).unwrap();
    closed(&found);
    let traced: std::collections::BTreeMap<&str, &expansion_rust_proto::ledare::stick::Origin> =
        found
            .provenance
            .iter()
            .map(|o| (o.name.as_str(), o))
            .collect();
    let mut roles = std::collections::BTreeSet::new();
    for object in &rows.objects {
        let role = object.role.as_known();
        if !matches!(
            role,
            Some(Role::BOUND | Role::RAIL | Role::METAL | Role::SUPPORT)
        ) {
            continue;
        }
        let origin = traced
            .get(object.name.as_str())
            .unwrap_or_else(|| panic!("{} has no provenance", object.name));
        assert_eq!(origin.row, object.row, "{}", object.name);
        let defined = &text[origin.start as usize..origin.end as usize];
        assert!(
            defined.starts_with(&format!("{} := ", object.row)),
            "{}: {defined}",
            object.name
        );
        roles.insert(object.role.to_i32());
    }
    assert_eq!(
        roles,
        [Role::BOUND, Role::RAIL, Role::METAL, Role::SUPPORT]
            .map(|r| r as i32)
            .into()
    );
    let what = |name: &str| traced[name].what.as_str();
    assert_eq!(
        what("row.pair"),
        "the bound of `pair`, as the rows place it"
    );
    assert_eq!(
        what("native.ground.rail"),
        "the rail of `ground`, as the rows place it"
    );
    let supports: Vec<&str> = found
        .provenance
        .iter()
        .filter(|o| o.what.starts_with("the support of"))
        .map(|o| o.what.as_str())
        .collect();
    assert!(
        supports
            .contains(&"the support of one of `pair`'s contacts of \"tail\", as the rows place it"),
        "{supports:?}"
    );
    assert!(
        supports
            .iter()
            .any(|w| w.starts_with("the support of one of `pair`'s gate straps of")),
        "{supports:?}"
    );
    // Each support of the row of transistors names its contact, or its gate
    // strap as one; nothing else names any.
    let mut kinds = std::collections::BTreeSet::new();
    for origin in &found.provenance {
        let of_support = origin
            .what
            .starts_with("the support of one of `pair`'s contacts of")
            .then_some(false)
            .or(origin
                .what
                .starts_with("the support of one of `pair`'s gate straps of")
                .then_some(true));
        let Some(gate) = of_support else {
            assert_eq!((origin.contact.as_str(), origin.gate), ("", false));
            continue;
        };
        assert_eq!(origin.name, format!("native.{}", origin.contact));
        assert_eq!(origin.gate, gate, "{}", origin.name);
        kinds.insert(gate);
    }
    assert_eq!(kinds, [false, true].into());
}

/// A node's name, of whatever kind.
fn node_name(node: &graph_rust_proto::ledare::routing::Node) -> Option<&str> {
    Some(match node.kind.as_ref()? {
        node::Kind::Pin(n) => n.name.as_str(),
        node::Kind::Via(n) => n.name.as_str(),
        node::Kind::Junction(n) => n.name.as_str(),
        node::Kind::Boundary(n) => n.name.as_str(),
    })
}

#[test]
fn origin_pin_populated_for_cell_and_passive_vias_and_empty_for_transistors_and_subcells() {
    // 1. Cell row (`X1 X2`), passive row (`R1 R2`), transistor row (`M1 M2`),
    //    and a column: cell and passive pin vias carry `Origin.pin = "<device>.<terminal>"`,
    //    while transistor vias and column vias leave `Origin.pin` empty.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(stages, pair, tie, chain, body),
                c_mid := column(net(\"mid\"), layer = \"m3\", to = \"top\"),
                right_end(stages, pair, tie, chain, body),
            ],
            rows = [
                t_vss := track(
                    wire(net(\"vss\"), contacts(stages), layer = \"m4\"),
                ),
                stages := cells(\"X1 X2\"),
                t_tail := track(
                    wire(net(\"tail\"), contacts(pair), layer = \"m2\"),
                ),
                pair := row(\"M1 M2\", sd = \"up\"),
                tie := rail(net(\"vss\")),
                chain := resistors(\"R1 R2\", body := rail(net(\"vss\")), tap = \"down\"),
            ],
            straps = [
                strap(net(\"mid\"), in_order(contacts(chain), c_mid), layer = \"m2\"),
            ],
        ),
    ],
)
";
    let exp = expanded(text).expect("mixed layout expands");
    let pin_of = |exp: &Expanded, suffix: &str| -> String {
        exp.provenance
            .iter()
            .find(|o| o.name == suffix || o.name.ends_with(suffix))
            .unwrap_or_else(|| panic!("missing provenance for {suffix}"))
            .pin
            .clone()
    };
    assert_eq!(pin_of(&exp, "t_vss.vss/stages.X1.vss.via"), "X1.vss");
    assert_eq!(pin_of(&exp, "t_vss.vss/stages.X2.vss.via"), "X2.vss");
    assert_eq!(pin_of(&exp, "/chain.R1.b.via"), "R1.b");
    assert_eq!(pin_of(&exp, "/chain.R2.a.via"), "R2.a");
    // Transistor vias and column vias carry no `Origin.pin`.
    let tail_vias: Vec<_> = exp
        .provenance
        .iter()
        .filter(|o| o.name.starts_with("t_tail.tail/") && o.name.ends_with(".via"))
        .collect();
    assert!(!tail_vias.is_empty());
    for o in tail_vias {
        assert_eq!(o.pin, "", "transistor via {} must have empty pin", o.name);
    }
    let col_vias: Vec<_> = exp
        .provenance
        .iter()
        .filter(|o| o.name.starts_with("c_mid/") || o.name.ends_with("/c_mid"))
        .collect();
    assert!(!col_vias.is_empty(), "expected c_mid station in provenance");
    for o in col_vias {
        assert_eq!(o.pin, "", "column via {} must have empty pin", o.name);
    }

    // 2. When `stages` is a subcell's row (`cells.subcell = Some(...)`),
    //    `Origin.pin` is left empty because `only`/`without` is refused on
    //    subcell rows.
    let subcell_text = "layout(
    frames = [
        frame(
            columns = [left_end(stages), right_end(stages)],
            rows = [
                t_vss := track(wire(net(\"vss\"), contacts(stages), layer = \"m4\")),
                stages := cells(\"X1 X2\"),
            ],
        ),
    ],
)
";
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
    let document = read(subcell_text, &schema).unwrap();
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let switches = switches(&document, &parameters, pdk);
    let mut variant = resolve(&document, &switches, &values, &facts).unwrap();
    let declarations = crate::declarations(&variant, "test.stk", subcell_text).unwrap();
    let rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .unwrap();
    let stages = variant
        .things
        .iter_mut()
        .find(|t| t.label.as_deref() == Some("stages"))
        .unwrap();
    let stick_frontend::variant::Def::Cells(cells) = &mut stages.def else {
        panic!("expected Cells");
    };
    cells.subcell = Some("child".into());
    let sub_exp = crate::expand_freeing(&variant, &rows, &facts, &crate::Free::Nothing).unwrap();
    assert_eq!(pin_of(&sub_exp, "t_vss.vss/stages.X1.vss.via"), "");
    assert_eq!(pin_of(&sub_exp, "t_vss.vss/stages.X2.vss.via"), "");
}

#[test]
fn distinct_pin_filtered_straps_on_same_row_get_unique_names() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect as ProtoRect;

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let run_case = |straps: &str| {
        let doc = format!(
            r#"layout(
    frames = [
        frame(
            columns = [
                left_end(pair),
                right_end(pair),
            ],
            rows = [
                pair := cells("XS | XU", mirrored = [part("XU")]),
            ],
            straps = [
                {straps}
            ],
        ),
    ],
)
"#
        );
        let pool =
            Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
        let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
        let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
        let circuit = runfile("FIXTURE_CIRCUIT");
        let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
            .unwrap()
            .without_port_pin_check();
        let pdk = Pdk::new("gf180mcuD");
        let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
        let document = read(&doc, &schema).unwrap();
        let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
        let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
        let switches = switches(&document, &parameters, pdk);
        let variant = resolve(&document, &switches, &values, &facts).unwrap();
        let declarations = crate::declarations(&variant, "test.stk", &doc).unwrap();
        let mut rows = stick_expansion_testing::placed(
            declarations,
            &Package::decode_from_slice(&circuit).unwrap(),
            &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
            &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
        )
        .unwrap();

        let row = rows
            .rows
            .iter_mut()
            .find(|r| r.name == "pair")
            .expect("pair row");
        for (device, left_x, bus_x) in [
            ("XS", (-2200i64, -2000i64), (-1400i64, -1000i64)),
            ("XU", (2000i64, 2200i64), (1000i64, 1400i64)),
        ] {
            let base = row
                .contacts
                .iter()
                .find(|c| c.device == device && c.terminal == "s")
                .expect("s contact")
                .clone();
            row.contacts
                .retain(|c| !(c.device == device && c.terminal == "s"));
            for (pin_key, (x0, x1), optional) in [("left", left_x, false), ("bus", bus_x, true)] {
                let mut c = base.clone();
                c.name = format!("pair.{device}.s.{pin_key}");
                c.pin_key = pin_key.into();
                c.checked_pin = true;
                c.optional_pin = optional;
                c.pin_region =
                    MessageField::some(physical_interface_rust_proto::ledare::CanonicalRegion {
                        slabs: vec![physical_interface_rust_proto::ledare::RegionSlab {
                            x0,
                            x1,
                            y_intervals: vec![physical_interface_rust_proto::ledare::YInterval {
                                y0: 100,
                                y1: 500,
                                ..Default::default()
                            }],
                            ..Default::default()
                        }],
                        ..Default::default()
                    });
                if let Some(s) = c.shape.as_option_mut() {
                    s.rect = MessageField::some(ProtoRect {
                        x0,
                        y0: 100,
                        x1,
                        y1: 500,
                        ..Default::default()
                    });
                }
                row.contacts.push(c);
            }
        }
        crate::expand_freeing(&variant, &rows, &facts, &crate::Free::Nothing).map_err(messages)
    };

    // 1. Two `key` straps on the same row and net get distinct names.
    let exp_sites = run_case(
        r#"strap(net("vss"), contacts(pair, key = "left"), layer = "m4"),
           strap(net("vss"), contacts(pair, key = "bus"), layer = "m5"),"#,
    )
    .unwrap_or_else(|e| panic!("distinct key straps must not collide: {e:?}"));
    let seg_names: Vec<&str> = exp_sites
        .graph
        .as_option()
        .expect("graph")
        .segments
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert!(
        seg_names.iter().any(|n| n.contains(".key.left/")),
        "expected key.left strap segment, got: {seg_names:?}"
    );
    assert!(
        seg_names.iter().any(|n| n.contains(".key.bus/")),
        "expected key.bus strap segment, got: {seg_names:?}"
    );

    // 2. Two keyed `only` straps naming the same ports with different pins get distinct names.
    let exp_keyed = run_case(
        r#"strap(net("vss"), contacts(pair, only = [pin(port("XS.s"), key = "left"), pin(port("XU.s"), key = "left")]), layer = "m4"),
           strap(net("vss"), contacts(pair, only = [pin(port("XS.s"), key = "bus"), pin(port("XU.s"), key = "bus")]), layer = "m5"),"#,
    )
    .unwrap_or_else(|e| panic!("distinct keyed-only straps must not collide: {e:?}"));
    let keyed_names: Vec<&str> = exp_keyed
        .graph
        .as_option()
        .expect("graph")
        .segments
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert!(
        keyed_names
            .iter()
            .any(|n| n.contains("XS.s.left,XU.s.left/")),
        "expected keyed left strap segment, got: {keyed_names:?}"
    );
    assert!(
        keyed_names.iter().any(|n| n.contains("XS.s.bus,XU.s.bus/")),
        "expected keyed bus strap segment, got: {keyed_names:?}"
    );
}
