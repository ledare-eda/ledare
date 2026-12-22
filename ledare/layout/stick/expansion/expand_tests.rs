// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the expansion on small diagrams of the fixtures' block
//! (fixtures/circuit.txtpb), each read, evaluated and resolved on
//! gf180mcuD against expansion_test.proto's parameters, unset, its rows
//! placed by the rows' crate from step 1's declarations, a row of cells'
//! cells the fixtures' child's (fixtures/library.txtpb).

use std::sync::Arc;

use buffa::Message;
use cell_rust_proto::ledare::Library;
use circuit_rust_proto::ledare::Package;
use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing::{native_access, node};
use pdk_rust_proto::ledare::Pdk as PdkDescriptor;
use placed_rust_proto::ledare::rows::{Rows, object::Role};
use stick_frontend::{
    DescriptorPool, DynamicMessage, Facts, Pdk, PdkLayers, Schema, evaluate, read, resolve,
    switches,
};

const MESSAGE: &str = "ledare.stick_expansion_test.ExpansionTestParameters";

fn runfile(variable: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).unwrap_or_else(|_| panic!("{variable}"));
    std::fs::read(runfiles.rlocation(&path).expect("the file")).expect("its bytes")
}

/// The diagram `text` expanded, or the messages of its diagnostics, of
/// reading, checking, the declarations or the expansion.
fn expanded(text: &str) -> Result<Expanded, Vec<String>> {
    expanded_with(text, |_| {})
}

/// The diagram `text` expanded as [`expanded`] expands it, its `Variant`
/// edited by `edit` first.
fn expanded_with(
    text: &str,
    edit: impl FnOnce(&mut stick_frontend::Variant),
) -> Result<Expanded, Vec<String>> {
    expanded_freeing(text, edit, &super::Free::Nothing)
}

/// The diagram `text` expanded as [`expanded_with`] expands it, the tracks
/// that `free` names freed.
fn expanded_freeing(
    text: &str,
    edit: impl FnOnce(&mut stick_frontend::Variant),
    free: &super::Free,
) -> Result<Expanded, Vec<String>> {
    expanded_on_rows(text, edit, free).map(|(expanded, _)| expanded)
}

/// The diagram `text` expanded as [`expanded_freeing`] expands it, with the
/// rows that it was expanded on.
fn expanded_on_rows(
    text: &str,
    edit: impl FnOnce(&mut stick_frontend::Variant),
    free: &super::Free,
) -> Result<(Expanded, Rows), Vec<String>> {
    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).map_err(messages)?;
    let document = read(text, &schema).map_err(messages)?;
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).map_err(messages)?;
    let switches = switches(&document, &parameters, pdk);
    let mut variant = resolve(&document, &switches, &values, &facts).map_err(messages)?;
    edit(&mut variant);
    let declarations = crate::declarations(&variant, "test.stk", text).map_err(messages)?;
    let rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .map_err(|problems| vec![problems])?;
    let expanded = super::expand_freeing(&variant, &rows, &facts, free).map_err(messages)?;
    Ok((expanded, rows))
}

/// A layout of one frame of `rows`, the lines of its `rows` list, whose
/// bands are `bands`.
fn layout(bands: &str, rows: &str) -> String {
    format!(
        "layout(
    frames = [
        frame(
            columns = [
                left_end({bands}),
                right_end({bands}),
            ],
            rows = [
{rows}            ],
        ),
    ],
)
"
    )
}

/// Every name that the graph's segments and accesses name is one of its
/// nodes, each name is one thing's, and each has its provenance.
pub(super) fn closed(expanded: &Expanded) {
    assert_eq!(expanded_text::problems(expanded), Vec::<String>::new());
}

#[test]
fn a_wire_without_a_label_is_named_by_its_track_and_net() {
    let found = expanded(&layout(
        "pair, ground",
        "                t := track(wire(\"tail\", contacts(pair, \"tail\"))),
                pair := row(\"M1 M2\", sd = \"up\"),
                ground := rail(\"vss\"),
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
                    wire(\"tail\", contacts(left(pair), \"tail\")),
                    wire(\"tail\", contacts(right(pair), \"tail\"), layer = \"m3\"),
                ),
                ground := rail(\"vss\"),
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
                t := track(wire(\"tail\", contacts(pair, \"tail\"), contacts(tail, \"tail\"))),
                tail := row(\"M0\", sd = \"up\"),
                ground := rail(\"vss\"),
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
        "                pair := row(\"M1 M2\", above = [t := track(wire(\"inp\", gate(pair, \"inp\")))], sd = \"down\"),
                ground := rail(\"vss\"),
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
fn a_statement_is_the_layouts_and_a_cuts_where_no_via_stands_says_nothing() {
    // A rail's contacts are strapped to it on m1, through no via, so their
    // `cuts` names none.
    let text = layout(
        "tail, ground",
        "                tail := row(\"M0\", sd = \"down\"),
                ground := rail(\"vss\", contacts(tail, \"vss\", cuts = \"one\")),
",
    )
    .replace("    ],\n)", "    ],\n    statements = [clear(tail)],\n)");
    let found = expanded(&text).unwrap();
    let said: Vec<String> = found
        .statements
        .iter()
        .map(expanded_text::statement_text)
        .collect();
    assert_eq!(said, ["cleared [tail]"]);
}

#[test]
fn a_placed_blocks_group_named_by_its_members_paths_is_written_as_named() {
    // The front end holds the paths to a group of a block that the
    // diagram places; the expansion writes them unchanged, into the graph's
    // statement of the same metal and the layout's statements, which the
    // lowering reads against the rows' records.
    let text = layout(
        "tail, ground",
        "                tail := row(\"M0\", sd = \"down\"),
                ground := rail(\"vss\", contacts(tail, \"vss\")),
",
    );
    let members = || vec!["XC/M1".to_string(), "XC/M2".to_string()];
    // A group of a block that XC places, two levels down.
    let nested = || vec!["XC/X3/M1".to_string(), "XC/X3/M2".to_string()];
    let found = expanded_with(&text, |variant| {
        use stick_frontend::variant::{Coverage, Statement, StatementKind};
        for (kind, why, written) in [
            (
                StatementKind::SameMetal {
                    devices: members(),
                    coverage: Coverage::None,
                },
                None,
                "same_metal([\"XC/M1\", \"XC/M2\"], coverage = \"none\")",
            ),
            (
                StatementKind::AllowUnrelatedConductors { devices: members() },
                Some("the parent's track crosses".to_string()),
                "allow_unrelated_conductors([\"XC/M1\", \"XC/M2\"], why = \"...\")",
            ),
            (
                StatementKind::SameMetal {
                    devices: nested(),
                    coverage: Coverage::Equal,
                },
                None,
                "same_metal([\"XC/X3/M1\", \"XC/X3/M2\"], coverage = \"equal\")",
            ),
        ] {
            variant.statements.push(Statement {
                kind,
                why,
                range: stick_frontend::Span::new(0, 0),
                text: written.to_string(),
            });
        }
    })
    .unwrap();
    let graph = found.graph.as_option().expect("a graph");
    assert_eq!(
        graph
            .same_metals
            .iter()
            .map(|m| m.members.clone())
            .collect::<Vec<_>>(),
        [members(), nested()]
    );
    use statements_rust_proto::ledare::statement::Kind;
    let stated: Vec<Vec<String>> = found
        .statements
        .iter()
        .filter_map(|s| match &s.kind {
            Some(Kind::SameMetal(m)) => Some(m.members.clone()),
            Some(Kind::AllowUnrelatedConductors(a)) => Some(a.members.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(stated, [members(), members(), nested()]);
}

#[test]
fn a_free_end_reaches_toward_its_images_from_its_side_of_the_wire() {
    // A free end needs a symmetry statement, whose correspondence holds it.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(pair, ground),
                inp_col := column(\"inp\"),
                inn_col := column(\"inn\"),
                right_end(pair, ground),
            ],
            rows = [
                t_in := track(wire(\"inp\", inp_col, end()), wire(\"inn\", end(), inn_col)),
                pair := row(\"M1 | M2\", sd = \"up\"),
                t_gates := track(
                    wire(\"inp\", [gate(pair, \"inp\"), inp_col]),
                    wire(\"inn\", [gate(pair, \"inn\"), inn_col]),
                ),
                ground := rail(\"vss\"),
            ],
            symmetry = [mirror_x(nets = {\"inp\": \"inn\"}, columns = {inp_col: inn_col})],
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
            "                t_out := track(wire(\"outn\", contacts(pair, \"outn\"), outn_col)),
                pair := row(\"M1 M2\", sd = \"up\"),
                t_low := track(wire(\"outn\", outn_col, end_col)),
                tail := row(\"M0\", sd = \"up\"),
                ground := rail(\"vss\"),
",
        )
        .replace(
            "                right_end(pair, tail, ground),",
            "                right_end(pair, tail, ground),
                outn_col := column(\"outn\", to = \"top\"),
                end_col := column(\"outn\", layer = \"m2\"),",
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
                ground := rail(\"vss\", contacts(tail, \"vss\"), far, {to_opt}),
"
            ),
        )
        .replace(
            "                left_end(tail, ground),",
            "                far := column(\"vss\", to = \"bottom\"),
                left_end(tail, ground),",
        )
        .replace(
            "    ],\n)",
            &format!("    ],\n    interface = interface(ports = [port(\"vss\", {port_expr})]),\n)"),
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
            "                t_out := track(wire(\"outn\", contacts(pair, \"outn\"), outn_col)),
                pair := row(\"M1 M2\", sd = \"up\"),
                t_low := track(wire(\"outn\", outn_col, least_col)),
                tail := row(\"M0\", sd = \"up\"),
                ground := rail(\"vss\"),
",
        )
        .replace(
            "                right_end(pair, tail, ground),",
            "                right_end(pair, tail, ground),
                outn_col := column(\"outn\", min_width = 330, to = \"top\"),
                least_col := column(\"outn\", min_width = None, to = \"bottom\"),",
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
            "                t_out := track(wire(\"outn\", contacts(pair, \"outn\"), outn_col)),
                pair := row(\"M1 M2\", sd = \"up\"),
                tail := row(\"M0\", sd = \"up\"),
                ground := rail(\"vss\"),
",
        )
        .replace(
            "                right_end(pair, tail, ground),",
            "                right_end(pair, tail, ground),
                outn_col := column(\"outn\", min_width = 100, to = \"top\"),",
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

/// A width that the drawing would round out, 281 nm on gf180mcuD's 5 nm
/// grid, drawn 290 nm, past the room that the lowering keeps for the
/// column's end pads: refused, as the lowering refuses a `width`
/// statement's.
#[test]
fn a_column_an_odd_number_of_grid_steps_wide_is_refused() {
    let found = expanded(
        &layout(
            "pair, tail, ground",
            "                t_out := track(wire(\"outn\", contacts(pair, \"outn\"), outn_col)),
                pair := row(\"M1 M2\", sd = \"up\"),
                tail := row(\"M0\", sd = \"up\"),
                ground := rail(\"vss\"),
",
        )
        .replace(
            "                right_end(pair, tail, ground),",
            "                right_end(pair, tail, ground),
                outn_col := column(\"outn\", min_width = 281, to = \"top\"),",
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
                    below = [t_own := track(wire(\"outn\", contacts(pair, \"outn\"), outn_col))],
                    sd = \"down\",
                ),
                t_low := track(wire(\"outn\", outn_col, end_col)),
                tail := row(\"M0\", sd = \"up\"),
                ground := rail(\"vss\"),
",
        )
        .replace(
            "                right_end(pair, tail, ground),",
            "                right_end(pair, tail, ground),
                outn_col := column(\"outn\", to = \"top\"),
                end_col := column(\"outn\", layer = \"m2\"),",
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
                {top} := rail(\"vss\"),
                {row} := row(\"{device}\", sd = \"up\"),
                {bottom} := rail(\"vss\"),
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
                    below = [t := track(wire(\"tail\", contacts(pair, \"tail\")))],
                    sd = \"down\",
                ),
                ground := rail(\"vss\"),
",
    );
    let (found, rows) = expanded_on_rows(&text, |_| {}, &super::Free::Nothing).unwrap();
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

/// A channel of three tracks, each with a wire on m2, between two rows.
fn three_tracks() -> String {
    layout(
        "pair, tail, ground",
        "                pair := row(\"M1 M2\", sd = \"down\"),
                t1 := track(wire(\"outn\", contacts(pair, \"outn\"))),
                t2 := track(wire(\"outp\", contacts(pair, \"outp\"))),
                t3 := track(wire(\"tail\", contacts(pair, \"tail\"), contacts(tail, \"tail\"))),
                tail := row(\"M0\", sd = \"up\"),
                ground := rail(\"vss\"),
",
    )
}

/// The labels of the graph's orders, each once, sorted.
fn order_labels(expanded: &Expanded) -> Vec<String> {
    let mut labels: Vec<String> = expanded
        .graph
        .as_option()
        .unwrap()
        .orders
        .iter()
        .map(|o| o.label.clone())
        .collect();
    labels.sort();
    labels.dedup();
    labels
}

#[test]
fn freeing_leaves_out_the_orders_between_freed_tracks_alone() {
    use super::Free;
    let strict = expanded(&three_tracks()).unwrap();
    closed(&strict);
    let labels = order_labels(&strict);
    for pair in ["above(t1, t2)", "above(t1, t3)", "above(t2, t3)"] {
        assert!(labels.contains(&pair.to_string()), "{pair} in {labels:?}");
    }
    assert!(strict.freed.as_option().is_none());
    let freed = expanded_freeing(
        &three_tracks(),
        |_| {},
        &Free::Tracks(["t1".to_string(), "t2".to_string()].into()),
    )
    .unwrap();
    closed(&freed);
    let kept = order_labels(&freed);
    assert!(!kept.contains(&"above(t1, t2)".to_string()), "{kept:?}");
    assert!(kept.contains(&"above(t1, t3)".to_string()), "{kept:?}");
    assert!(kept.contains(&"above(t2, t3)".to_string()), "{kept:?}");
    // The tracks' orders against the bands stay.
    let bands: Vec<&String> = labels
        .iter()
        .filter(|l| l.contains("pair") || l.contains("tail,"))
        .collect();
    assert!(!bands.is_empty(), "{labels:?}");
    for band in &bands {
        assert!(kept.contains(band), "{band} in {kept:?}");
    }
    let record = freed.freed.as_option().unwrap();
    assert!(!record.all);
    assert_eq!(record.tracks, ["t1", "t2"]);
    let all = expanded_freeing(&three_tracks(), |_| {}, &Free::All).unwrap();
    let left = order_labels(&all);
    for pair in ["above(t1, t2)", "above(t1, t3)", "above(t2, t3)"] {
        assert!(!left.contains(&pair.to_string()), "{pair} in {left:?}");
    }
    for band in &bands {
        assert!(left.contains(band), "{band} in {left:?}");
    }
    assert!(all.freed.as_option().unwrap().all);
    // A label of no track of the variant is refused.
    let unknown = expanded_freeing(
        &three_tracks(),
        |_| {},
        &Free::Tracks(["t9".to_string()].into()),
    )
    .unwrap_err();
    assert_eq!(
        unknown,
        ["`t9`, which the search frees, labels no track of this variant"]
    );
}

/// A frame of the tail's row twice, mirrored top to bottom, between two
/// rails, each row's tail wire on its own track and joined by a column, as
/// fixtures/mirror_y.stk, its symmetry statements `symmetry`, the lines of
/// its frame's `symmetry` list.
fn mirrored_frame(symmetry: &str) -> String {
    format!(
        "        frame(
            columns = [
                left_end(top, upper, lower, bottom),
                tail_col := column(\"tail\"),
                right_end(top, upper, lower, bottom),
            ],
            rows = [
                top := rail(\"vss\"),
                t_upper := track(wire(\"tail\", [contacts(upper, \"tail\"), tail_col])),
                upper := row(\"M0\", sd = \"up\"),
                lower := row(\"M0\", sd = \"down\"),
                t_lower := track(wire(\"tail\", [contacts(lower, \"tail\"), tail_col])),
                bottom := rail(\"vss\"),
            ],
            symmetry = [
{symmetry}            ],
        ),
"
    )
}

/// A layout of the frames `frames`, written whole, their bottom rows
/// level.
fn frames(frames: &str) -> String {
    format!("layout(\n    frames = [\n{frames}    ],\n    align = \"bottom\",\n)\n")
}

#[test]
fn a_whole_frames_mirror_y_asks_for_fill_mirrored_across_the_middle() {
    // A `mirror_y` of the whole frame: the cell's fill is mirrored across
    // its middle row too, as a picture's `mirror_y` without `within` sets.
    let whole = expanded(&frames(&mirrored_frame("                mirror_y(),\n"))).unwrap();
    closed(&whole);
    assert!(whole.top_to_bottom);
    // A `mirror_y` within some of the frame's lines speaks of them alone,
    // and a frame with no symmetry statement, or a `mirror_x` alone, says
    // nothing of it. (Within the two rows alone it would pair only their
    // own contacts, which pair with nothing, and be refused as holding
    // nothing, as the test after this one holds; within the tracks it
    // pairs their vias.)
    for symmetry in [
        "                mirror_y(within = [t_upper, t_lower]),\n",
        "",
        "                mirror_x(),\n",
    ] {
        let found = expanded(&frames(&mirrored_frame(symmetry))).unwrap();
        assert!(!found.top_to_bottom, "{symmetry:?}");
    }
    // Nor a `mirror_y` of one of two frames, of which no statement speaks
    // as a whole: it asks for its own frame's fill mirrored so
    // (`Expanded.frame_fills`), with its correspondence, which pairs the
    // tracks' vias, as its axis height's source; the other frame asks
    // nothing. Neither frame is mirrored left to right by a statement.
    let second = "        frame(
            columns = [
                left_end(pair, ground),
                right_end(pair, ground),
            ],
            rows = [
                pair := row(\"M1 M2\", sd = \"up\"),
                ground := rail(\"vss\"),
            ],
        ),
";
    let two = expanded(&frames(&format!(
        "{}{second}",
        mirrored_frame("                mirror_y(),\n")
    )))
    .unwrap();
    assert!(!two.top_to_bottom);
    let [first, other] = &two.frame_fills[..] else {
        panic!("{:?}", two.frame_fills);
    };
    assert_eq!(
        (first.frame.as_str(), other.frame.as_str()),
        ("top", "pair")
    );
    assert!(!first.left_to_right && !other.left_to_right);
    assert!(other.top_to_bottom.is_empty());
    let [axis] = &first.top_to_bottom[..] else {
        panic!("{first:?}");
    };
    assert_eq!(axis.statement, "top.mirror_y()");
    assert_eq!(axis.correspondence, "top.mirror_y()");
    assert!(axis.rails.is_empty() && axis.images.is_empty(), "{axis:?}");
    let graph = two.graph.as_option().unwrap();
    assert!(
        graph
            .correspondences
            .iter()
            .any(|c| c.name == axis.correspondence)
    );
    // A whole frame's `mirror_x` among several asks for its frame's fill
    // mirrored left to right, though it holds no pair.
    let found = expanded(&frames(&format!(
        "{}{second}",
        mirrored_frame("                mirror_x(),\n")
    )))
    .unwrap();
    assert!(found.frame_fills[0].left_to_right);
    assert!(found.frame_fills[0].top_to_bottom.is_empty());
    assert!(!found.frame_fills[1].left_to_right);
    // A layout of one frame writes no frame's fill.
    assert!(whole.frame_fills.is_empty());
}

/// A frame among several whose `mirror_y` makes a rail its own image, the
/// middle band of an odd number of lines, and two rows of a capacitor each
/// other's images, carries both as its axis height's sources, by their
/// names in the placed rows, beside its correspondence
/// (fixtures/capacitor_pair_mirror_y.stk's frame).
#[test]
fn a_frames_mirror_y_carries_its_rail_and_its_rows_images() {
    let caps = "        frame(
            columns = [
                p_col := column(\"outp\", to = \"top\"),
                n_col := column(\"outn\", to = \"bottom\"),
                left_end(c1, tie, c2),
                right_end(c1, tie, c2),
                vss_col := column(\"vss\"),
            ],
            rows = [
                c1 := capacitors(\"C1\", contacts = \"right\"),
                tie := rail(\"vss\", vss_col),
                c2 := capacitors(\"C2\", contacts = \"right\"),
            ],
            straps = [
                strap(\"outp\", p_col, contacts(c1, \"outp\"), layer = \"m5\"),
                strap(\"vss\", contacts(c1, \"vss\"), vss_col, layer = \"m5\"),
                strap(\"outn\", n_col, contacts(c2, \"outn\"), layer = \"m5\"),
                strap(\"vss\", contacts(c2, \"vss\"), vss_col, layer = \"m5\"),
            ],
            symmetry = [
                mirror_y(nets = schematic()),
            ],
        ),
";
    let found = expanded(&frames(&format!(
        "{}{caps}",
        mirrored_frame("                mirror_y(),\n")
    )))
    .unwrap();
    let fill = (found.frame_fills.iter())
        .find(|f| f.frame == "c1")
        .expect("the capacitors' frame");
    let [axis] = &fill.top_to_bottom[..] else {
        panic!("{fill:?}");
    };
    assert_eq!(axis.correspondence, "c1.mirror_y(nets = schematic())");
    assert_eq!(axis.rails, ["tie"]);
    let images: Vec<(&str, &str)> = (axis.images.iter())
        .map(|pair| (pair.upper.as_str(), pair.lower.as_str()))
        .collect();
    assert_eq!(images, [("c1", "c2")]);
}

/// Two rows each other's images top to bottom, with no routing: a
/// statement over them compares the rows' own contacts, which pair with
/// nothing.
fn unrouted_frame(symmetry: &str) -> String {
    format!(
        "        frame(
            columns = [
                left_end(top, upper, lower, bottom),
                right_end(top, upper, lower, bottom),
            ],
            rows = [
                top := rail(\"vss\"),
                upper := row(\"M0\", sd = \"up\"),
                lower := row(\"M0\", sd = \"down\"),
                bottom := rail(\"vss\"),
            ],
            symmetry = [
{symmetry}            ],
        ),
"
    )
}

#[test]
fn a_statement_whose_points_make_no_nodes_is_refused_without_a_placements_reason() {
    // Within the two rows alone, a `mirror_y` compares their own contacts,
    // which the text pairs and which make no nodes, however the rows place
    // them: it pairs no node, holds nothing and is refused, and the refusal
    // claims no contact without its mirror image.
    let refused = expanded(&frames(&mirrored_frame(
        "                mirror_y(within = [upper, lower]),\n",
    )))
    .unwrap_err();
    let [said] = &refused[..] else {
        panic!("{refused:?}");
    };
    assert!(
        said.starts_with("this mirror_y pairs no node as the rows are placed"),
        "{said}"
    );
    assert!(
        said.contains("make nodes that a correspondence holds"),
        "{said}"
    );
    assert!(!said.contains("mirror place"), "{said}");
}

#[test]
fn a_scoped_mirror_y_beside_one_that_marks_the_fill_marks_nothing_itself() {
    // In one unrouted frame, `mirror_y()` marks the fill and is kept; the
    // `mirror_y` within the rows, though the drawing is marked, marks
    // nothing itself, and is refused as holding nothing.
    let refused = expanded(&frames(&unrouted_frame(
        "                mirror_y(),\n                mirror_y(within = [upper, lower]),\n",
    )))
    .unwrap_err();
    let [said] = &refused[..] else {
        panic!("{refused:?}");
    };
    assert!(
        said.starts_with("this mirror_y pairs no node as the rows are placed"),
        "{said}"
    );
}

#[test]
fn a_whole_frames_mirror_y_that_pairs_no_node_is_kept_as_it_marks_its_frames_fill() {
    // Alone, the frame's `mirror_y` asks for fill mirrored across the middle
    // row, though it pairs no node: it is kept.
    let alone = expanded(&frames(&unrouted_frame("                mirror_y(),\n"))).unwrap();
    assert!(alone.top_to_bottom);
    assert!(alone.graph.as_option().unwrap().correspondences.is_empty());
    // Beside another frame it asks for its own frame's fill mirrored, so it
    // is kept there too, with no correspondence and no other source of its
    // axis height, which the drawing refuses (draw/strips.rs).
    let second = "        frame(
            columns = [
                left_end(pair, ground),
                right_end(pair, ground),
            ],
            rows = [
                pair := row(\"M1 M2\", sd = \"up\"),
                ground := rail(\"vss\"),
            ],
        ),
";
    let kept = expanded(&frames(&format!(
        "{}{second}",
        unrouted_frame("                mirror_y(),\n")
    )))
    .unwrap();
    assert!(!kept.top_to_bottom);
    assert!(kept.graph.as_option().unwrap().correspondences.is_empty());
    let [axis] = &kept.frame_fills[0].top_to_bottom[..] else {
        panic!("{:?}", kept.frame_fills);
    };
    assert!(axis.correspondence.is_empty() && axis.rails.is_empty() && axis.images.is_empty());
    // One within the rows, beside it, still marks nothing, and is refused.
    let refused = expanded(&frames(&format!(
        "{}{second}",
        unrouted_frame(
            "                mirror_y(),\n                mirror_y(within = [upper, lower]),\n"
        )
    )))
    .unwrap_err();
    assert!(
        refused
            .iter()
            .any(|d| d.starts_with("this mirror_y pairs no node as the rows are placed")),
        "{refused:?}"
    );
}

/// The pins, vias and segments of a graph, by name: each pin with its
/// source, each via with its bottom, its top and its pin, each segment with
/// its layer, its ends, its direction and whether it continues a rail.
struct Made {
    pins: Vec<(String, String)>,
    vias: Vec<(String, String, String, Option<String>)>,
    segments: Vec<(String, String, String, String, String, bool)>,
}

fn made(expanded: &Expanded) -> Made {
    use graph_rust_proto::ledare::routing::segment::Direction;
    let graph = expanded.graph.as_option().unwrap();
    let mut found = Made {
        pins: Vec::new(),
        vias: Vec::new(),
        segments: Vec::new(),
    };
    for n in &graph.nodes {
        match &n.kind {
            Some(node::Kind::Pin(p)) => found.pins.push((p.name.clone(), p.source.clone())),
            Some(node::Kind::Via(v)) => found.vias.push((
                v.name.clone(),
                v.bottom.clone(),
                v.top.clone(),
                v.at.clone(),
            )),
            _ => {}
        }
    }
    for s in &graph.segments {
        let direction = match s.direction.as_known() {
            Some(Direction::LEFT) => "left",
            Some(Direction::RIGHT) => "right",
            Some(Direction::UP) => "up",
            Some(Direction::DOWN) => "down",
            _ => "?",
        };
        found.segments.push((
            s.name.clone(),
            s.layer.clone(),
            s.start.clone(),
            s.end.clone(),
            direction.to_string(),
            s.continues,
        ));
    }
    found
}

/// A layout of one frame whose one row is the row of cells `stages`, of
/// the fixtures' block's instances X1 and X2 (fixtures/library.txtpb's
/// stage, its vss and vdd rails on m1 along its bottom and its top, its a
/// pin and its y port's two pins on m3), with `options` after its
/// pattern.
fn stages(options: &str) -> String {
    format!(
        "layout(
    frames = [
        frame(
            columns = [
                left_end(stages),
                right_end(stages),
            ],
            rows = [
                stages := cells(
                    \"X1 X2\",
{options}                ),
            ],
        ),
    ],
)
"
    )
}

#[test]
fn a_track_over_a_row_of_cells_lands_on_its_pins_by_vias_up_from_them() {
    // `mid` is X1's y port's two pins and X2's a pin, all on m3: a via up
    // to the wire's m4 at each, at its pin, and the run between them, with
    // no escape or access, as a passive row's terminals take none.
    let found = expanded(&stages(
        "                    above = [t := track(wire(\"mid\", contacts(stages, \"mid\"), layer = \"m4\"))],\n"
    ))
    .unwrap();
    closed(&found);
    let graph = found.graph.as_option().unwrap();
    assert!(graph.accesses.is_empty(), "{:?}", graph.accesses);
    let found = made(&found);
    let pin = |name: &str| (name.to_string(), name.to_string());
    assert_eq!(
        found.pins,
        [
            pin("stages.X1.y.0"),
            pin("stages.X1.y.1"),
            pin("stages.X2.a")
        ]
    );
    let via = |pin: &str| {
        (
            format!("t.mid/{pin}.via"),
            "m3".to_string(),
            "m4".to_string(),
            Some(pin.to_string()),
        )
    };
    assert_eq!(
        found.vias,
        [
            via("stages.X1.y.0"),
            via("stages.X1.y.1"),
            via("stages.X2.a")
        ]
    );
    let piece = |a: &str, b: &str| {
        (
            format!("t.mid/{a}-{b}"),
            "m4".to_string(),
            format!("t.mid/{a}.via"),
            format!("t.mid/{b}.via"),
            "right".to_string(),
            false,
        )
    };
    assert_eq!(
        found.segments,
        [
            piece("stages.X1.y.0", "stages.X1.y.1"),
            piece("stages.X1.y.1", "stages.X2.a"),
        ]
    );
}

#[test]
fn a_track_of_a_row_of_cells_is_ordered_against_the_bands_beyond_it_alone() {
    // Its track lies over the row on m4, which every cell of it leaves
    // open: no order against the row's own bound there, but one against
    // the row above it and the rail below.
    let text = layout(
        "pair, stages, ground",
        "                pair := row(\"M1 M2\", sd = \"down\"),
                stages := cells(
                    \"X1 X2\",
                    above = [t := track(wire(\"mid\", contacts(stages, \"mid\"), layer = \"m4\"))],
                ),
                ground := rail(\"vss\"),
",
    );
    let found = expanded(&text).unwrap();
    closed(&found);
    let labels = order_labels(&found);
    assert_eq!(labels, ["above(pair, t)", "above(t, ground)"]);
    let graph = found.graph.as_option().unwrap();
    for order in &graph.orders {
        assert!(
            !order.items.contains(&"row.stages".to_string()),
            "{order:?}"
        );
    }
    // The track is the frame's, in its index, among the row's lines.
    assert_eq!(
        found.frames[0]
            .tracks
            .iter()
            .map(|t| t.label.as_str())
            .collect::<Vec<_>>(),
        ["t"]
    );
}

#[test]
fn a_wire_on_a_cells_rail_pins_own_metal_continues_it_from_its_ends() {
    // X1's and X2's vss rails, on m1 along their bottoms, taken by a wire
    // on m1 from a column left of the row to the cell's right edge: X1's
    // rail continued leftward from its left end to the column, and
    // rightward from its right end to X2's, and X2's on from its right end
    // to the edge, each piece as wide as the rail, from pins at the rails'
    // ends whose source is the rail; no pin of the rail's own.
    let text = "layout(
    frames = [
        frame(
            columns = [
                vss_col := column(\"vss\", layer = \"m2\", to = \"bottom\"),
                left_end(stages),
                right_end(stages),
            ],
            rows = [
                stages := cells(
                    \"X1 X2\",
                    below = [
                        t := track(
                            w_vss := wire(
                                \"vss\",
                                vss_col,
                                contacts(stages, \"vss\"),
                                layer = \"m1\",
                                to = [\"right\"],
                            ),
                        ),
                    ],
                ),
            ],
        ),
    ],
    interface = interface(
        ports = [
            port(\"vss\", w_vss),
        ],
    ),
)
";
    let found = expanded(text).unwrap();
    closed(&found);
    let exports: Vec<(String, bool)> = found
        .graph
        .as_option()
        .unwrap()
        .exports
        .iter()
        .map(|e| (e.segment.clone(), e.run))
        .collect();
    let found = made(&found);
    let pin = |name: &str, rail: &str| (name.to_string(), rail.to_string());
    assert_eq!(
        found.pins,
        [
            pin("w_vss/stages.X1.vss.left_end", "stages.X1.vss"),
            pin("w_vss/stages.X1.vss.right_end", "stages.X1.vss"),
            pin("w_vss/stages.X2.vss.left_end", "stages.X2.vss"),
            pin("w_vss/stages.X2.vss.right_end", "stages.X2.vss"),
        ]
    );
    let piece = |name: &str, start: &str, end: &str, direction: &str| {
        (
            name.to_string(),
            "m1".to_string(),
            start.to_string(),
            end.to_string(),
            direction.to_string(),
            true,
        )
    };
    let column: Vec<_> = found
        .segments
        .iter()
        .filter(|s| s.0.starts_with("w_vss/"))
        .cloned()
        .collect();
    assert_eq!(
        column,
        [
            piece(
                "w_vss/stages.X1.vss.left_end-vss_col",
                "w_vss/stages.X1.vss.left_end",
                "vss_col@t",
                "left"
            ),
            piece(
                "w_vss/stages.X1.vss.right_end-stages.X2.vss.left_end",
                "w_vss/stages.X1.vss.right_end",
                "w_vss/stages.X2.vss.left_end",
                "right"
            ),
            piece(
                "w_vss/stages.X2.vss.right_end-right",
                "w_vss/stages.X2.vss.right_end",
                "w_vss.right",
                "right"
            ),
        ]
    );
    // Whole-wire port export: each straight run whole, which the rails part.
    assert_eq!(
        exports,
        [
            ("w_vss/stages.X1.vss.left_end-vss_col".to_string(), true),
            (
                "w_vss/stages.X1.vss.right_end-stages.X2.vss.left_end".to_string(),
                true
            ),
            ("w_vss/stages.X2.vss.right_end-right".to_string(), true),
        ]
    );
}

#[test]
fn a_wire_that_takes_a_cells_rail_pin_alone_on_its_metal_is_refused() {
    // X1's vss rail pin alone, in a row of X1 alone, with nothing beyond
    // it to continue it to.
    let found = expanded(
        &stages(
            "                    below = [t := track(wire(\"vss\", contacts(stages, \"vss\"), layer = \"m1\"))],\n"
        )
        .replace("\"X1 X2\"", "\"X1\""),
    )
    .unwrap_err();
    assert_eq!(
        found,
        [
            "the wire of \"vss\" on `t` takes one of `stages`'s pins of \"vss\", a cell's rail \
             pin, alone, on its own metal, m1, so it continues the rail nowhere: a wire that \
             continues a rail runs on from it to a column or to an edge in its `to`"
        ]
    );
}

#[test]
fn a_cells_pin_above_its_wires_layer_is_refused_as_landings_rise() {
    // X1's y pin is on m3, above a wire on m2: a landing rises from a pin,
    // never falls to it.
    let found = expanded(&stages(
        "                    above = [t := track(wire(\"mid\", contacts(stages, \"mid\")))],\n",
    ))
    .unwrap_err();
    assert_eq!(
        found,
        [
            "`stages`'s pins of \"mid\" are on m3, above the layer of the wire of \"mid\" on `t`, \
             m2, which a via from their metal up to it can't reach"
        ]
    );
}

#[test]
fn a_track_of_a_row_of_cells_takes_no_order_against_its_own_row() {
    // A track of `vdd` on m2, which the stages fill, landed on their m1
    // rails by vias up, and one on m1 that continues their vss rails: none
    // ordered against the row's own bound, as a row's own track may
    // complete over its row, whose cells' fill gives way to it
    // (proposals/done/fill_under_parents.md, step 2).
    let found = expanded(&stages(
        "                    above = [t_vdd := track(wire(\"vdd\", contacts(stages, \"vdd\"), layer = \"m2\", to = [\"left\"]))],
                    below = [t_vss := track(wire(\"vss\", contacts(stages, \"vss\"), layer = \"m1\", to = [\"right\"]))],
",
    ))
    .unwrap();
    closed(&found);
    let graph = found.graph.as_option().unwrap();
    let own: Vec<(&str, &[String], &[String])> = graph
        .orders
        .iter()
        .filter(|o| o.items.contains(&"row.stages".to_string()))
        .map(|o| (o.label.as_str(), &o.items[..], &o.layers[..]))
        .collect();
    assert_eq!(own, []);
}

#[test]
fn a_continuation_stops_at_a_pin_that_it_doesnt_continue() {
    // X2 turned a quarter, its vss rail pin standing upright, which the
    // wire on m1 crosses: X1's rail is continued up to it, and the piece
    // from it on to the edge is no continuation, as the lowering would take
    // X2's pin at its start for the rail that it continues and refuse its
    // way across it (fixtures/cells_through.stk holds the same of a
    // terminal).
    let found = expanded(
        &stages(
            "                    turned = {\"X2\": 90},
                    below = [t := track(wire(\"vss\", contacts(stages, \"vss\"), layer = \"m1\", to = [\"right\"]))],
",
        ),
    )
    .unwrap();
    closed(&found);
    let found = made(&found);
    let pieces: Vec<(&str, &str, &str, bool)> = found
        .segments
        .iter()
        .map(|s| (s.0.as_str(), s.2.as_str(), s.4.as_str(), s.5))
        .collect();
    assert_eq!(
        pieces,
        [
            (
                "t.vss/stages.X1.vss.right_end-stages.X2.vss",
                "t.vss/stages.X1.vss.right_end",
                "right",
                true
            ),
            ("t.vss/stages.X2.vss-right", "stages.X2.vss", "right", false),
        ]
    );
}

/// A layout of one frame whose one row is X2 alone, the fixtures' stage
/// turned a quarter, its vss rail pin on m1 standing upright, and a column
/// `up` of `column` among its columns, which a strap on m1 stands on the
/// pin, with `rows` above the row.
fn upright(column: &str, rows: &str) -> String {
    format!(
        "layout(
    frames = [
        frame(
            columns = [
                left_end(stages),
                up := {column},
                right_end(stages),
            ],
            rows = [
{rows}                stages := cells(\"X2\", turned = {{\"X2\": 90}}),
            ],
            straps = [
                strap(\"vss\", [contacts(stages, \"vss\"), up], layer = \"m1\"),
            ],
        ),
    ],
)
"
    )
}

#[test]
fn a_column_on_a_cells_upright_rail_pins_own_metal_continues_it_from_its_ends() {
    // X2's vss rail, turned upright on m1, which a column on m1 stands on,
    // from the cell's top edge through a track above the row, down to its
    // bottom edge: the rail continued upward from a pin at its top end, the
    // station's, through the track's junction and on to the edge, and
    // downward from one at its bottom end, each piece marked; `pin = True`
    // exports each of the two straight runs that the rail parts.
    let found = expanded(
        &upright(
            "column(\"vss\", layer = \"m1\", to = [\"top\", \"bottom\"])",
            "                t := track(wire(\"vss\", up, layer = \"m1\", to = [\"left\"])),\n",
        )
        .replace(
            "    ],\n)",
            "    ],\n    interface = interface(ports = [port(\"vss\", up)]),\n)",
        ),
    )
    .unwrap();
    closed(&found);
    let exports: Vec<(String, bool)> = found
        .graph
        .as_option()
        .unwrap()
        .exports
        .iter()
        .map(|e| (e.segment.clone(), e.run))
        .collect();
    let found = made(&found);
    let pin = |name: &str, rail: &str| (name.to_string(), rail.to_string());
    assert_eq!(
        found.pins,
        [
            pin("up/stages.X2.vss.top_end", "stages.X2.vss"),
            pin("up/stages.X2.vss.bottom_end", "stages.X2.vss"),
        ]
    );
    let piece = |name: &str, start: &str, end: &str, direction: &str, continues: bool| {
        (
            name.to_string(),
            "m1".to_string(),
            start.to_string(),
            end.to_string(),
            direction.to_string(),
            continues,
        )
    };
    assert_eq!(
        found.segments,
        [
            piece("up/t-top", "up@t", "up.top", "up", true),
            piece(
                "up/stages.X2.vss.top_end-t",
                "up/stages.X2.vss.top_end",
                "up@t",
                "up",
                true
            ),
            piece(
                "up/stages.X2.vss.bottom_end-bottom",
                "up/stages.X2.vss.bottom_end",
                "up.bottom",
                "down",
                true
            ),
            piece("t.vss/left-up", "t.vss.left", "up@t", "right", false),
        ]
    );
    assert_eq!(
        exports,
        [
            ("up/t-top".to_string(), true),
            ("up/stages.X2.vss.bottom_end-bottom".to_string(), true),
        ]
    );
}

/// The diagram of `up`, a column on m1 to both edges that continues X2's
/// upright vss rail, and `c`, a column of mid on m1 right of it, of
/// `column`, which a track below the row joins, with the orders between
/// them, each its two items.
fn upright_orders(column: &str) -> Vec<Vec<String>> {
    let text = format!(
        "layout(
    frames = [
        frame(
            columns = [
                left_end(stages),
                up := column(\"vss\", layer = \"m1\", to = [\"top\", \"bottom\"]),
                c := {column},
                right_end(stages),
            ],
            rows = [
                stages := cells(\"X2\", turned = {{\"X2\": 90}}),
                t := track(wire(\"mid\", c, layer = \"m1\", to = [\"right\"])),
            ],
            straps = [
                strap(\"vss\", [contacts(stages, \"vss\"), up], layer = \"m1\"),
            ],
        ),
    ],
)
"
    );
    let found = expanded(&text).unwrap();
    closed(&found);
    found
        .graph
        .as_option()
        .unwrap()
        .orders
        .iter()
        .filter(|o| o.label == "left_of(up, c)")
        .map(|o| o.items.clone())
        .collect()
}

#[test]
fn a_column_that_a_continued_rail_parts_is_ordered_by_each_run_that_overlaps() {
    // `up`'s rail parts it into a run above the rail and one below it,
    // each standing where the rail does. `c` below the row alone faces the
    // lower run alone; `c` from edge to edge faces both.
    let pair = |a: &str, b: &str| vec![a.to_string(), b.to_string()];
    assert_eq!(
        upright_orders("column(\"mid\", layer = \"m1\", to = [\"bottom\"])"),
        [pair("up/stages.X2.vss.bottom_end-bottom", "c/bottom-t")]
    );
    assert_eq!(
        upright_orders("column(\"mid\", layer = \"m1\", to = [\"top\", \"bottom\"])"),
        [
            pair("up/stages.X2.vss.top_end-top", "c/t-top"),
            pair("up/stages.X2.vss.bottom_end-bottom", "c/t-top"),
        ]
    );
}

#[test]
fn a_column_continued_through_two_rails_is_ordered_by_each_of_its_runs() {
    // `up` continues X1's and X2's upright rails, in two rows one above
    // the other: its runs are the one above X1's rail, the one between the
    // two, which continues X2's up, and the one below X2's, each standing
    // where its rail does. `c`, from edge to edge beside it, is ordered
    // against each of them, as `columns` writes it; and so is `c`'s wire on
    // `t`, below the rows, by the statement `left_of(up, t)`, which would
    // else hold the run above X1's rail alone, and leave the run between
    // the rails free to stand past the wire's end.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower),
                up := column(\"vss\", layer = \"m1\", to = [\"top\", \"bottom\"]),
                c := column(\"mid\", layer = \"m1\", to = [\"top\", \"bottom\"]),
                right_end(upper, lower),
            ],
            rows = [
                upper := cells(\"X1\", turned = {\"X1\": 90}),
                lower := cells(\"X2\", turned = {\"X2\": 90}),
                t := track(wire(\"mid\", c, layer = \"m1\", to = [\"right\"])),
            ],
            straps = [
                strap(\"vss\", [contacts(upper, \"vss\"), up], layer = \"m1\"),
                strap(\"vss\", [contacts(lower, \"vss\"), up], layer = \"m1\"),
            ],
        ),
    ],
    statements = [
        left_of(up, t),
    ],
)
";
    let found = expanded(text).unwrap();
    closed(&found);
    let graph = found.graph.as_option().unwrap();
    let orders = |label: &str| -> Vec<String> {
        graph
            .orders
            .iter()
            .filter(|o| o.label == label)
            .map(|o| o.items[0].clone())
            .collect()
    };
    let runs = [
        "up/upper.X1.vss.top_end-top",
        "up/lower.X2.vss.top_end-upper.X1.vss.bottom_end",
        "up/lower.X2.vss.bottom_end-bottom",
    ];
    assert_eq!(orders("left_of(up, c)"), runs);
    let stated = orders("left_of(up, t)");
    for run in runs {
        assert!(
            stated.iter().any(|i| i == run),
            "{run} unordered: {stated:?}"
        );
    }
}

#[test]
fn a_continuing_columns_index_holds_both_ends_of_its_rail() {
    // The column continues X2's rail both ways, and a track below the row
    // joins it: its index lists every node, top to bottom, the pins at the
    // rail's two ends among them, so that the piece from the bottom end
    // down to the track's junction is the column's.
    let found = expanded(&upright(
        "column(\"vss\", layer = \"m1\", to = [\"top\", \"bottom\"])",
        "",
    )
    .replace(
        "            ],\n            straps",
        "                t := track(wire(\"vss\", up, layer = \"m1\", to = [\"right\"])),\n            ],\n            straps",
    ))
    .unwrap();
    closed(&found);
    let index: Vec<(&str, Vec<&str>)> = found.frames[0]
        .columns
        .iter()
        .map(|c| {
            (
                c.label.as_str(),
                c.nodes.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    assert_eq!(
        index,
        [(
            "up",
            vec![
                "up.top",
                "up/stages.X2.vss.top_end",
                "up/stages.X2.vss.bottom_end",
                "up@t",
                "up.bottom"
            ]
        )]
    );
    let segments: Vec<(String, String, String)> = made(&found)
        .segments
        .into_iter()
        .filter(|s| s.0.starts_with("up/"))
        .map(|s| (s.0, s.2, s.3))
        .collect();
    assert!(
        segments.contains(&(
            "up/stages.X2.vss.bottom_end-t".to_string(),
            "up/stages.X2.vss.bottom_end".to_string(),
            "up@t".to_string()
        )),
        "{segments:?}"
    );
}

#[test]
fn a_column_that_stands_on_an_upright_rail_pin_alone_is_refused() {
    let found = expanded(&upright("column(\"vss\", layer = \"m1\")", "")).unwrap_err();
    assert_eq!(
        found,
        [
            "`up` stands on one of `stages`'s pins of \"vss\", a cell's rail pin that stands \
             upright, alone, on its own metal, m1, so it continues the rail nowhere: a column \
             that continues a rail runs on from it to a line above or below it or to an edge \
             in its `to`"
        ]
    );
}

#[test]
fn a_column_of_its_own_width_that_continues_an_upright_rail_pin_is_refused() {
    let found = expanded(&upright(
        "column(\"vss\", layer = \"m1\", min_width = 600, to = [\"top\"])",
        "",
    ))
    .unwrap_err();
    assert_eq!(
        found,
        [
            "`up` is 600 nm wide by its own width, but it continues one of `stages`'s pins of \
             \"vss\", a cell's rail pin that stands upright, which it takes on as wide as the \
             rail is across: leave the width out"
        ]
    );
}

#[test]
fn a_column_on_an_upright_rail_pin_that_a_wire_crosses_continues_nothing() {
    // A wire on m1 that takes the pin with the column in brackets, on to
    // the cell's left edge, crosses the rail where the column stands on it:
    // the column stands on the pin, its pieces plain, as before.
    let found = expanded(
        &upright("column(\"vss\", layer = \"m1\", to = [\"top\"])", "").replace(
            "            straps = [
                strap(\"vss\", [contacts(stages, \"vss\"), up], layer = \"m1\"),
            ],
",
            "",
        )
        .replace(
            "cells(\"X2\", turned = {\"X2\": 90})",
            "cells(
                    \"X2\",
                    turned = {\"X2\": 90},
                    above = [
                        t := track(
                            wire(\"vss\", [contacts(stages, \"vss\"), up], layer = \"m1\", to = [\"left\"]),
                        ),
                    ],
                )",
        ),
    )
    .unwrap();
    closed(&found);
    let found = made(&found);
    assert!(
        found.pins.iter().all(|(p, _)| !p.contains("_end")),
        "{:?}",
        found.pins
    );
    assert!(found.segments.iter().all(|s| !s.5), "{:?}", found.segments);
}

/// The diagram of a row of the stages with `statements` among its layout's
/// statements, expanded.
fn stated(statements: &str) -> Result<Expanded, Vec<String>> {
    expanded(&stages("").replace(
        "    ],\n)",
        &format!("    ],\n    statements = [{statements}],\n)"),
    ))
}

#[test]
fn an_exclude_fill_names_its_rows_instances_and_its_reason() {
    let found = stated("exclude_fill(stages, why = \"the test's\")").unwrap();
    closed(&found);
    let excluded: Vec<(Vec<&str>, &str)> = found
        .fill_exclusions
        .iter()
        .map(|f| {
            (
                f.members.iter().map(String::as_str).collect(),
                f.why.as_str(),
            )
        })
        .collect();
    assert_eq!(excluded, [(vec!["X1", "X2"], "the test's")]);
}

/// A frame of the row of cells `top`, X4 (its vss rail on m2), above the
/// row of cells `stages`, X1, with `track` in `stages`' `above`.
fn two_rows(track: &str) -> String {
    format!(
        "layout(
    frames = [
        frame(
            columns = [
                left_end(top, stages),
                right_end(top, stages),
            ],
            rows = [
                top := cells(\"X4\"),
                stages := cells(\"X1\", above = [{track}]),
            ],
        ),
    ],
)
"
    )
}

#[test]
fn a_track_that_lands_on_the_row_above_on_its_layer_isnt_ordered_below_it() {
    // A track of `stages`' `above` on m2 that continues X4's m2 rail, in
    // the row above: held at that row's height by the rail, it takes no
    // order below that row, which fills m2, as on its own row.
    let held = expanded(&two_rows(
        "t := track(wire(\"vss\", contacts(top, \"vss\"), layer = \"m2\", to = [\"right\"]))",
    ))
    .unwrap();
    closed(&held);
    let orders = |found: &Expanded| -> Vec<String> {
        found
            .graph
            .as_option()
            .unwrap()
            .orders
            .iter()
            .filter(|o| o.items.contains(&"row.top".to_string()))
            .map(|o| o.label.clone())
            .collect()
    };
    assert_eq!(orders(&held), Vec::<String>::new());
    // On m3, landed on its rail by a via up, the track takes its order below the row above, as before.
    let over = expanded(&two_rows(
        "t := track(wire(\"vss\", contacts(top, \"vss\"), layer = \"m3\", to = [\"right\"]))",
    ))
    .unwrap();
    closed(&over);
    assert_eq!(orders(&over), ["above(top, t)"]);
}

/// The labels of `found`'s orders that name `item`.
fn orders_naming(found: &Expanded, item: &str) -> Vec<String> {
    found
        .graph
        .as_option()
        .unwrap()
        .orders
        .iter()
        .filter(|o| o.items.iter().any(|i| i == item))
        .map(|o| o.label.clone())
        .collect()
}

#[test]
fn a_track_spared_the_row_above_keeps_its_order_against_the_straps_on_its_line() {
    // A strap on m2 from X4's rail to a column left of the row above, on
    // that row's line: the track below, which continues the rail rightward,
    // is spared the row's bound and keeps its order against the strap.
    let text = "layout(
    frames = [
        frame(
            columns = [
                lift := column(\"vss\", to = \"top\"),
                left_end(top, stages),
                right_end(top, stages),
            ],
            rows = [
                top := cells(\"X4\"),
                stages := cells(
                    \"X1\",
                    above = [t := track(wire(\"vss\", contacts(top, \"vss\"), layer = \"m2\", to = [\"right\"]))],
                ),
            ],
            straps = [strap(\"vss\", lift, contacts(top, \"vss\"), layer = \"m2\")],
        ),
    ],
)
";
    let found = expanded(text).unwrap();
    closed(&found);
    // The column's order against the row's end stays; the track's goes.
    assert_eq!(orders_naming(&found, "row.top"), ["left_of(lift, top)"]);
    let strap = found
        .graph
        .as_option()
        .unwrap()
        .segments
        .iter()
        .find(|s| s.name.starts_with("strap.vss."))
        .map(|s| s.name.clone())
        .expect("the strap's piece");
    assert_eq!(orders_naming(&found, &strap), ["above(top, t)"]);
}

#[test]
fn a_transistor_rows_track_or_a_channel_track_keeps_its_order_against_the_cells_above() {
    // The same continuation of X4's rail on m2, on a row of transistors'
    // own track and on a track in `rows`: they keep their order below the
    // row of cells above, as the exemption is a row of cells' own track's.
    for (rows, track) in [
        (
            "                pair := row(
                    \"M1 M2\",
                    above = [t := track(wire(\"vss\", contacts(top, \"vss\"), layer = \"m2\", to = [\"right\"]))],
                    sd = \"down\",
                ),
",
            "a transistor row's own track",
        ),
        (
            "                t := track(wire(\"vss\", contacts(top, \"vss\"), layer = \"m2\", to = [\"right\"])),
                pair := row(\"M1 M2\", sd = \"up\"),
",
            "a channel track",
        ),
    ] {
        let text = format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(top, pair, ground),
                right_end(top, pair, ground),
            ],
            rows = [
                top := cells(\"X4\"),
{rows}                ground := rail(\"vss\"),
            ],
        ),
    ],
)
"
        );
        let found = expanded(&text).unwrap();
        closed(&found);
        assert_eq!(orders_naming(&found, "row.top"), ["above(top, t)"], "{track}");
    }
}

#[test]
fn a_column_on_a_short_pin_on_its_own_metal_goes_on_over_the_cell_whatever_the_keywords_order() {
    // `up`, on m3, stands on XV's h pin, on m3, which XV fills, short of
    // its top edge, and runs up to the top edge: expanded whether the frame
    // writes its columns before its straps or after, as a parent's metal
    // may stand over a block on m1 to m5, whose fill gives way to it.
    let columns = "columns = [
                left_end(strips),
                up := column(\"mid\", over = contact_set(strips, \"mid\"), to = \"top\"),
                right_end(strips),
            ],";
    let rows = "rows = [strips := cells(\"XV\")],";
    let straps = "straps = [strap(\"mid\", [contacts(strips, \"mid\"), up], layer = \"m3\")],";
    for (first, last) in [(columns, straps), (straps, columns)] {
        let text = format!(
            "layout(
    frames = [
        frame(
            {first}
            {rows}
            {last}
        ),
    ],
)
"
        );
        let found = expanded(&text).unwrap();
        closed(&found);
    }
}

#[test]
fn exclude_fill_of_passive_rows_and_cells_writes_their_fill_exclusions() {
    let diagram = |statement: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(stages, chain, body, cap),
                right_end(stages, chain, body, cap),
            ],
            rows = [
                stages := cells(\"X1 X2\"),
                chain := resistors(\"R1 R2\", body := rail(\"vss\"), tap = \"down\"),
                cap := capacitors(\"C1\", contacts = \"left\"),
            ],
        ),
    ],
    statements = [
        {statement},
    ],
)
"
        )
    };
    let excluded = |found: &Expanded| -> Vec<(Vec<String>, Vec<String>, String)> {
        found
            .fill_exclusions
            .iter()
            .map(|f| (f.members.clone(), f.rows.clone(), f.why.clone()))
            .collect()
    };

    let passives = expanded(&diagram(
        "exclude_fill(chain, cap, why = \"passive rows alone\")",
    ))
    .unwrap();
    closed(&passives);
    assert_eq!(
        excluded(&passives),
        [(
            vec![],
            vec!["chain".into(), "cap".into()],
            "passive rows alone".into()
        )]
    );

    let mixed = expanded(&diagram(
        "exclude_fill(stages, chain, cap, why = \"cells and passives together\")",
    ))
    .unwrap();
    closed(&mixed);
    assert_eq!(
        excluded(&mixed),
        [(
            vec!["X1".into(), "X2".into()],
            vec!["chain".into(), "cap".into()],
            "cells and passives together".into()
        )]
    );
}

#[test]
fn a_subcells_row_in_exclude_fill_keeps_mains_fill_exclusions() {
    // A row of cells whose `subcell` is set has an empty pattern; `exclude_fill`
    // over that row and a row of instances writes only the instances row's
    // members into `Expanded.fill_exclusions`, matching pre-existing behaviour.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(sub, stages),
                right_end(sub, stages),
            ],
            rows = [
                sub := cells(\"X3\"),
                stages := cells(\"X1 X2\"),
            ],
        ),
    ],
    statements = [
        exclude_fill(sub, stages, why = \"subcell and instances\"),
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
    let document = read(text, &schema).unwrap();
    let parameters = DynamicMessage::new_by_name(pool, MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let switches = switches(&document, &parameters, pdk);
    let mut variant = resolve(&document, &switches, &values, &facts).unwrap();
    let declarations = crate::declarations(&variant, "test.stk", text).unwrap();
    let rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .unwrap();
    // Shape `sub` as a subcell row (empty pattern, `subcell: Some(...)`) after
    // row placement so `expand` exercises `written.rs` on it directly.
    let sub = variant
        .things
        .iter_mut()
        .find(|t| t.label.as_deref() == Some("sub"))
        .unwrap();
    let stick_frontend::variant::Def::Cells(cells) = &mut sub.def else {
        panic!("expected Cells");
    };
    cells.pattern.text.clear();
    cells.pattern.left.clear();
    cells.pattern.right = None;
    cells.subcell = Some("child".into());
    let found = super::expand_freeing(&variant, &rows, &facts, &super::Free::Nothing).unwrap();
    closed(&found);
    let excluded: Vec<(Vec<&str>, &str)> = found
        .fill_exclusions
        .iter()
        .map(|f| {
            (
                f.members.iter().map(String::as_str).collect(),
                f.why.as_str(),
            )
        })
        .collect();
    assert_eq!(excluded, [(vec!["X1", "X2"], "subcell and instances")]);
}

#[test]
fn an_unexpected_row_kind_in_exclude_fill_fails_expansion() {
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(cap, ground),
                right_end(cap, ground),
            ],
            rows = [
                cap := capacitors(\"C1\", contacts = \"left\"),
                ground := rail(\"vss\"),
            ],
        ),
    ],
    statements = [
        exclude_fill(cap, why = \"capacitor\"),
    ],
)
";
    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
    let document = read(text, &schema).unwrap();
    let parameters = DynamicMessage::new_by_name(pool, MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let switches = switches(&document, &parameters, pdk);
    let mut variant = resolve(&document, &switches, &values, &facts).unwrap();
    let declarations = crate::declarations(&variant, "test.stk", text).unwrap();
    let rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .unwrap();
    // Mutate after `declarations` so the failure comes from `written.rs` in `expand`.
    let ground = variant
        .things
        .iter()
        .position(|t| t.label.as_deref() == Some("ground"))
        .unwrap();
    let stick_frontend::variant::StatementKind::ExcludeFill { rows: listed } =
        &mut variant.statements[0].kind
    else {
        panic!("expected ExcludeFill");
    };
    listed.push(stick_frontend::Id(ground as u32));
    assert_eq!(
        super::expand_freeing(&variant, &rows, &facts, &super::Free::Nothing).map_err(messages),
        Err(vec![
            "`exclude_fill` names `ground`, a `rail`: the statement takes rows of cells, \
             resistors, capacitors or capacitor units alone, a fault of Ledare's"
                .to_string()
        ])
    );
}

/// The diagram `text` expanded as [`expanded_on_rows`] expands it, its
/// facts edited by `facts` first, and its `Variant` edited by `edit` once
/// its rows are placed, so that a row of cells may place a subcell that
/// the fixtures' library has no cell of.
fn expanded_placed_then(
    text: &str,
    facts: impl FnOnce(&mut Facts),
    edit: impl FnOnce(&mut stick_frontend::Variant),
) -> Result<Expanded, Vec<String>> {
    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let mut decoded = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    facts(&mut decoded);
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).map_err(messages)?;
    let document = read(text, &schema).map_err(messages)?;
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).map_err(messages)?;
    let switches = switches(&document, &parameters, pdk);
    let mut variant = resolve(&document, &switches, &values, &decoded).map_err(messages)?;
    let declarations = crate::declarations(&variant, "test.stk", text).map_err(messages)?;
    let rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .map_err(|problems| vec![problems])?;
    edit(&mut variant);
    super::expand_freeing(&variant, &rows, &decoded, &super::Free::Nothing).map_err(messages)
}

/// The part of a subcell `half` that draws MA, of the fixtures' group of MA
/// and MB, which asks for a common centroid.
fn half_of_ma() -> stick_frontend::Part {
    stick_frontend::Part {
        name: "half".to_string(),
        devices: vec!["MA".to_string()],
        ..Default::default()
    }
}

#[test]
fn a_subcell_that_holds_some_of_a_group_pins_every_gap_between_its_rows() {
    // MA over a ground rail, as the subcell `half` whose part draws MA and
    // not MB: its gap that the lowering derives is refused.
    let text = |statements: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(a, ground),
                right_end(a, ground),
            ],
            rows = [
                a := row(\"MA\", sd = \"up\"),
                ground := rail(\"vss\"),
            ],
        ),
    ],
    statements = [{statements}],
)
"
        )
    };
    let as_half = |variant: &mut stick_frontend::Variant| variant.part = Some(half_of_ma());
    assert_eq!(
        expanded_placed_then(&text(""), |_| {}, as_half).err(),
        Some(vec![
            "the subcell `half` draws 2 of the 4 fingers of the group MA+MB, some and not all, \
             and the lowering derives the gap a to ground, which would move its fingers against \
             the group's others outside it, where its placer's guard sees it as one count: a \
             subcell that holds some of a group's units and not all states every gap between \
             its rows (`exact_gap`) and has one frame"
                .to_string()
        ])
    );
    // Pinned: nothing.
    assert!(expanded_placed_then(&text("exact_gap(a, ground, 600)"), |_| {}, as_half).is_ok());
    // The block's own layout, of no part: as before.
    assert!(expanded_placed_then(&text(""), |_| {}, |_| {}).is_ok());
}

#[test]
fn a_subcell_that_draws_a_capacitor_in_part_holds_its_count_of_its_units() {
    // C1 and C2, a group that asks for a common centroid here, C1 of four
    // units: the subcell `half`, whose part draws one of C1's units, some
    // and not all, holds that one against the group's five, not C1's four,
    // as the host's guard reads a part (`Part::holds`).
    let text = |statements: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(one, ground),
                right_end(one, ground),
            ],
            rows = [
                one := capacitors(\"C1\", contacts = \"left\"),
                ground := rail(\"vss\"),
            ],
        ),
    ],
    statements = [{statements}],
)
"
        )
    };
    let grouped = |facts: &mut Facts| {
        facts.units.insert("C1".to_string(), 4);
        facts.groups.push(stick_frontend::MatchGroup {
            members: vec!["C1".to_string(), "C2".to_string()],
            equal_metal_coverage: false,
            no_unrelated_conductors: false,
            common_centroid: true,
            equal_second_moments: false,
        });
    };
    let as_half = |variant: &mut stick_frontend::Variant| {
        variant.part = Some(stick_frontend::Part {
            name: "half".to_string(),
            devices: vec!["C1".to_string()],
            units: vec![("C1".to_string(), 1)],
            ..Default::default()
        })
    };
    let found = expanded_placed_then(&text(""), grouped, as_half)
        .err()
        .unwrap_or_default();
    assert!(
        found.iter().any(|m| m.starts_with(
            "the subcell `half` draws 1 of the 5 units of the group C1+C2, some and not all, and \
             the lowering derives the gap one to ground"
        )),
        "{found:?}"
    );
    // Pinned: nothing.
    assert!(expanded_placed_then(&text("exact_gap(one, ground, 5000)"), grouped, as_half).is_ok());
}

#[test]
fn a_row_of_cells_counts_its_subcells_units_of_a_group() {
    // A row of cells of the subcell `half`, of MA, between two rows of MB
    // across gaps that the lowering derives: MB stands above and below MA,
    // refused as rows of transistors are. Placed as a row of the fixtures'
    // plug, X3, then read as the subcell's.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(top, halves, b, ground),
                right_end(top, halves, b, ground),
            ],
            rows = [
                top := row(\"MB\", sd = \"up\"),
                halves := cells(\"X3\"),
                b := row(\"MB\", sd = \"up\"),
                ground := rail(\"vss\"),
            ],
        ),
    ],
)
";
    let calls_half = |variant: &mut stick_frontend::Variant| {
        let row = (variant.things.iter_mut())
            .find(|t| t.label.as_deref() == Some("halves"))
            .unwrap();
        let stick_frontend::variant::Def::Cells(cells) = &mut row.def else {
            panic!("a row of cells");
        };
        cells.subcell = Some("half".into());
        variant.callees = vec![half_of_ma()];
    };
    let found = expanded_placed_then(text, |_| {}, calls_half)
        .err()
        .unwrap_or_default();
    assert!(
        found.iter().any(|m| m.starts_with(
            "MA+MB stand in rows `top` to `b` in unequal shares, and the lowering derives the \
             gaps top to halves, halves to b, which could move the members' centroids apart"
        )),
        "{found:?}"
    );
    // The plug's row, of no subcell: as before.
    assert!(expanded_placed_then(text, |_| {}, |_| {}).is_ok());
    // MA's row of cells over MB's row, MA and MB of one size: their
    // centroids are a row apart whatever the gap, which changes their second
    // moments alike, so nothing is refused.
    let above = (text.replace("                top := row(\"MB\", sd = \"up\"),\n", ""))
        .replace("(top, halves", "(halves");
    let found = expanded_placed_then(&above, |_| {}, calls_half);
    assert!(found.is_ok(), "{found:?}");
}

#[test]
fn a_row_of_cells_counts_its_subcells_share_of_a_capacitor_drawn_in_part() {
    // C1 and C2, a group that asks for a common centroid here, of three
    // units each: above the gap that the lowering derives, the tile `t0`'s
    // one unit of C1 and two of C2 and a unit of C1 drawn here; below it, the
    // tile `t1`'s one unit of each. By the units that each tile's part
    // counts, a third of each member stands below the gap, and the guard
    // takes it; by each device's whole count, as a row of cells counted a
    // subcell's before its share was counted, 3 of C1's 7 places and 3 of
    // C2's 6 would stand there, refused. The plug's and the bar's rows are
    // placed, then read as the tiles'.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, units, lower, ground),
                right_end(upper, units, lower, ground),
            ],
            rows = [
                upper := cells(\"X3\"),
                units := capacitor_units(\"C1\", legs = \"down\"),
                lower := cells(\"X4\"),
                ground := rail(\"vss\"),
            ],
        ),
    ],
    statements = [exact_gap(upper, units, 5000)],
)
";
    let grouped = |facts: &mut Facts| {
        facts.units.insert("C1".to_string(), 3);
        facts.units.insert("C2".to_string(), 3);
        facts.groups.push(stick_frontend::MatchGroup {
            members: vec!["C1".to_string(), "C2".to_string()],
            equal_metal_coverage: false,
            no_unrelated_conductors: false,
            common_centroid: true,
            equal_second_moments: false,
        });
    };
    // The tiles' parts, each with its share of each capacitor, or none.
    let tile = |name: &str, units: &[(&str, i64)]| stick_frontend::Part {
        name: name.to_string(),
        devices: vec!["C1".to_string(), "C2".to_string()],
        units: (units.iter())
            .map(|&(device, count)| (device.to_string(), count))
            .collect(),
        ..Default::default()
    };
    let calls_tiles = |shares: bool| {
        move |variant: &mut stick_frontend::Variant| {
            for (label, name) in [("upper", "t0"), ("lower", "t1")] {
                let row = (variant.things.iter_mut())
                    .find(|t| t.label.as_deref() == Some(label))
                    .unwrap();
                let stick_frontend::variant::Def::Cells(cells) = &mut row.def else {
                    panic!("a row of cells");
                };
                cells.subcell = Some(name.into());
            }
            variant.callees = if shares {
                vec![
                    tile("t0", &[("C1", 1), ("C2", 2)]),
                    tile("t1", &[("C1", 1), ("C2", 1)]),
                ]
            } else {
                vec![tile("t0", &[]), tile("t1", &[])]
            };
        }
    };
    let found = expanded_placed_then(text, grouped, calls_tiles(true));
    assert!(found.is_ok(), "{found:?}");
    let found = expanded_placed_then(text, grouped, calls_tiles(false))
        .err()
        .unwrap_or_default();
    assert!(
        found.iter().any(|m| m.starts_with(
            "C1+C2 stand in rows `upper` to `lower` in unequal shares, and the lowering derives \
             the gap units to lower"
        )),
        "{found:?}"
    );
}

#[test]
fn a_whole_capacitors_row_counts_its_units() {
    // C1, whole in a row of its own, and MA, whose fingers stand in a row
    // above it and one below, a group that asks for a common centroid
    // here, across gaps that the lowering derives: refused, as C1's units
    // count.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(top, one, bottom, ground),
                right_end(top, one, bottom, ground),
            ],
            rows = [
                top := row(\"MA\", sd = \"up\"),
                one := capacitors(\"C1\", contacts = \"left\"),
                bottom := row(\"MA\", sd = \"up\"),
                ground := rail(\"vss\"),
            ],
        ),
    ],
)
";
    let grouped = |members: &[&str]| {
        let members: Vec<String> = members.iter().map(|m| m.to_string()).collect();
        move |facts: &mut Facts| {
            facts.groups.push(stick_frontend::MatchGroup {
                members,
                equal_metal_coverage: false,
                no_unrelated_conductors: false,
                common_centroid: true,
                equal_second_moments: false,
            });
        }
    };
    let found = expanded_placed_then(text, grouped(&["C1", "MA"]), |_| {})
        .err()
        .unwrap_or_default();
    assert!(
        found.iter().any(|m| m.starts_with(
            "C1+MA stand in rows `top` to `bottom` in unequal shares, and the lowering derives \
             the gaps top to one, one to bottom"
        )),
        "{found:?}"
    );
    // C1 and C2, of one size, each whole in a row of its own: their
    // centroids are a row apart whatever the gap, which changes their second
    // moments alike, so nothing is refused.
    let apart = "layout(
    frames = [
        frame(
            columns = [
                left_end(one, two, ground),
                right_end(one, two, ground),
            ],
            rows = [
                one := capacitors(\"C1\", contacts = \"left\"),
                two := capacitors(\"C2\", contacts = \"left\"),
                ground := rail(\"vss\"),
            ],
        ),
    ],
)
";
    let found = expanded_placed_then(apart, grouped(&["C1", "C2"]), |_| {});
    assert!(found.is_ok(), "{found:?}");
    // C1 over MA, each in a row of its own, of two sizes: refused, as a gap
    // would part their second moments.
    let unlike = text.replace("                top := row(\"MA\", sd = \"up\"),\n", "");
    let unlike = unlike.replace("(top, one", "(one");
    let found = expanded_placed_then(&unlike, grouped(&["C1", "MA"]), |_| {})
        .err()
        .unwrap_or_default();
    assert!(
        found.iter().any(|m| m.starts_with(
            "C1+MA stand in rows `one` to `bottom` in unequal shares, and the lowering derives \
             the gap one to bottom"
        )),
        "{found:?}"
    );
}

/// The diagram `text` expanded as [`expanded_on_rows`] expands it, on its
/// rows as placed and then edited by `edit`, with those rows.
pub(super) fn expanded_on_edited_rows(
    text: &str,
    edit: impl FnOnce(&mut Rows),
) -> Result<(Expanded, Rows), Vec<String>> {
    expanded_on_edited_facts(text, edit, |_| {})
}

/// [`expanded_on_edited_rows`], the block's facts edited by `facts` before
/// the expansion reads them, after the rows are placed.
pub(super) fn expanded_on_edited_facts(
    text: &str,
    edit: impl FnOnce(&mut Rows),
    edit_facts: impl FnOnce(&mut Facts),
) -> Result<(Expanded, Rows), Vec<String>> {
    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).map_err(messages)?;
    let document = read(text, &schema).map_err(messages)?;
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).map_err(messages)?;
    let switches = switches(&document, &parameters, pdk);
    let variant = resolve(&document, &switches, &values, &facts).map_err(messages)?;
    let declarations = crate::declarations(&variant, "test.stk", text).map_err(messages)?;
    let mut rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .map_err(|problems| vec![problems])?;
    edit(&mut rows);
    let mut facts = facts;
    edit_facts(&mut facts);
    let expanded =
        super::expand_freeing(&variant, &rows, &facts, &super::Free::Nothing).map_err(messages)?;
    Ok((expanded, rows))
}

/// Two rows' gate straps of "bias", `upper`'s over `lower`'s, on one wire
/// between them, as gates_facing.stk writes them.
const GATES_FACING: &str = "                upper := row(\"MA\", sd = \"up\"),
                t_bias := track(wire(\"bias\", gate(upper, \"bias\"), gate(lower, \"bias\"))),
                lower := row(\"M0\", sd = \"down\"),
                ground := rail(\"vss\"),
";

/// GATES_FACING's rows with a wire whose two joins state `cuts` that
/// differ, which name the joins' vias, so that the pair is joined on the
/// wire's track, by two vias.
const GATES_FACING_UNTAKEN: &str = "                upper := row(\"MA\", sd = \"up\"),
                t_bias := track(wire(\"bias\", gate(upper, \"bias\", cuts = \"two_x\"), gate(lower, \"bias\", cuts = \"two_y\"))),
                lower := row(\"M0\", sd = \"down\"),
                ground := rail(\"vss\"),
";

/// The window of the contact named `name` among `rows`'.
pub(super) fn window_named(rows: &Rows, name: &str) -> cell_rust_proto::ledare::Rect {
    rows.rows
        .iter()
        .flat_map(|r| &r.contacts)
        .find(|c| c.name == name)
        .and_then(|c| c.shape.as_option())
        .and_then(|s| s.rect.as_option())
        .cloned()
        .unwrap_or_else(|| panic!("no contact {name}"))
}

/// GATES_FACING expanded with `lower`'s gate strap moved across so that
/// its window's left edge stands `left` nm right of `upper`'s, both
/// windows `width` nm wide where given, with the rows that it was expanded
/// on.
fn gates_facing_at(left: i64, width: Option<i64>) -> Result<(Expanded, Rows), Vec<String>> {
    gates_facing_on(&layout("upper, lower, ground", GATES_FACING), left, width)
}

/// [`gates_facing_at`] of `text`, a layout of GATES_FACING's rows.
fn gates_facing_on(
    text: &str,
    left: i64,
    width: Option<i64>,
) -> Result<(Expanded, Rows), Vec<String>> {
    expanded_on_edited_rows(text, |rows| {
        let upper = window_named(rows, "upper.bias.gate.0");
        for c in rows.rows.iter_mut().flat_map(|r| r.contacts.iter_mut()) {
            let rect = c.shape.get_or_insert_default().rect.get_or_insert_default();
            let w = width.unwrap_or(rect.x1 - rect.x0);
            match c.name.as_str() {
                "upper.bias.gate.0" => rect.x1 = rect.x0 + w,
                "lower.bias.gate.0" => {
                    rect.x0 = upper.x0 + left;
                    rect.x1 = rect.x0 + w;
                }
                _ => {}
            }
        }
    })
}

/// The vias that the graph's accesses land on, each once.
fn landings(expanded: &Expanded) -> std::collections::BTreeSet<String> {
    expanded
        .graph
        .as_option()
        .unwrap()
        .accesses
        .iter()
        .map(|a| a.landing.clone())
        .collect()
}

/// GATES_FACING's pair's construction's name.
const GATES_SITE: &str = "t_bias.bias/upper.bias.gate.0-lower.bias.gate.0";

/// The sites of `expanded`'s graph, each its name, its family and its
/// alternatives' names.
fn sites_of(expanded: &Expanded) -> Vec<(String, String, Vec<String>)> {
    expanded
        .graph
        .as_option()
        .unwrap()
        .sites
        .iter()
        .map(|s| {
            (
                s.name.clone(),
                s.family.clone(),
                s.alternatives.iter().map(|a| a.name.clone()).collect(),
            )
        })
        .collect()
}

#[test]
fn aligned_gate_straps_share_one_via() {
    // Aligned for one via over both: they share it, the upper one's, as
    // before the catalogue, and make no construction.
    let (found, rows) = gates_facing_at(0, None).unwrap();
    closed(&found);
    let (upper, lower) = (
        window_named(&rows, "upper.bias.gate.0"),
        window_named(&rows, "lower.bias.gate.0"),
    );
    assert_eq!((upper.x0, upper.x1), (lower.x0, lower.x1));
    assert_eq!(
        landings(&found),
        ["t_bias.bias/upper.bias.gate.0.via".to_string()].into()
    );
    assert!(found.constructions.is_empty());
    // Windows 690 nm wide, overlapping by 230 nm, an escape on gf180mcuD's
    // m1: their points meet at one place, where one via stands on both. A
    // grid step less, and they don't: a construction joins them.
    let (found, _) = gates_facing_at(460, Some(690)).unwrap();
    assert_eq!(landings(&found).len(), 1);
    assert!(found.constructions.is_empty());
    let (found, _) = gates_facing_at(465, Some(690)).unwrap();
    assert_eq!(found.constructions, [GATES_SITE]);
}

#[test]
fn a_wire_of_two_facing_gate_straps_alone_is_a_direct_site() {
    // Not aligned for one via, within the family's envelope, six times m1's
    // pitch of 460 nm on gf180mcuD: one site of `opposing_joins_direct`,
    // its every alternative offered, gate straps being no excepted
    // contacts; the graph holds the straps' pins and nothing else of the
    // wire.
    for left in [170, 465, 2760] {
        let (found, _) = gates_facing_at(left, Some(230)).unwrap();
        closed(&found);
        assert_eq!(
            sites_of(&found),
            [(
                GATES_SITE.to_string(),
                "opposing_joins_direct".to_string(),
                [
                    "aligned_m1",
                    "jog_right",
                    "jog_left",
                    "bridged_right",
                    "bridged_left",
                    "bridged_straight"
                ]
                .map(String::from)
                .to_vec()
            )],
            "{left}"
        );
        let graph = found.graph.as_option().unwrap();
        assert!(graph.segments.is_empty(), "{left}: {:?}", graph.segments);
        assert!(graph.accesses.is_empty(), "{left}");
        assert_eq!(found.constructions, [GATES_SITE]);
    }
}

#[test]
fn a_pair_beyond_the_envelope_takes_its_familys_fallback() {
    // A grid step past 2760 nm: the plain bridge of two vias, its vias and
    // escapes and bridge the graph's own, named after the construction, and
    // no site. The lower strap stands right of the upper one, so the bridge
    // runs right, from the upper via to the lower one.
    let (found, _) = gates_facing_at(2765, Some(230)).unwrap();
    closed(&found);
    let graph = found.graph.as_option().unwrap();
    assert!(graph.sites.is_empty());
    assert_eq!(found.constructions, [GATES_SITE]);
    let segments: Vec<String> = graph
        .segments
        .iter()
        .map(|s| format!("{} {} {}", s.name, s.start, s.end))
        .collect();
    assert_eq!(
        segments,
        [
            format!("{GATES_SITE}.eu upper.bias.gate.0 {GATES_SITE}.vu"),
            format!("{GATES_SITE}.el lower.bias.gate.0 {GATES_SITE}.vl"),
            format!("{GATES_SITE}.bridge {GATES_SITE}.vu {GATES_SITE}.vl"),
        ]
    );
    let bridge = graph.segments.last().unwrap();
    assert_eq!(
        bridge.direction.as_known(),
        Some(graph_rust_proto::ledare::routing::segment::Direction::RIGHT)
    );
}

#[test]
fn joins_whose_cuts_name_their_vias_join_on_a_track_by_two_vias() {
    // Their `cuts` differ, two cuts along x and along y: a statement names
    // each slot, which leaves out every alternative of one via for both,
    // and the wire keeps a run of its own between two free ends, which the
    // two vias land on.
    let text = layout("upper, lower, ground", GATES_FACING_UNTAKEN);
    let (found, _) = gates_facing_on(&text, 490, Some(230)).unwrap();
    closed(&found);
    assert_eq!(
        sites_of(&found),
        [(
            GATES_SITE.to_string(),
            "opposing_joins_on_track".to_string(),
            vec!["two_vias".to_string()]
        )]
    );
    let graph = found.graph.as_option().unwrap();
    let pieces: Vec<(&str, &str, &str)> = graph
        .segments
        .iter()
        .map(|s| (s.name.as_str(), s.start.as_str(), s.end.as_str()))
        .collect();
    assert_eq!(
        pieces,
        [(
            "t_bias.bias/left-right",
            "t_bias.bias.left",
            "t_bias.bias.right"
        )]
    );
    let said: Vec<String> = found
        .statements
        .iter()
        .map(expanded_text::statement_text)
        .collect();
    assert_eq!(
        said,
        [
            format!("two cuts along x at [{GATES_SITE}.upper_via]"),
            format!("two cuts along y at [{GATES_SITE}.lower_via]"),
        ]
    );
}

/// GATES_FACING's rows with a column `a` of "bias" between the rows' ends,
/// and its wire's joins `joins`.
fn gates_facing_with_a(joins: &str) -> String {
    format!(
        "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower, ground),
                a := column(\"bias\"),
                right_end(upper, lower, ground),
            ],
            rows = [
                upper := row(\"MA\", sd = \"up\"),
                t_bias := track(wire(\"bias\", {joins})),
                lower := row(\"M0\", sd = \"down\"),
                ground := rail(\"vss\"),
            ],
        ),
    ],
)
"
    )
}

#[test]
fn a_pair_beside_a_column_lands_on_the_track_between_the_column_and_a_free_end() {
    // The column written after both: the pair's vias land between a free
    // left end and the column's station, the run's one piece, whatever the
    // lowering chooses. No piece ends at either strap's via.
    let text = gates_facing_with_a("gate(upper, \"bias\"), gate(lower, \"bias\"), a");
    let (found, _) = gates_facing_on(&text, 465, Some(230)).unwrap();
    closed(&found);
    let graph = found.graph.as_option().unwrap();
    assert_eq!(graph.sites.len(), 1);
    let site = &graph.sites[0];
    assert_eq!(site.family, "opposing_joins_on_track");
    let names: Vec<&str> = site.alternatives.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "aligned",
            "two_vias",
            "reach_upper_right",
            "reach_upper_left",
            "reach_lower_right",
            "reach_lower_left"
        ]
    );
    for a in &site.alternatives {
        for n in &a.nodes {
            if let Some(node::Kind::Via(v)) = &n.kind {
                let on = v.on.as_option().expect("a via on the track");
                assert_eq!(
                    (on.first.as_str(), on.second.as_str(), on.layer.as_str()),
                    ("t_bias.bias.left", "a@t_bias", "m2"),
                    "{}",
                    v.name
                );
            }
        }
    }
    let pieces: Vec<&str> = graph.segments.iter().map(|s| s.name.as_str()).collect();
    assert!(pieces.contains(&"t_bias.bias/left-a"), "{pieces:?}");
}

#[test]
fn a_column_in_brackets_with_one_of_two_gate_straps_that_share_a_via_is_refused() {
    // The overlap above, one via on both gate straps, kept by the upper one,
    // with `a` in brackets with the upper one's join and the lower one's
    // written after the brackets: the shared via is the lower one's stop
    // too, so `a` can't land on it and stand left of the lower one.
    let text = gates_facing_with_a("[gate(upper, \"bias\"), a], gate(lower, \"bias\")");
    let refused = gates_facing_on(&text, 460, Some(690))
        .err()
        .unwrap_or_default();
    let message = "the rows place `lower`'s gate straps of \"bias\" at or left of `upper`'s gate \
                   straps of \"bias\", which the wire of \"bias\" on `t_bias` writes before it in \
                   brackets with `a`, so the column can't stand among them and left of it: write \
                   the joins in the order that the rows place them";
    assert_eq!(refused, [message], "{refused:#?}");
    // In brackets with both, `a` lands on the via that they share.
    let text = gates_facing_with_a("[gate(upper, \"bias\"), gate(lower, \"bias\"), a]");
    let (found, _) = gates_facing_on(&text, 460, Some(690)).unwrap();
    closed(&found);
    assert_eq!(landings(&found).len(), 1);
    let via = (found.graph.as_option().unwrap().nodes.iter())
        .find_map(|n| match &n.kind {
            Some(node::Kind::Via(v)) if v.name == "a@t_bias" => v.on.as_option().cloned(),
            _ => None,
        })
        .expect("the landing of `a`");
    assert_eq!(
        (via.first.as_str(), via.second.as_str()),
        (
            "t_bias.bias/upper.bias.gate.0.via",
            "t_bias.bias/upper.bias.gate.0.via"
        )
    );
}

#[test]
fn resistor_tap_up_orders_body_above_and_records_frame_fill_images() {
    // A column joining `chain` (tap = "up") and its `body` puts `body` ABOVE
    // `chain`, so the vertical m3 piece runs up from `chain` to `body`.
    let tap_up_col = "layout(
    frames = [
        frame(
            columns = [
                left_end(body, chain),
                right_end(body, chain),
                vss_col := column(\"vss\"),
            ],
            rows = [
                chain := resistors(\"R2\", body := rail(\"vss\"), tap = \"up\"),
            ],
            straps = [
                strap(\"vss\", body, vss_col, layer = \"m2\"),
                strap(\"vss\", contacts(chain, \"vss\"), vss_col, layer = \"m2\"),
            ],
        ),
    ],
)
";
    let found = expanded(tap_up_col).unwrap();
    closed(&found);
    let graph = found.graph.as_option().expect("graph");
    assert!(
        graph
            .segments
            .iter()
            .any(|s| s.name == "vss_col/chain-body"),
        "expected column piece from chain up to body: {:?}",
        graph.segments.iter().map(|s| &s.name).collect::<Vec<_>>()
    );

    // Multi-frame layout with a mirror_y resistor frame records its resistor
    // row pair in `Expanded.frame_fills[1].top_to_bottom[0].images`.
    let framed = "layout(
    frames = [
        core := frame(
            columns = [left_end(pair, tie), right_end(pair, tie)],
            rows = [
                pair := row(\"M1 M2\", sd = \"up\"),
                tie := rail(\"vss\"),
            ],
        ),
        res := frame(
            columns = [left_end(r1, b1, b3, r3), right_end(r1, b1, b3, r3)],
            rows = [
                r1 := resistors(\"R1\", b1 := rail(\"vss\"), tap = \"down\"),
                r3 := resistors(\"R3\", b3 := rail(\"vss\"), tap = \"up\", turned = [\"R3\"]),
            ],
            symmetry = [mirror_y(nets = schematic())],
        ),
    ],
    align = \"bottom\",
    statements = [least_gap(core, res, 1000)],
)
";
    let found = expanded(framed).unwrap();
    closed(&found);
    let [core_fill, res_fill] = &found.frame_fills[..] else {
        panic!("expected two frame fills: {:?}", found.frame_fills);
    };
    assert_eq!(core_fill.frame, "core");
    assert!(core_fill.top_to_bottom.is_empty());
    assert_eq!(res_fill.frame, "res");
    assert_eq!(res_fill.top_to_bottom.len(), 1);
    let pairs: Vec<(&str, &str)> = res_fill.top_to_bottom[0]
        .images
        .iter()
        .map(|p| (p.upper.as_str(), p.lower.as_str()))
        .collect();
    assert_eq!(pairs, [("r1", "r3")]);
}

#[test]
fn mirror_y_columns_emits_correspondence_and_deduplicates_bracketed_contacts() {
    // Columns standing beside contacts under `mirror_y(columns = {on_c: op_c})`
    // emit `(on_c@t_up, op_c@t_dn)` in the `MIRROR_Y` correspondence.
    let beside = "layout(
    frames = [
        frame(
            columns = [
                left_end(rail_u, upper, ground, lower, rail_l),
                right_end(rail_u, upper, ground, lower, rail_l),
                vss_c := column(\"vss\"),
                on_c := column(\"outn\", to = \"top\"),
                op_c := column(\"outp\", to = \"bottom\"),
            ],
            rows = [
                rail_u := rail(\"vss\", vss_c),
                t_up := track(wire(\"outn\", contacts(upper, \"outn\"), on_c)),
                upper := row(\"M1\", sd = \"up\"),
                ground := rail(\"vss\", vss_c),
                lower := row(\"M2\", sd = \"down\"),
                t_dn := track(wire(\"outp\", contacts(lower, \"outp\"), op_c)),
                rail_l := rail(\"vss\", vss_c),
            ],
            symmetry = [
                mirror_y(nets = schematic(), columns = {on_c: op_c}),
            ],
        ),
    ],
)
";
    let found = expanded(beside).unwrap();
    closed(&found);
    let graph = found.graph.as_option().unwrap();
    let corr = &graph.correspondences[0];
    assert_eq!(
        corr.transform.as_known(),
        Some(graph_rust_proto::ledare::routing::correspondence::Transform::MIRROR_Y)
    );
    let pairs: Vec<(&str, &str)> = corr
        .pairs
        .iter()
        .map(|p| (p.first.as_str(), p.second.as_str()))
        .collect();
    assert!(
        pairs.contains(&("on_c@t_up", "op_c@t_dn")) || pairs.contains(&("op_c@t_dn", "on_c@t_up")),
        "{pairs:?}"
    );
    // Where paired columns stand in brackets on a single contact, the
    // contact's via is the column's station and appears once in `pairs`.
    let bracketed = beside
        .replace(
            "wire(\"outn\", contacts(upper, \"outn\"), on_c)",
            "wire(\"outn\", [contacts(upper, \"outn\"), on_c])",
        )
        .replace(
            "wire(\"outp\", contacts(lower, \"outp\"), op_c)",
            "wire(\"outp\", [contacts(lower, \"outp\"), op_c])",
        )
        .replace(
            "                right_end(rail_u, upper, ground, lower, rail_l),\n                vss_c := column(\"vss\"),\n                on_c := column(\"outn\", to = \"top\"),\n                op_c := column(\"outp\", to = \"bottom\"),",
            "                on_c := column(\"outn\", to = \"top\"),\n                op_c := column(\"outp\", to = \"bottom\"),\n                right_end(rail_u, upper, ground, lower, rail_l),\n                vss_c := column(\"vss\"),",
        );
    let found_b = expanded(&bracketed).unwrap();
    closed(&found_b);
    let corr_b = &found_b.graph.as_option().unwrap().correspondences[0];
    let unique: std::collections::BTreeSet<(&str, &str)> = corr_b
        .pairs
        .iter()
        .map(|p| {
            if p.first <= p.second {
                (p.first.as_str(), p.second.as_str())
            } else {
                (p.second.as_str(), p.first.as_str())
            }
        })
        .collect();
    assert_eq!(unique.len(), corr_b.pairs.len(), "{:?}", corr_b.pairs);
}

#[test]
fn track_only_mirror_y_columns_without_row_axis_uses_free_about_fallback() {
    // In a frame whose rows have no `|`, a track-only `mirror_y(within = ...)`
    // pairing only columns has `free = [Y]` and still gets a valid native pin
    // pair in `about` so `graph_rows.rs` accepts it.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower, ground),
                right_end(upper, lower, ground),
                on_c := column(\"outn\", to = \"top\"),
                op_c := column(\"outp\", to = \"bottom\"),
            ],
            rows = [
                upper := row(\"M1\", sd = \"down\"),
                t_up := track(wire(\"outn\", contacts(upper, \"outn\"), on_c)),
                t_dn := track(wire(\"outp\", contacts(lower, \"outp\"), op_c)),
                lower := row(\"M2\", sd = \"up\"),
                ground := rail(\"vss\"),
            ],
            symmetry = [
                mirror_y(
                    nets = {\"outn\": \"outp\"},
                    columns = {on_c: op_c},
                    within = [t_up, t_dn],
                ),
            ],
        ),
    ],
)
";
    let found = expanded(text).unwrap();
    closed(&found);
    let corr = &found.graph.as_option().unwrap().correspondences[0];
    assert_eq!(
        corr.free.iter().map(|a| a.as_known()).collect::<Vec<_>>(),
        vec![Some(
            graph_rust_proto::ledare::routing::correspondence::Axis::Y
        )]
    );
    let about = corr.about.as_option().expect("non-empty about");
    assert!(
        !about.first.is_empty() && !about.second.is_empty(),
        "{about:?}"
    );
}

#[test]
fn whole_frame_mirror_y_columns_joins_axis_height_correspondence() {
    // In a two-frame layout, a whole-frame `mirror_y(columns = {on_c: op_c})`
    // puts the paired column stations into the statement's correspondence,
    // which supplies `AxisHeight.correspondence` for step 2's fill alongside
    // its self-image rail.
    let text = "layout(
    align = \"top\",
    frames = [
        frame(
            columns = [
                left_end(rail_u, upper, ground, lower, rail_l),
                right_end(rail_u, upper, ground, lower, rail_l),
                vss_c := column(\"vss\"),
                on_c := column(\"outn\", to = \"top\"),
                op_c := column(\"outp\", to = \"bottom\"),
            ],
            rows = [
                rail_u := rail(\"vss\", vss_c),
                t_up := track(wire(\"outn\", contacts(upper, \"outn\"), on_c)),
                upper := row(\"M1\", sd = \"up\"),
                ground := rail(\"vss\", vss_c),
                lower := row(\"M2\", sd = \"down\"),
                t_dn := track(wire(\"outp\", contacts(lower, \"outp\"), op_c)),
                rail_l := rail(\"vss\", vss_c),
            ],
            symmetry = [
                mirror_y(nets = schematic(), columns = {on_c: op_c}),
            ],
        ),
        frame(
            columns = [
                left_end(bias, ground_b),
                right_end(bias, ground_b),
            ],
            rows = [
                bias := row(\"M0\", sd = \"down\"),
                ground_b := rail(\"vss\"),
            ],
        ),
    ],
)
";
    let found = expanded(text).unwrap();
    closed(&found);
    let [axis] = &found.frame_fills[0].top_to_bottom[..] else {
        panic!("{:?}", found.frame_fills);
    };
    assert_eq!(axis.correspondence, axis.statement);
    assert_eq!(axis.rails, vec!["ground"]);
    let corr = found
        .graph
        .as_option()
        .unwrap()
        .correspondences
        .iter()
        .find(|c| c.name == axis.correspondence)
        .expect("correspondence present");
    assert!(
        corr.pairs.iter().any(|p| {
            (p.first == "on_c@t_up" && p.second == "op_c@t_dn")
                || (p.first == "op_c@t_dn" && p.second == "on_c@t_up")
        }),
        "{:?}",
        corr.pairs
    );
}

#[test]
fn mirror_y_columns_ends_as_placed_checks_paired_band_sides() {
    // Opposite sides of separate equal-width bands (`Left(upper)` and
    // `Right(lower)`) are refused by `ends_as_placed`.
    let opposite = "layout(
    frames = [
        frame(
            columns = [
                on_c := column(\"outn\", to = \"top\"),
                left_end(upper, ground, lower),
                right_end(upper, ground, lower),
                op_c := column(\"outp\", to = \"bottom\"),
            ],
            rows = [
                upper := row(\"M1\", sd = \"down\"),
                t_up := track(wire(\"outn\", on_c, contacts(upper, \"outn\"))),
                ground := rail(\"vss\"),
                t_dn := track(wire(\"outp\", contacts(lower, \"outp\"), op_c)),
                lower := row(\"M2\", sd = \"up\"),
            ],
            symmetry = [
                mirror_y(nets = schematic(), columns = {on_c: op_c}),
            ],
        ),
    ],
)
";
    let err = expanded(opposite).unwrap_err();
    assert!(
        err.iter().any(|m| m.contains("held at one x by `mirror_y`")
            && m.contains("no place lies between them")),
        "{err:?}"
    );
    // `Left(upper)` with `Within(lower)` on equal-width bands is also refused.
    let left_within = "layout(
    frames = [
        frame(
            columns = [
                on_c := column(\"outn\", to = \"top\"),
                left_end(upper, ground, lower),
                op_c := column(\"outp\", to = \"bottom\"),
                right_end(upper, ground, lower),
            ],
            rows = [
                upper := row(\"M1\", sd = \"down\"),
                t_up := track(wire(\"outn\", on_c, contacts(upper, \"outn\"))),
                ground := rail(\"vss\"),
                t_dn := track(wire(\"outp\", [contacts(lower, \"outp\"), op_c])),
                lower := row(\"M2\", sd = \"up\"),
            ],
            symmetry = [
                mirror_y(nets = schematic(), columns = {on_c: op_c}),
            ],
        ),
    ],
)
";
    let err = expanded(left_within).unwrap_err();
    assert!(
        err.iter().any(|m| m.contains("held at one x by `mirror_y`")
            && m.contains("no place lies between them")),
        "{err:?}"
    );
    // On unequal-width bands (`M1 M0` wide vs `M9` narrow), `Within(wide)`
    // with `Right(narrow)` has a valid x range and succeeds.
    let unequal = "layout(
    frames = [
        frame(
            columns = [
                left_end(wide, narrow, ground),
                right_end(narrow),
                on_c := column(\"outn\", to = \"top\"),
                op_c := column(\"outp\", to = \"bottom\"),
                right_end(wide, ground),
            ],
            rows = [
                t_pin := track(wire(\"tail\", contacts(wide, \"tail\"))),
                wide := row(\"M1 M0\", sd = \"up\"),
                t_up := track(wire(\"outn\", on_c, to = \"right\")),
                t_dn := track(wire(\"outp\", op_c, to = \"right\")),
                narrow := row(\"M9\", sd = \"up\"),
                t_pin2 := track(wire(\"bias\", gate(narrow, \"bias\"))),
                ground := rail(\"vss\"),
            ],
            symmetry = [
                mirror_y(
                    nets = {\"outn\": \"outp\"},
                    columns = {on_c: op_c},
                    within = [t_up, t_dn],
                ),
            ],
        ),
    ],
)
";
    let ok = expanded(unequal);
    assert!(ok.is_ok(), "{ok:?}");
}

#[test]
fn mirror_y_columns_emits_matched_edge_boundaries_when_interior_joins_unmatched() {
    // Reproduces Finding 1: `t_dn` adds `to = "right"` so the interior column
    // stations have mismatched horizontal directions and do not pair, while
    // `on_c.top` and `op_c.bottom` stay matched and must be emitted in the
    // `MIRROR_Y` correspondence to keep both columns at one x.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(rail_u, upper, ground, lower, rail_l),
                right_end(rail_u, upper, ground, lower, rail_l),
                vss_c := column(\"vss\"),
                on_c := column(\"outn\", to = \"top\"),
                op_c := column(\"outp\", to = \"bottom\"),
            ],
            rows = [
                rail_u := rail(\"vss\", vss_c),
                t_up := track(wire(\"outn\", contacts(upper, \"outn\"), on_c)),
                upper := row(\"M1\", sd = \"up\"),
                ground := rail(\"vss\", vss_c),
                lower := row(\"M2\", sd = \"down\"),
                t_dn := track(wire(\"outp\", contacts(lower, \"outp\"), op_c, to = \"right\")),
                rail_l := rail(\"vss\", vss_c),
            ],
            symmetry = [
                mirror_y(nets = schematic(), columns = {on_c: op_c}),
            ],
        ),
    ],
)
";
    let found = expanded(text).expect("expanded");
    let graph = found.graph.as_option().expect("graph");
    let corr = &graph.correspondences[0];
    let pairs: Vec<(&str, &str)> = corr
        .pairs
        .iter()
        .map(|p| (p.first.as_str(), p.second.as_str()))
        .collect();
    assert!(
        pairs.contains(&("on_c.top", "op_c.bottom"))
            || pairs.contains(&("op_c.bottom", "on_c.top")),
        "expected matched top/bottom boundary pair in correspondence: {pairs:?}"
    );
}

#[test]
fn free_mirror_y_about_track_anchors_single_run_and_refuses_ambiguous() {
    // Finding 2 (passing): `about = t_mid` has one straight wire whose net is
    // unpaired (`inp` with `nets = {"inp": "inn"}`), so expansion anchors the
    // free centre to a node of `t_mid` via `(anchor, anchor)`.
    let anchored = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, ground, lower),
                right_end(upper, ground, lower),
                vss_c := column(\"vss\"),
                a := column(\"vss\"),
                c := column(\"vss\"),
            ],
            rows = [
                upper := row(\"M1\", sd = \"up\"),
                ta := track(wire(\"vss\", vss_c, a)),
                t_mid := track(wire(\"inp\", gate(upper, \"inp\"), to = \"left\")),
                tc := track(wire(\"vss\", vss_c, c)),
                ground := rail(\"vss\", vss_c),
                lower := row(\"M2\", sd = \"down\"),
            ],
            symmetry = [
                mirror_y(
                    nets = {\"inp\": \"inn\"},
                    columns = {a: c},
                    within = [ta, tc],
                    about = t_mid,
                ),
            ],
        ),
    ],
)
";
    let found = expanded(anchored).expect("expanded");
    let graph = found.graph.as_option().expect("graph");
    let corr = &graph.correspondences[0];
    assert!(
        corr.pairs
            .iter()
            .any(|p| p.first == p.second && p.first.starts_with("t_mid.")),
        "expected self-pair anchoring free centre to `t_mid`: {:?}",
        corr.pairs
    );
    // Finding 3 (`legacy_about_one`): a plain `mirror_y` (without `columns`)
    // naming `about = t_mid` with one unpaired straight wire also anchors the
    // free centre to `t_mid`.
    let plain_about = "layout(
    frames = [
        frame(
            columns = [
                left_end(rail_u, upper, ground, lower),
                right_end(rail_u, upper, ground, lower),
                vss_c := column(\"vss\"),
            ],
            rows = [
                rail_u := rail(\"vss\", vss_c),
                upper := row(\"M1\", sd = \"up\"),
                ta := track(wire(\"vss\", vss_c, layer = \"m4\", to = \"right\")),
                t_mid := track(wire(\"inp\", gate(upper, \"inp\"), to = \"left\")),
                tc := track(wire(\"vss\", vss_c, layer = \"m4\", to = \"right\")),
                ground := rail(\"vss\", vss_c),
                lower := row(\"M2\", sd = \"down\"),
            ],
            symmetry = [
                mirror_y(
                    nets = {\"inp\": \"inn\"},
                    within = [ta, tc],
                    about = t_mid,
                ),
            ],
        ),
    ],
)
";
    let found_plain = expanded(plain_about).expect("plain about expanded");
    let plain_corr = &found_plain
        .graph
        .as_option()
        .expect("graph")
        .correspondences[0];
    assert!(
        plain_corr
            .pairs
            .iter()
            .any(|p| p.first == p.second && p.first.starts_with("t_mid.")),
        "expected self-pair anchoring free centre to `t_mid` in plain mirror_y: {:?}",
        plain_corr.pairs
    );
    // Finding 3 (`legacy_about_two`): `about = t_mid` holds two separate wires
    // (which Stick does not hold at one height), so its drawn height is
    // ambiguous and refused.
    let multi_wire = plain_about.replace(
        "t_mid := track(wire(\"inp\", gate(upper, \"inp\"), to = \"left\")),",
        "t_mid := track(wire(\"inp\", gate(upper, \"inp\"), to = \"left\"), wire(\"outn\", contacts(upper, \"outn\"), layer = \"m3\", to = \"right\")),",
    );
    let err = expanded(&multi_wire).unwrap_err();
    assert!(
        err.iter()
            .any(|m| m.contains("separate horizontal runs") && m.contains("ambiguous")),
        "{err:?}"
    );
    // Finding 2 (empty): `about = t_mid` draws no wire at all -> refused.
    let empty_about = anchored.replace(
        "t_mid := track(wire(\"inp\", gate(upper, \"inp\"), to = \"left\")),",
        "t_mid := track(),",
    );
    let err = expanded(&empty_about).unwrap_err();
    assert!(err.iter().any(|m| m.contains("draws no wire")), "{err:?}");
    // Single continued horizontal rail pin split into two `made.runs`
    // (`.left_end` and `.right_end` on the same rail `source`): both runs share
    // one height in the graph, so `about` collapses them to one component and
    // anchors cleanly.
    let continued_rail = "layout(
    frames = [
        frame(
            columns = [
                left_end(stages),
                right_end(stages),
                a := column(\"outn\", to = \"top\"),
                c := column(\"outp\", to = \"bottom\"),
            ],
            rows = [
                ta := track(wire(\"outn\", a, layer = \"m2\", to = \"right\")),
                t_mid := track(
                    wire(\"vss\", contacts(stages, \"vss\"), layer = \"m1\", to = [\"left\", \"right\"]),
                ),
                tc := track(wire(\"outp\", c, layer = \"m2\", to = \"right\")),
                stages := cells(\"X1\"),
            ],
            symmetry = [
                mirror_y(
                    nets = {\"outn\": \"outp\", \"vss\": \"tail\"},
                    columns = {a: c},
                    within = [ta, tc],
                    about = t_mid,
                ),
            ],
        ),
    ],
)
";
    let found_rail = expanded(continued_rail).expect("continued rail about expanded");
    let rail_corr = &found_rail.graph.as_option().expect("graph").correspondences[0];
    assert!(
        rail_corr
            .pairs
            .iter()
            .any(|p| p.first == p.second && p.first.starts_with("t_mid.")),
        "expected self-pair anchoring continued horizontal rail `t_mid`: {:?}",
        rail_corr.pairs
    );
}

#[test]
fn mirror_y_columns_allows_ineffective_pair_despite_placed_band_ends() {
    // Reproduces Finding 4 in expansion (`unmatched_placed.stk`): separate
    // equal-width bands place `op_c` left of `lower` and `on_c` right of
    // `upper`, which would conflict if `on_c` and `op_c` shared x, but `within`
    // excludes edges and `t_dn` reverses the join order so no pair equates
    // them. Expansion must accept it.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(rail_u, upper, ground),
                right_end(rail_u, upper, ground),
                op_c := column(\"outp\", to = \"bottom\"),
                left_end(lower, rail_l),
                right_end(lower, rail_l),
                on_c := column(\"outn\", to = \"top\"),
                vss_c := column(\"vss\"),
            ],
            rows = [
                rail_u := rail(\"vss\", vss_c),
                t_up := track(wire(\"outn\", contacts(upper, \"outn\"), on_c)),
                upper := row(\"M1\", sd = \"up\"),
                ground := rail(\"vss\", vss_c),
                lower := row(\"M2\", sd = \"down\"),
                t_dn := track(wire(\"outp\", op_c, contacts(lower, \"outp\"))),
                rail_l := rail(\"vss\", vss_c),
            ],
            symmetry = [
                mirror_y(
                    nets = schematic(),
                    columns = {on_c: op_c},
                    within = [t_up, t_dn],
                ),
            ],
        ),
    ],
)
";
    let ok = expanded(text);
    assert!(ok.is_ok(), "{ok:?}");
}

#[test]
fn mirror_y_columns_refuses_transitive_placed_band_end_conflict() {
    // Finding 5 in expansion: `c == mid` (statement 1) and `mid == a`
    // (statement 2) put `c`, `mid`, and `a` in one x-equality class (bridged
    // along `mid`'s vertical run between `tb_u` and `tb_l`). `c` stands left
    // of `upper` and `a` right of `lower` (separate equal-width bands, so the
    // front end accepts it, and expansion's `check_x_equalities` refuses it).
    let text = "layout(
    frames = [
        frame(
            columns = [
                c := column(\"vss\", to = \"top\"),
                left_end(upper, ground),
                right_end(upper, ground),
                left_end(lower),
                right_end(lower),
                a := column(\"vss\", to = \"bottom\"),
                mid := column(\"vss\"),
                vss_c := column(\"vss\"),
            ],
            rows = [
                t_pin := track(wire(\"inp\", gate(upper, \"inp\"))),
                upper := row(\"M1\", sd = \"down\"),
                tc := track(wire(\"vss\", c, vss_c)),
                tb_u := track(wire(\"vss\", mid, vss_c)),
                ground := rail(\"vss\", vss_c),
                tb_l := track(wire(\"vss\", mid, vss_c)),
                ta := track(wire(\"vss\", a, vss_c)),
                lower := row(\"M2\", sd = \"up\"),
            ],
            symmetry = [
                mirror_y(columns = {c: mid}, within = [tc, tb_u]),
                mirror_y(columns = {mid: a}, within = [tb_l, ta]),
            ],
        ),
    ],
)
";
    let err = expanded(text).unwrap_err();
    assert!(
        err.iter().any(|m| m.contains("held at one x by `mirror_y`")
            && m.contains("no place lies between them")),
        "{err:?}"
    );
}

#[test]
fn mirror_x_self_pair_column_does_not_emit_top_boundary_pair() {
    // Re-review Finding 1 (`legacy_mirror_x_boundary.stk`): top/bottom boundary
    // pairs are emitted only for explicit, distinct `mirror_y(columns = ...)`
    // pairs; `mirror_x(columns = {centre: centre, off: off})` must not emit
    // `off.top ~ off.top` when `off`'s interior join is unmatched.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(strips),
                centre := column(\"vss\", layer = \"m4\", to = \"top\", over = contact_set(strips, \"vss\")),
                right_end(strips),
                off := column(\"mid\", to = \"top\"),
            ],
            rows = [
                strips := cells(\"XV\"),
            ],
            straps = [
                strap(\"vss\", [contacts(strips, \"vss\"), centre], layer = \"m3\"),
                strap(\"mid\", contacts(strips, \"mid\"), off, layer = \"m3\"),
            ],
            symmetry = [
                mirror_x(columns = {centre: centre, off: off}),
            ],
        ),
    ],
)
";
    let found = expanded(text).expect("legacy mirror_x expanded");
    let corr = &found.graph.as_option().expect("graph").correspondences[0];
    assert!(
        !corr
            .pairs
            .iter()
            .any(|p| p.first == "off.top" || p.second == "off.top"),
        "expected no `off.top` boundary pair in mirror_x correspondence: {:?}",
        corr.pairs
    );
}

#[test]
fn mirror_y_columns_accepts_flush_cell_pin_left_of_direct_and_transitive_and_split_runs() {
    // Re-review Finding 2 (`no_metal_routed_direct.stk`): `a` and `b` stand
    // flush on `XV`'s m3 cell pins so `left_of(a, b, layers = ["m3"])` emits
    // no order in the graph and expansion accepts it.
    let direct = "layout(
    frames = [
        frame(
            columns = [
                left_end(strips),
                a := column(\"mid\", over = contact_set(strips, \"mid\")),
                b := column(\"tail\", over = contact_set(strips, \"tail\")),
                right_end(strips),
                ae := column(\"mid\", to = \"bottom\"),
                be := column(\"tail\", to = \"top\"),
            ],
            rows = [
                strips := cells(\"XV\"),
            ],
            straps = [
                strap(\"mid\", [contacts(strips, \"mid\"), a], ae, layer = \"m3\"),
                strap(\"tail\", [contacts(strips, \"tail\"), b], be, layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {\"mid\": \"tail\"}, columns = {a: b}),
            ],
        ),
    ],
    statements = [
        left_of(a, b, layers = [\"m3\"]),
    ],
)
";
    let ok = expanded(direct);
    assert!(ok.is_ok(), "{ok:?}");

    // Re-review Finding 2 (`no_metal_transitive.stk`): transitive `a == b == c`
    // over flush m3 cell pins with `left_of(a, c, layers = ["m3"])` emits no
    // order and expansion accepts it.
    let transitive = "layout(
    frames = [
        frame(
            columns = [
                left_end(strips),
                a := column(\"mid\", over = contact_set(strips, \"mid\")),
                b := column(\"tail\", over = contact_set(strips, \"tail\")),
                c := column(\"mid\", over = contact_set(strips, \"mid\")),
                right_end(strips),
            ],
            rows = [
                strips := cells(\"XV\"),
            ],
            straps = [
                strap(\"mid\", [contacts(strips, \"mid\"), a], layer = \"m3\"),
                strap(\"mid\", [contacts(strips, \"mid\"), c], layer = \"m3\"),
                strap(\"tail\", [contacts(strips, \"tail\"), b], layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {\"mid\": \"tail\"}, columns = {a: b}),
                mirror_y(nets = {\"mid\": \"tail\"}, columns = {b: c}),
            ],
        ),
    ],
    statements = [
        left_of(a, c, layers = [\"m3\"]),
    ],
)
";
    let ok = expanded(transitive);
    assert!(ok.is_ok(), "{ok:?}");

    // Positive control: when `a` and `b` rise to `m4` over `m3` straps, they
    // get real m3-m4 vias, so `left_of(a, b, layers = ["m3"])` is emitted and
    // refused.
    let non_flush = direct
        .replace(
            "a := column(\"mid\", over = contact_set(strips, \"mid\")),",
            "a := column(\"mid\", layer = \"m4\", over = contact_set(strips, \"mid\")),",
        )
        .replace(
            "b := column(\"tail\", over = contact_set(strips, \"tail\")),",
            "b := column(\"tail\", layer = \"m4\", over = contact_set(strips, \"tail\")),",
        );
    let err = expanded(&non_flush).unwrap_err();
    assert!(
        err.iter().any(|m| m.contains("`left_of`")),
        "expected refusal when vias exist on m3: {err:?}"
    );

    // Continued upright cell rail pins split `up` into separate vertical runs
    // at X1's and X2's rails; pairing `up`'s top run with `a` and bottom run
    // with `c` alongside `left_of(a, c)` is accepted by both front end and
    // expansion.
    let split = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower),
                up := column(\"vss\", layer = \"m1\"),
                right_end(upper, lower),
                a := column(\"vss\", layer = \"m1\", to = \"top\"),
                c := column(\"vss\", layer = \"m1\", to = \"bottom\"),
            ],
            rows = [
                ta := track(wire(\"vss\", a, layer = \"m2\", to = \"right\")),
                t_up := track(wire(\"vss\", up, layer = \"m2\", to = \"right\")),
                upper := cells(\"X1\", turned = {\"X1\": 90}),
                lower := cells(\"X2\", turned = {\"X2\": 90}),
                t_dn := track(wire(\"vss\", up, layer = \"m2\", to = \"right\")),
                tc := track(wire(\"vss\", c, layer = \"m2\", to = \"right\")),
            ],
            straps = [
                strap(\"vss\", [contacts(upper, \"vss\"), up], layer = \"m1\"),
                strap(\"vss\", [contacts(lower, \"vss\"), up], layer = \"m1\"),
            ],
            symmetry = [
                mirror_y(columns = {up: a}, within = [ta, t_up]),
                mirror_y(columns = {up: c}, within = [t_dn, tc]),
            ],
        ),
    ],
    statements = [
        left_of(a, c),
    ],
)
";
    let ok = expanded(split);
    assert!(ok.is_ok(), "{ok:?}");
}

#[test]
fn free_mirror_y_about_track_honors_zero_gap_y_constraint() {
    // Third-review Finding 1 (`new_about_zero_gap.stk`): two unmatched wires
    // on `about = t_inp` held at one height by `most_gap(av, bv, 0)` collapse
    // into one height component and anchor cleanly; a non-zero gap or missing
    // gap is still refused.
    let make = |gap_stmt: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(rail_u, upper, ground, lower),
                right_end(rail_u, upper, ground, lower),
                vss_col := column(\"vss\"),
                inp_c := column(\"inp\", layer = \"m3\"),
                op_c := column(\"outp\"),
                on_c := column(\"outn\"),
            ],
            rows = [
                rail_u := rail(\"vss\", vss_col),
                upper := row(\"M1\", sd = \"up\"),
                ta := track(
                    wire(\"outp\", op_c, to = \"right\"),
                    wire(\"vss\", vss_col, layer = \"m4\", to = \"right\"),
                ),
                t_inp := track(
                    wire(\"inp\", gate(upper, \"inp\"), av := via(inp_c), to = \"left\"),
                    wire(\"outp\", bv := via(op_c), layer = \"m3\", to = \"right\"),
                ),
                tc := track(
                    wire(\"outn\", on_c, to = \"right\"),
                    wire(\"vss\", vss_col, layer = \"m4\", to = \"right\"),
                ),
                ground := rail(\"vss\", vss_col),
                lower := row(\"M2\", sd = \"down\"),
            ],
            symmetry = [
                mirror_y(
                    nets = {{\"outp\": \"outn\", \"inp\": \"inn\"}},
                    within = [ta, tc],
                    about = t_inp,
                ),
            ],
        ),
    ],
    statements = [
{gap_stmt}        spacing([\"outp\"], [\"vss\"], times = 30),
    ],
)
"
        )
    };
    let found = expanded(&make("        most_gap(av, bv, 0),\n"))
        .expect("zero-gap about track should expand");
    let corr = &found.graph.as_option().expect("graph").correspondences[0];
    assert!(
        corr.pairs.iter().any(|p| p.first == p.second
            && (p.first.starts_with("t_inp.") || p.first == "av" || p.first == "bv")),
        "expected self-pair anchoring free centre to `t_inp`: {:?}",
        corr.pairs
    );
    for (gap_stmt, strip_labels) in [("        most_gap(av, bv, 10),\n", false), ("", true)] {
        let mut src = make(gap_stmt);
        if strip_labels {
            src = src
                .replace("av := via(inp_c)", "inp_c")
                .replace("bv := via(op_c)", "op_c");
        }
        let err = expanded(&src).unwrap_err();
        assert!(
            err.iter()
                .any(|m| m.contains("separate horizontal runs") && m.contains("ambiguous")),
            "expected ambiguity refusal for gap_stmt={gap_stmt:?}, got {err:?}"
        );
    }
}

#[test]
fn mirror_y_columns_refuses_contradiction_across_same_rail_vertical_continuations() {
    // Third-review Finding 2 (`new_split_contradiction_connected.stk`,
    // `new_split_control_connected.stk`, `new_split_direct_order.stk`):
    // opposite vertical continuations of one upright cell rail share that
    // rail's centre x, so pairing `up` with `a` above and `c` below holds
    // `a` and `c` at equal x; `left_of(a, c)` and `left_of(up, a)` are
    // refused in expansion while the diagram without `left_of` expands.
    let make = |stmt: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                d := column(\"vss\"),
                left_end(upper),
                up := column(\"vss\", layer = \"m1\"),
                right_end(upper),
                a := column(\"vss\", layer = \"m1\", to = \"top\"),
                c := column(\"vss\", layer = \"m1\", to = \"bottom\"),
            ],
            rows = [
                ta := track(wire(\"vss\", d, a, layer = \"m2\", to = \"right\")),
                t_up := track(wire(\"vss\", d, up, layer = \"m2\", to = \"right\")),
                upper := cells(\"X1\", turned = {{\"X1\": 90}}),
                t_dn := track(wire(\"vss\", d, up, layer = \"m2\", to = \"right\")),
                tc := track(wire(\"vss\", d, c, layer = \"m2\", to = \"right\")),
            ],
            straps = [
                strap(\"vss\", [contacts(upper, \"vss\"), up], layer = \"m1\"),
            ],
            symmetry = [
                mirror_y(columns = {{up: a}}, within = [ta, t_up]),
                mirror_y(columns = {{up: c}}, within = [t_dn, tc]),
            ],
        ),
    ],
    statements = [
{stmt}    ],
)
"
        )
    };
    let ok = expanded(&make(""));
    assert!(ok.is_ok(), "control without left_of should expand: {ok:?}");

    let err_ac = expanded(&make("        left_of(a, c),\n")).unwrap_err();
    assert!(
        err_ac
            .iter()
            .any(|m| m.contains("held at equal x by `mirror_y`") && m.contains("left_of(a, c)")),
        "expected refusal for left_of(a, c), got {err_ac:?}"
    );

    let err_ua = expanded(&make("        left_of(up, a),\n")).unwrap_err();
    assert!(
        err_ua
            .iter()
            .any(|m| m.contains("held at equal x by `mirror_y`") && m.contains("left_of(up, a)")),
        "expected refusal for left_of(up, a), got {err_ua:?}"
    );
}

#[test]
fn symmetry_records_cell_pin_pairs_for_mirror_x_half_turn_and_within_only() {
    // 1. Node-less `mirror_x` with forwarded child pins (no routing nodes at all):
    //    `cell_pin_pairs` records paired cell contacts across both rows.
    let node_less = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower),
                right_end(upper, lower),
            ],
            rows = [
                upper := cells(\"X7\"),
                lower := cells(\"X9\"),
            ],
            symmetry = [
                mirror_x(nets = {\"inp\": \"inn\", \"outp\": \"outn\"}, within = [upper, lower]),
            ],
        ),
    ],
    interface = interface(
        ports = [
            port(\"inp\", sites = {\"u\": site(\"X7.p\"), \"l\": site(\"X9.p\")}),
            port(\"inn\", sites = {\"u\": site(\"X7.q\"), \"l\": site(\"X9.q\")}),
            port(\"outp\", sites = {\"u\": site(\"X7.l\"), \"l\": site(\"X9.l\")}),
            port(\"outn\", sites = {\"u\": site(\"X7.r\"), \"l\": site(\"X9.r\")}),
        ],
        requires_from_parent = [
            connect(\"inp\", all_sites = True),
            connect(\"inn\", all_sites = True),
            connect(\"outp\", all_sites = True),
            connect(\"outn\", all_sites = True),
        ],
    ),
)
";
    let found = expanded(node_less).expect("node-less cell mirror_x expands");
    assert_eq!(found.cell_pin_pairs.len(), 1);
    let pairs: Vec<(&str, &str)> = found.cell_pin_pairs[0]
        .pins
        .iter()
        .map(|p| (p.first.as_str(), p.second.as_str()))
        .collect();
    assert_eq!(
        pairs,
        vec![("upper.X7.r", "upper.X7.l"), ("lower.X9.r", "lower.X9.l")],
        "expected paired pins from node-less pass_through cells, got {pairs:?}"
    );

    // 2. Real `half_turn` over two distinct placed cell rows (`XV` and `XW`
    //    turned 180): `cell_pin_pairs` records their half-turn pin pairs.
    let half_turn_src = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower),
                b := column(\"mid\", layer = \"m4\", unordered = [lower], to = \"top\"),
                a := column(\"mid\", layer = \"m4\", unordered = [upper], to = \"bottom\"),
                right_end(upper, lower),
            ],
            rows = [
                upper := cells(
                    \"XV\",
                    above = [t_up := track(wire(\"mid\", [contacts(upper, \"mid\"), a], layer = \"m4\"))],
                ),
                lower := cells(
                    \"XW\",
                    turned = {\"XW\": 180},
                    below = [
                        t_low := track(wire(\"mid\", [contacts(lower, \"mid\"), b], layer = \"m4\")),
                    ],
                ),
            ],
            symmetry = [
                half_turn(columns = {a: b}),
            ],
        ),
    ],
)
";
    let found = expanded(half_turn_src).expect("half_turn over cells expands");
    assert_eq!(found.cell_pin_pairs.len(), 1);
    assert_eq!(found.cell_pin_pairs[0].name, "half_turn(columns = {a: b})");
    let ht_pairs: Vec<(&str, &str)> = found.cell_pin_pairs[0]
        .pins
        .iter()
        .map(|p| (p.first.as_str(), p.second.as_str()))
        .collect();
    assert!(
        ht_pairs.contains(&("upper.XV.h", "lower.XW.h"))
            && ht_pairs.contains(&("upper.XV.d", "lower.XW.d"))
            && ht_pairs.contains(&("upper.XV.s", "lower.XW.s")),
        "expected half_turn cell pin pairs, got {ht_pairs:?}"
    );

    // 3. `within` excludes rows outside its scope (`lower` and `outside` are
    //    NOT paired).
    let with_outside = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower, outside),
                right_end(upper, lower, outside),
            ],
            rows = [
                upper := cells(\"X7\"),
                lower := cells(\"X9\"),
                outside := cells(\"XT\"),
            ],
            symmetry = [
                mirror_x(nets = {\"inp\": \"inn\", \"outp\": \"outn\"}, within = [upper, upper]),
            ],
        ),
    ],
    interface = interface(
        ports = [
            port(\"inp\", sites = {\"u\": site(\"X7.p\"), \"l\": site(\"X9.p\")}),
            port(\"inn\", sites = {\"u\": site(\"X7.q\"), \"l\": site(\"X9.q\")}),
            port(\"outp\", sites = {\"u\": site(\"X7.l\"), \"l\": site(\"X9.l\")}),
            port(\"outn\", sites = {\"u\": site(\"X7.r\"), \"l\": site(\"X9.r\")}),
            port(\"bias\", site(\"XT.c\")),
        ],
        requires_from_parent = [
            connect(\"inp\", all_sites = True),
            connect(\"inn\", all_sites = True),
            connect(\"outp\", all_sites = True),
            connect(\"outn\", all_sites = True),
        ],
    ),
)
";
    let found = expanded(with_outside).expect("within-scoped cells expand");
    let all_pins: Vec<(&str, &str)> = found
        .cell_pin_pairs
        .iter()
        .flat_map(|g| g.pins.iter().map(|p| (p.first.as_str(), p.second.as_str())))
        .collect();
    assert_eq!(all_pins, vec![("upper.X7.r", "upper.X7.l")]);
}

#[test]
fn mirror_y_stacked_pins_with_unknown_vertical_centre_are_listed_unpaired_never_refused() {
    // Regressions for Findings 1 & 2: under `mirror_y`, the vertical centre is
    // unknown at expansion (Stick's `mirror_y` takes no contact-pair `about`).
    // Stacked pins sharing `(layer, x)` must NOT be paired by order and bucket
    // size mismatches (2-vs-1) must NOT be refused; all candidates in the
    // bucket are listed in `Expanded.unpaired` with why.
    use buffa::MessageField;
    use cell_rust_proto::ledare::{Rect as ProtoRect, Shape as ProtoShape};
    use placed_rust_proto::ledare::rows::{Contact, Object, contact};

    let make_rect = |x0: i64, y0: i64, x1: i64, y1: i64| ProtoRect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    };
    let make_contact = |name: &str, net: &str, layer: &str, y0: i64, y1: i64| Contact {
        name: name.into(),
        kind: buffa::EnumValue::from(contact::Kind::TERMINAL),
        shape: MessageField::some(ProtoShape {
            layer: layer.into(),
            net: net.into(),
            rect: MessageField::some(make_rect(100, y0, 300, y1)),
            ..Default::default()
        }),
        ..Default::default()
    };
    let make_support = |row: &str, name: &str, y0: i64, y1: i64| Object {
        name: format!("native.{name}"),
        row: row.into(),
        role: buffa::EnumValue::from(Role::SUPPORT),
        rect: MessageField::some(make_rect(100, y0, 300, y1)),
        ..Default::default()
    };

    let diagram = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower),
                right_end(upper, lower),
            ],
            rows = [
                upper := cells(\"X7\"),
                lower := cells(\"X9\"),
            ],
            symmetry = [
                mirror_y(),
            ],
        ),
    ],
)
";
    let run_with_pin_ys = |upper_ys: &[(i64, i64)], lower_ys: &[(i64, i64)]| {
        let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
            found.into_iter().map(|d| d.message).collect()
        };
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
        let document = read(diagram, &schema).unwrap();
        let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
        let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
        let switches = switches(&document, &parameters, pdk);
        let variant = resolve(&document, &switches, &values, &facts).unwrap();
        let declarations = crate::declarations(&variant, "test.stk", diagram).unwrap();
        let mut rows = stick_expansion_testing::placed(
            declarations,
            &Package::decode_from_slice(&circuit).unwrap(),
            &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
            &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
        )
        .unwrap();
        rows.objects.retain(|o| {
            !(o.role.as_known() == Some(Role::SUPPORT)
                && (o.name.contains(".X7.l") || o.name.contains(".X9.l")))
        });
        for row in &mut rows.rows {
            if row.name == "upper" {
                row.contacts.retain(|c| c.name != "upper.X7.l");
                for (k, &(y0, y1)) in upper_ys.iter().enumerate() {
                    let cname = format!("upper.X7.l.{k}");
                    row.contacts
                        .push(make_contact(&cname, "outp", "m3", y0, y1));
                    rows.objects.push(make_support("upper", &cname, y0, y1));
                }
            } else if row.name == "lower" {
                row.contacts.retain(|c| c.name != "lower.X9.l");
                for (k, &(y0, y1)) in lower_ys.iter().enumerate() {
                    let cname = format!("lower.X9.l.{k}");
                    row.contacts
                        .push(make_contact(&cname, "outp", "m3", y0, y1));
                    rows.objects.push(make_support("lower", &cname, y0, y1));
                }
            }
        }
        super::expand_freeing(&variant, &rows, &facts, &super::Free::Nothing).map_err(messages)
    };

    // 1. Stacked 2-vs-2 (`[70,72]/[80,82]` vs `[28,30]/[38,40]`) under
    //    `mirror_y` (unknown vertical centre): nothing paired by order, all
    //    four listed in `Expanded.unpaired` with why.
    let ok = run_with_pin_ys(&[(70, 72), (80, 82)], &[(28, 30), (38, 40)])
        .expect("stacked mirror_y pins must pass and list unpaired rather than refuse");
    let outp_pairs: Vec<(&str, &str)> = ok
        .cell_pin_pairs
        .iter()
        .flat_map(|g| g.pins.iter())
        .filter(|p| p.first.contains(".l.") || p.second.contains(".l."))
        .map(|p| (p.first.as_str(), p.second.as_str()))
        .collect();
    assert!(
        outp_pairs.is_empty(),
        "mirror_y with unknown y centre must not guess stacked pairs, got {outp_pairs:?}"
    );
    let listed: Vec<(&str, &str)> = ok
        .unpaired
        .iter()
        .filter(|u| u.contact.contains(".l."))
        .map(|u| (u.contact.as_str(), u.reason.as_str()))
        .collect();
    assert_eq!(
        listed.iter().map(|(c, _)| *c).collect::<Vec<_>>(),
        vec![
            "upper.X7.l.0",
            "upper.X7.l.1",
            "lower.X9.l.0",
            "lower.X9.l.1",
        ],
        "both sides' stacked pins must be listed in Expanded.unpaired"
    );
    assert!(
        listed.iter().all(|(_, r)| r
            .contains("mirror_y's vertical centre is unknown at expansion")
            && !r.contains("`about`")),
        "mirror_y reason must say vertical centre is unknown without suggesting contact-pair about: {listed:?}"
    );

    // 2. 2-vs-1 stacked pins with no single-cut statements: MUST PASS (never
    //    refused) and list all three pins in `Expanded.unpaired`.
    let ok_2v1 = run_with_pin_ys(&[(2100, 2200), (2800, 2900)], &[(100, 200)])
        .expect("2-vs-1 stacked pins must pass and list unpaired, never refuse");
    assert!(
        ok_2v1
            .cell_pin_pairs
            .iter()
            .flat_map(|g| g.pins.iter())
            .all(|p| !p.first.contains(".l.") && !p.second.contains(".l.")),
        "unknown y centre must not pair 2-vs-1 stacked pins"
    );
    let listed_2v1: Vec<&str> = ok_2v1
        .unpaired
        .iter()
        .filter(|u| u.contact.contains(".l."))
        .map(|u| u.contact.as_str())
        .collect();
    assert_eq!(
        listed_2v1,
        vec!["upper.X7.l.0", "upper.X7.l.1", "lower.X9.l.0"]
    );
}

#[test]
fn half_turn_stacked_pins_match_exact_written_about_and_list_unpaired() {
    // Regressions for Findings 1 & 2 under `half_turn`:
    // - With a written `about` on these same two rows, `half_turn` knows the
    //   exact lowering-invariant vertical centre independent of row bounds:
    //   (a) unequal row bounds pair reflected stacked pins one-to-one;
    //   (b) `[70,72]/[80,82]` vs `[28,30]/[38,40]` about y=50 pairs ONLY
    //       `[70,72] <-> [28,30]` and lists `[80,82]` and `[38,40]` unpaired;
    //   (c) 2-vs-1 pairs the exact mirror pair and lists the 1 leftover.
    // - Without a written `about`, nothing is paired by order and all stacked
    //   candidates are listed in `Expanded.unpaired`, noting that `about` gives
    //   the vertical centre.
    use buffa::MessageField;
    use cell_rust_proto::ledare::{Rect as ProtoRect, Shape as ProtoShape};
    use placed_rust_proto::ledare::rows::{Contact, Object, contact};

    let make_rect = |x0: i64, y0: i64, x1: i64, y1: i64| ProtoRect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    };
    let run_half_turn = |with_about: bool,
                         unequal_bounds: bool,
                         about_ys: Option<((i64, i64), (i64, i64))>,
                         upper_ys: &[(i64, i64)],
                         lower_ys: &[(i64, i64)]| {
        let sym = if with_about {
            "half_turn(columns = {a: b}, about = [contact_set(upper, \"mid\"), contact_set(lower, \"mid\")])"
        } else {
            "half_turn(columns = {a: b})"
        };
        let diagram = format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower),
                b := column(\"mid\", layer = \"m4\", unordered = [lower], to = \"top\"),
                a := column(\"mid\", layer = \"m4\", unordered = [upper], to = \"bottom\"),
                right_end(upper, lower),
            ],
            rows = [
                upper := cells(
                    \"XV\",
                    above = [t_up := track(wire(\"mid\", [contacts(upper, \"mid\"), a], layer = \"m4\"))],
                ),
                lower := cells(
                    \"XW\",
                    turned = {{\"XW\": 180}},
                    below = [
                        t_low := track(wire(\"mid\", [contacts(lower, \"mid\"), b], layer = \"m4\")),
                    ],
                ),
            ],
            symmetry = [
                {sym},
            ],
        ),
    ],
)
"
        );
        let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
            found.into_iter().map(|d| d.message).collect()
        };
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
        let document = read(&diagram, &schema).unwrap();
        let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
        let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
        let switches = switches(&document, &parameters, pdk);
        let variant = resolve(&document, &switches, &values, &facts).unwrap();
        let declarations = crate::declarations(&variant, "test.stk", &diagram).unwrap();
        let mut rows = stick_expansion_testing::placed(
            declarations,
            &Package::decode_from_slice(&circuit).unwrap(),
            &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
            &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
        )
        .unwrap();

        if unequal_bounds {
            for obj in &mut rows.objects {
                if obj.role.as_known() == Some(Role::BOUND) {
                    if obj.row == "upper" {
                        obj.rect = MessageField::some(make_rect(0, 2000, 1000, 3500));
                    } else if obj.row == "lower" {
                        obj.rect = MessageField::some(make_rect(0, 0, 1000, 1000));
                    }
                }
            }
        }
        if let Some(((uy0, uy1), (ly0, ly1))) = about_ys {
            for row in &mut rows.rows {
                for c in &mut row.contacts {
                    if let Some(s) = c.shape.as_option_mut()
                        && s.net == "mid"
                        && let Some(r) = s.rect.as_option_mut()
                    {
                        if row.name == "upper" {
                            r.y0 = uy0;
                            r.y1 = uy1;
                        } else if row.name == "lower" {
                            r.y0 = ly0;
                            r.y1 = ly1;
                        }
                    }
                }
            }
        }

        let find_contact = |row_name: &str, cname: &str| -> (String, String, i64, i64) {
            let row = rows.rows.iter().find(|r| r.name == row_name).unwrap();
            let c = row.contacts.iter().find(|c| c.name == cname).unwrap();
            let s = c.shape.as_option().unwrap();
            let r = s.rect.as_option().unwrap();
            (s.net.clone(), s.layer.clone(), r.x0, r.x1)
        };
        let (up_net, up_layer, up_x0, up_x1) = find_contact("upper", "upper.XV.d");
        let (lo_net, lo_layer, lo_x0, lo_x1) = find_contact("lower", "lower.XW.d");
        assert_eq!(up_layer, lo_layer);

        rows.objects.retain(|o| {
            !(o.role.as_known() == Some(Role::SUPPORT)
                && (o.name == "native.upper.XV.d" || o.name == "native.lower.XW.d"))
        });
        for row in &mut rows.rows {
            if row.name == "upper" {
                row.contacts.retain(|c| c.name != "upper.XV.d");
                for (k, &(y0, y1)) in upper_ys.iter().enumerate() {
                    let cname = format!("upper.XV.d.{k}");
                    row.contacts.push(Contact {
                        name: cname.clone(),
                        kind: buffa::EnumValue::from(contact::Kind::TERMINAL),
                        shape: MessageField::some(ProtoShape {
                            layer: up_layer.clone(),
                            net: up_net.clone(),
                            rect: MessageField::some(make_rect(up_x0, y0, up_x1, y1)),
                            ..Default::default()
                        }),
                        ..Default::default()
                    });
                    rows.objects.push(Object {
                        name: format!("native.{cname}"),
                        row: "upper".into(),
                        role: buffa::EnumValue::from(Role::SUPPORT),
                        rect: MessageField::some(make_rect(up_x0, y0, up_x1, y1)),
                        ..Default::default()
                    });
                }
            } else if row.name == "lower" {
                row.contacts.retain(|c| c.name != "lower.XW.d");
                for (k, &(y0, y1)) in lower_ys.iter().enumerate() {
                    let cname = format!("lower.XW.d.{k}");
                    row.contacts.push(Contact {
                        name: cname.clone(),
                        kind: buffa::EnumValue::from(contact::Kind::TERMINAL),
                        shape: MessageField::some(ProtoShape {
                            layer: lo_layer.clone(),
                            net: lo_net.clone(),
                            rect: MessageField::some(make_rect(lo_x0, y0, lo_x1, y1)),
                            ..Default::default()
                        }),
                        ..Default::default()
                    });
                    rows.objects.push(Object {
                        name: format!("native.{cname}"),
                        row: "lower".into(),
                        role: buffa::EnumValue::from(Role::SUPPORT),
                        rect: MessageField::some(make_rect(lo_x0, y0, lo_x1, y1)),
                        ..Default::default()
                    });
                }
            }
        }
        super::expand_freeing(&variant, &rows, &facts, &super::Free::Nothing)
            .map_err(messages)
            .expect("half_turn stacked pin expansion must succeed")
    };
    let d_pairs = |exp: &expansion_rust_proto::ledare::stick::Expanded| -> Vec<(String, String)> {
        exp.cell_pin_pairs
            .iter()
            .flat_map(|g| g.pins.iter())
            .filter(|p| p.first.contains(".d.") || p.second.contains(".d."))
            .map(|p| (p.first.clone(), p.second.clone()))
            .collect()
    };
    let d_unpaired =
        |exp: &expansion_rust_proto::ledare::stick::Expanded| -> Vec<(String, String)> {
            exp.unpaired
                .iter()
                .filter(|u| u.contact.contains(".d."))
                .map(|u| (u.contact.clone(), u.reason.clone()))
                .collect()
        };

    // 1. Unequal row bounds (height 1500 vs 1000) with explicit `about` on
    //    these two rows (about midpoint y=1500, four_y=6000): exact reflections
    //    pair one-to-one with zero unpaired pins.
    let exp_unequal = run_half_turn(
        true,
        true,
        Some(((2450, 2550), (450, 550))),
        &[(2100, 2200), (2800, 2900)],
        &[(100, 200), (800, 900)],
    );
    assert_eq!(
        d_pairs(&exp_unequal),
        vec![
            ("upper.XV.d.0".into(), "lower.XW.d.1".into()),
            ("upper.XV.d.1".into(), "lower.XW.d.0".into()),
        ],
        "unequal row bounds with written about must pair exact reflected pins"
    );
    assert!(
        d_unpaired(&exp_unequal).is_empty(),
        "all pins have exact reflections"
    );

    // 2. Reviewer's `[70,72]/[80,82]` vs `[28,30]/[38,40]` about y=50
    //    (`about` contacts at `[60,60]` and `[40,40]`, four_y=200): MUST pair
    //    ONLY `[70,72] <-> [28,30]` (never `[70,72] <-> [38,40]`), listing
    //    `[80,82]` (`upper.XV.d.1`) and `[38,40]` (`lower.XW.d.1`) unpaired.
    let exp_reviewer = run_half_turn(
        true,
        false,
        Some(((60, 60), (40, 40))),
        &[(70, 72), (80, 82)],
        &[(28, 30), (38, 40)],
    );
    assert_eq!(
        d_pairs(&exp_reviewer),
        vec![("upper.XV.d.0".into(), "lower.XW.d.0".into())],
        "must pair only the true reflection [70,72] <-> [28,30]"
    );
    assert_eq!(
        d_unpaired(&exp_reviewer),
        vec![
            ("upper.XV.d.1".into(), String::new()),
            ("lower.XW.d.1".into(), String::new()),
        ],
        "non-reflecting pins [80,82] and [38,40] must be listed in Expanded.unpaired"
    );

    // 3. 2-vs-1 stacked pins with written `about` (no single-cut statements):
    //    pairs the exact reflected pin and lists only the 1 leftover pin.
    let exp_2v1 = run_half_turn(
        true,
        false,
        Some(((60, 60), (40, 40))),
        &[(70, 72), (80, 82)],
        &[(28, 30)],
    );
    assert_eq!(
        d_pairs(&exp_2v1),
        vec![("upper.XV.d.0".into(), "lower.XW.d.0".into())],
        "2-vs-1 with known centre must pair the exact reflected pin"
    );
    assert_eq!(
        d_unpaired(&exp_2v1),
        vec![("upper.XV.d.1".into(), String::new())],
        "2-vs-1 must list only the leftover pin in Expanded.unpaired"
    );

    // 4. Reviewer's `[70,72]/[80,82]` vs `[28,30]/[38,40]` WITHOUT written
    //    `about`: vertical centre unknown at expansion -> nothing paired, all
    //    four listed in `Expanded.unpaired` with why and mentioning `about`.
    let exp_no_about = run_half_turn(
        false,
        false,
        Some(((60, 60), (40, 40))),
        &[(70, 72), (80, 82)],
        &[(28, 30), (38, 40)],
    );
    assert!(
        d_pairs(&exp_no_about).is_empty(),
        "half_turn without written about must not guess stacked pairs by order"
    );
    let listed = d_unpaired(&exp_no_about);
    assert_eq!(
        listed.iter().map(|(c, _)| c.as_str()).collect::<Vec<_>>(),
        vec![
            "upper.XV.d.0",
            "upper.XV.d.1",
            "lower.XW.d.0",
            "lower.XW.d.1",
        ]
    );
    assert!(
        listed.iter().all(|(_, r)| r
            .contains("half_turn's vertical centre is unknown at expansion")
            && r.contains("write `about` with contacts on these two rows")),
        "expected unknown y-centre reason mentioning written about, got: {listed:?}"
    );
}

#[test]
fn a_column_whose_landings_are_all_in_other_frames_emits_column_and_end_orders() {
    // A multi-frame drop column (`drop`), a single-`to` foreign-only column
    // (`pin_m4`), and a single-station foreign-only column (`lone`) declared
    // in frame 1 all emit their `Bound::Columns` and `Bound::End` orders in
    // expansion. Two foreign-only columns landing only in frame 2 at disjoint
    // heights (`f_top`, `f_bot`) emit no order against each other, while
    // overlapping ones (`f_top`, `f_span`) do.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(tail, ground),
                right_end(tail, ground),
            ],
            rows = [
                t_left := track(
                    wire(\"tail\", contacts(tail, \"tail\"), drop_l := via(drop)),
                ),
                tail := row(\"M0\", sd = \"up\"),
                ground := rail(\"vss\", pin_m4),
            ],
        ),
        frame(
            columns = [
                pin_m4 := column(\"vss\", layer = \"m4\", to = \"bottom\"),
                drop := column(\"tail\"),
                nbr := column(\"outn\"),
                left_end(pair, mid_vss),
                own_m4 := column(\"vss\", layer = \"m4\"),
                right_end(pair, mid_vss),
                lone := column(\"outp\"),
                f_top := column(\"inp\"),
                f_bot := column(\"inn\"),
                f_span := column(\"bias\"),
            ],
            rows = [
                t_mid := track(
                    wire(\"outn\", nbr, contacts(pair, \"outn\")),
                ),
                pair := row(\"M1 | M2\", sd = \"up\"),
                mid_vss := rail(\"vss\", own_m4),
            ],
        ),
        frame(
            columns = [
                left_end(roof, load),
                right_end(roof, load),
            ],
            rows = [
                t_top := track(
                    wire(\"inp\", f_top, to = \"right\"),
                    wire(\"bias\", f_span, to = \"right\"),
                ),
                roof := rail(\"vdd\"),
                load := row(\"M3 | M4\", sd = \"down\"),
                t_bot := track(
                    wire(\"outp\", lone, to = \"right\"),
                    wire(\"inn\", f_bot, to = \"right\"),
                    wire(\"bias\", f_span, to = \"right\"),
                    wire(\"tail\", drop_r := via(drop), to = \"right\"),
                ),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        above(drop_l, drop_r),
    ],
)
";
    let exp = expanded(text).unwrap_or_else(|errs| panic!("unexpected refusal: {errs:?}"));
    let graph = exp.graph.as_option().expect("graph");
    let has_order = |label: &str, layer: Option<&str>| {
        graph.orders.iter().any(|o| {
            o.label == label
                && match layer {
                    Some(l) => o.layers.iter().any(|x| x == l),
                    None => true,
                }
        })
    };
    assert!(has_order("left_of(drop, nbr)", Some("m3")));
    assert!(has_order("left_of(drop, pair)", None));
    assert!(has_order("left_of(drop, mid_vss)", None));
    assert!(has_order("left_of(pin_m4, own_m4)", Some("m4")));
    assert!(has_order("left_of(pin_m4, pair)", None));
    assert!(has_order("left_of(pin_m4, mid_vss)", None));
    assert!(has_order("left_of(nbr, lone)", Some("m3")));
    assert!(has_order("left_of(pair, lone)", None));
    assert!(has_order("left_of(mid_vss, lone)", None));
    assert!(!has_order("left_of(f_top, f_bot)", None));
    assert!(has_order("left_of(f_top, f_span)", Some("m3")));
    assert!(has_order("left_of(f_bot, f_span)", Some("m3")));
}

#[test]
fn foreign_column_vertical_separation_reversed_vias_and_shared_shield() {
    // Review P1, P2:
    // 1. Disjoint foreign/local single-station m3 columns separated by `above`
    //    accept reversed `left_of`, omit `Bound::Columns` and `Bound::End`
    //    for bands above the separator, and still emit `Bound::End` for bands
    //    whose height remains unresolved.
    let disjoint_reverse = "layout(
    frames = [
        frame(
            columns = [
                foreign_probe := column(\"tail\"),
                local_probe := column(\"outn\"),
                left_end(pair, mid_vss),
                right_end(pair, mid_vss),
            ],
            rows = [
                pair := row(\"M1 | M2\", sd = \"up\"),
                t_local := track(wire(\"outn\", local_v := via(local_probe), contacts(pair, \"outn\"))),
                mid_vss := rail(\"vss\"),
            ],
        ),
        frame(
            columns = [
                left_end(tail, ground),
                right_end(tail, ground),
            ],
            rows = [
                tail := row(\"M0\", sd = \"up\"),
                t_foreign := track(wire(\"tail\", foreign_v := via(foreign_probe), contacts(tail, \"tail\"))),
                ground := rail(\"vss\"),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        above(local_v, foreign_v, layers = [\"m3\"]),
        left_of(local_probe, foreign_probe, layers = [\"m3\"]),
    ],
)
";
    let exp = expanded(disjoint_reverse)
        .unwrap_or_else(|errs| panic!("disjoint reversed left_of should expand: {errs:?}"));
    closed(&exp);
    let graph = exp.graph.as_option().expect("graph");
    let has_order = |label: &str| graph.orders.iter().any(|o| o.label == label);
    assert!(has_order(
        "left_of(local_probe, foreign_probe, layers = [\"m3\"])"
    ));
    assert!(!has_order("left_of(foreign_probe, local_probe)"));
    // `pair` is above `t_local` -> proven above `foreign_v` -> no `Bound::End`.
    assert!(!has_order("left_of(foreign_probe, pair)"));
    // `mid_vss` is below `t_local` -> height vs `foreign_v` unresolved -> bound.
    assert!(has_order("left_of(foreign_probe, mid_vss)"));

    // 2. Reversing foreign vias against `Bound::Columns` is refused cleanly
    //    instead of emitting contradictory opposite-x orders.
    let reversed_foreign_vias = "layout(
    frames = [
        frame(
            columns = [
                left_end(tail, ground),
                right_end(tail, ground),
            ],
            rows = [
                t_top := track(
                    wire(\"tail\", contacts(tail, \"tail\"), cm_ccr_t := via(cm_ccr)),
                    wire(\"outn\", nb_cl_t := via(nb_cl), to = \"left\"),
                ),
                tail := row(\"M0\", sd = \"up\"),
                ground := rail(\"vss\"),
            ],
        ),
        frame(
            columns = [
                cm_ccr := column(\"tail\"),
                nb_cl := column(\"outn\"),
                left_end(pair, mid_vss),
                right_end(pair, mid_vss),
            ],
            rows = [
                t_mid := track(wire(\"outn\", nb_cl, contacts(pair, \"outn\"))),
                pair := row(\"M1 | M2\", sd = \"up\"),
                mid_vss := rail(\"vss\"),
            ],
        ),
        frame(
            columns = [
                left_end(roof, load),
                right_end(roof, load),
            ],
            rows = [
                roof := rail(\"vdd\"),
                load := row(\"M3 | M4\", sd = \"down\"),
                t_bot := track(wire(\"tail\", cm_ccr_b := via(cm_ccr), to = \"right\")),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        above(cm_ccr_t, cm_ccr_b),
        left_of(nb_cl_t, cm_ccr_t, layers = [\"m3\"]),
    ],
)
";
    let errs = expanded(reversed_foreign_vias).unwrap_err();
    assert!(
        errs.iter().any(|m| m.contains("`nb_cl`")
            && m.contains("`cm_ccr`")
            && m.contains("written order")),
        "expected reversed foreign via refusal, got {errs:?}"
    );

    // 3. Reversing two foreign vias of different-layer columns ordered by one
    //    shared foreign horizontal wire is caught by expansion's run check.
    let reversed_foreign_wire = "layout(
    frames = [
        frame(
            columns = [
                c4 := column(\"outn\", layer = \"m4\"),
                c3 := column(\"outn\", layer = \"m3\"),
                left_end(pair, mid_vss),
                right_end(pair, mid_vss),
            ],
            rows = [
                t_mid := track(wire(\"outn\", c4, contacts(pair, \"outn\"))),
                pair := row(\"M1 | M2\", sd = \"up\"),
                mid_vss := rail(\"vss\"),
            ],
        ),
        frame(
            columns = [
                left_end(load, roof),
                right_end(load, roof),
            ],
            rows = [
                t_f := track(wire(\"outn\", v4 := via(c4), v3 := via(c3), to = \"right\")),
                load := row(\"M3 | M4\", sd = \"down\"),
                roof := rail(\"vdd\"),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        left_of(v3, v4, layers = [\"m2\"]),
    ],
)
";
    let errs = expanded(reversed_foreign_wire).unwrap_err();
    assert!(
        errs.iter().any(|m| m.contains("against the written order")),
        "expected expansion refusal for reversed foreign wire vias, got {errs:?}"
    );

    // 4. Shared foreign-frame shielding passes and emits both flanking orders.
    let shared_shield = "layout(
    frames = [
        frame(
            columns = [
                left_end(pair, mid_vss),
                right_end(pair, mid_vss),
                sh_l := column(\"vss\", to = \"top\"),
                sig := column(\"outp\"),
                sh_r := column(\"vss\", to = \"top\"),
            ],
            rows = [
                pair := row(\"M1 | M2\", sd = \"up\"),
                mid_vss := rail(\"vss\"),
            ],
        ),
        frame(
            columns = [
                left_end(roof, load, ground),
                right_end(roof, load, ground),
            ],
            rows = [
                roof := rail(\"vdd\"),
                t_sig1 := track(wire(\"outp\", sig, contacts(load, \"outp\"))),
                load := row(\"M3 | M4\", sd = \"down\"),
                t_sig2 := track(wire(\"outp\", sig, to = \"right\")),
                ground := rail(\"vss\", sh_l, sh_r),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        shield(\"outp\", by = \"vss\"),
    ],
)
";
    let exp = expanded(shared_shield)
        .unwrap_or_else(|errs| panic!("shared foreign shield should expand: {errs:?}"));
    closed(&exp);
    let graph = exp.graph.as_option().expect("graph");
    assert!(
        graph
            .orders
            .iter()
            .any(|o| o.label == "left_of(sh_l, sig)" && o.layers.iter().any(|l| l == "m3"))
    );
    assert!(
        graph
            .orders
            .iter()
            .any(|o| o.label == "left_of(sig, sh_r)" && o.layers.iter().any(|l| l == "m3"))
    );
}

#[test]
fn combined_bound_and_explicit_left_of_cycles_are_refused_in_expansion() {
    // 1. Re-review P3 (`cycle-both`, `cycle-first`, `cycle-second`): two
    //    explicit `left_of` statements bridging a non-splitting local column
    //    `local_probe` reverse `Bound::Columns(cm_ccr, nb_cl)`. Either
    //    statement alone expands cleanly; both together are refused by
    //    expansion's combined-graph cycle check, reporting both authored
    //    statements.
    let make_local = |stmts: &str, label_nb_t: bool| {
        let nb_t = if label_nb_t {
            "nb_cl_t := via(nb_cl)"
        } else {
            "nb_cl"
        };
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(tail, ground),
                right_end(tail, ground),
            ],
            rows = [
                t_top := track(
                    wire(\"tail\", contacts(tail, \"tail\"), cm_ccr_t := via(cm_ccr)),
                    wire(\"outn\", {nb_t}, to = \"left\"),
                ),
                tail := row(\"M0\", sd = \"up\"),
                ground := rail(\"vss\"),
            ],
        ),
        frame(
            columns = [
                cm_ccr := column(\"tail\"),
                nb_cl := column(\"outn\"),
                local_probe := column(\"bias\"),
                left_end(pair, mid_vss),
                right_end(pair, mid_vss),
            ],
            rows = [
                t_mid := track(wire(\"outn\", nb_cl_m := via(nb_cl), contacts(pair, \"outn\"))),
                t_loc := track(wire(\"bias\", local_v := via(local_probe), to = \"right\")),
                pair := row(\"M1 | M2\", sd = \"up\"),
                mid_vss := rail(\"vss\"),
            ],
        ),
        frame(
            columns = [
                left_end(roof, load),
                right_end(roof, load),
            ],
            rows = [
                roof := rail(\"vdd\"),
                load := row(\"M3 | M4\", sd = \"down\"),
                t_bot := track(wire(\"tail\", cm_ccr_b := via(cm_ccr), to = \"right\")),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        above(cm_ccr_t, cm_ccr_b),
        above(nb_cl_t, nb_cl_m),
        above(cm_ccr_b, local_v, layers = [\"m3\"]),
{stmts}    ],
)
"
        )
    };
    let ok_local_1 = expanded(&make_local(
        "        left_of(nb_cl_t, local_v, layers = [\"m3\"]),\n",
        true,
    ));
    assert!(
        ok_local_1.is_ok(),
        "single explicit left_of #1 (local) should expand: {ok_local_1:?}"
    );
    let ok_local_2 = expanded(&make_local(
        "        left_of(local_v, cm_ccr_t, layers = [\"m3\"]),\n",
        true,
    ));
    assert!(
        ok_local_2.is_ok(),
        "single explicit left_of #2 (local) should expand: {ok_local_2:?}"
    );
    let errs_local = expanded(&make_local(
        "        left_of(nb_cl_t, local_v, layers = [\"m3\"]),\n\
         \x20       left_of(local_v, cm_ccr_t, layers = [\"m3\"]),\n",
        true,
    ))
    .unwrap_err();
    assert_eq!(
        errs_local.len(),
        2,
        "expected both local-probe cycle statements: {errs_local:?}"
    );
    assert!(
        errs_local
            .iter()
            .all(|m| m.contains("left-to-right cycle") && m.contains("left_of(cm_ccr, nb_cl)")),
        "{errs_local:?}"
    );

    // 2. Re-review P3 (`cycle-real-outp_cc_t`): a cross-frame column `mid`
    //    with a flush cell pin and 3 stations bridges two explicit `left_of`
    //    statements that together reverse the bound `left_of(cm_ccr, nb_cl)`
    //    order. Either explicit `left_of` alone expands cleanly; both together
    //    are refused by expansion's combined-graph cycle check, reporting both
    //    authored statements.
    let make = |stmts: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(tail, ground),
                right_end(tail, ground),
            ],
            rows = [
                t_top := track(
                    wire(\"tail\", contacts(tail, \"tail\"), cm_ccr_t := via(cm_ccr)),
                    wire(\"outn\", nb_cl_t := via(nb_cl), to = \"left\"),
                    wire(\"mid\", mid_t := via(mid), to = \"right\"),
                ),
                tail := row(\"M0\", sd = \"up\"),
                ground := rail(\"vss\"),
            ],
        ),
        frame(
            columns = [
                cm_ccr := column(\"tail\"),
                nb_cl := column(\"outn\"),
                left_end(pair, mid_vss),
                right_end(pair, mid_vss),
            ],
            rows = [
                t_mid := track(wire(\"outn\", nb_cl_m := via(nb_cl), contacts(pair, \"outn\"))),
                pair := row(\"M1 | M2\", sd = \"up\"),
                mid_vss := rail(\"vss\"),
            ],
        ),
        frame(
            columns = [
                left_end(strips),
                mid := column(\"mid\", to = \"top\", over = contact_set(strips, \"mid\")),
                right_end(strips),
            ],
            rows = [
                strips := cells(\"XV\"),
                t_bot := track(wire(\"tail\", cm_ccr_b := via(cm_ccr), to = \"right\")),
            ],
            straps = [
                strap(\"mid\", [contacts(strips, \"mid\"), mid_p := via(mid)], layer = \"m3\"),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        above(cm_ccr_t, cm_ccr_b),
        above(nb_cl_t, nb_cl_m),
        above(mid_t, mid_p),
{stmts}    ],
)
"
        )
    };

    // Either statement alone expands cleanly.
    let ok1 = expanded(&make(
        "        left_of(nb_cl_t, mid_t, layers = [\"m3\"]),\n",
    ));
    assert!(
        ok1.is_ok(),
        "single explicit left_of #1 should expand: {ok1:?}"
    );
    let ok2 = expanded(&make(
        "        left_of(mid_t, cm_ccr_t, layers = [\"m3\"]),\n",
    ));
    assert!(
        ok2.is_ok(),
        "single explicit left_of #2 should expand: {ok2:?}"
    );

    // Both together form `cm_ccr < nb_cl < mid < cm_ccr`, refused at both
    // authored statements in expansion.
    let errs = expanded(&make(
        "        left_of(nb_cl_t, mid_t, layers = [\"m3\"]),\n\
         \x20       left_of(mid_t, cm_ccr_t, layers = [\"m3\"]),\n",
    ))
    .unwrap_err();
    assert_eq!(errs.len(), 2, "expected both cycle statements: {errs:?}");
    assert!(
        errs.iter()
            .all(|m| m.contains("left-to-right cycle") && m.contains("left_of(cm_ccr, nb_cl)")),
        "{errs:?}"
    );

    // 3. Re-review P2 (`wide-shared-pin-cycle`): two m3 columns leaving one
    //    wide cell pin in opposite directions take no bound `left_of(up, down)`
    //    order (`runs_meet_joined`), so `left_of(down, middle)` together with
    //    `left_of(middle, up)` expands cleanly with no false cycle.
    let shared_pin_chain = "layout(
    frames = [
        frame(
            columns = [
                feed := column(\"bias\", to = \"top\"),
                left_end(strips),
                up := column(\"bias\"),
                middle := column(\"bias\"),
                down := column(\"bias\", to = \"bottom\"),
                right_end(strips),
            ],
            rows = [
                high := track(wire(\"bias\", feed, middle, layer = \"m3\")),
                low := track(wire(\"bias\", feed, up, layer = \"m3\")),
                strips := cells(\"XK\"),
            ],
            straps = [
                strap(\"bias\", [contacts(strips, \"bias\"), up, down], layer = \"m3\"),
            ],
        ),
    ],
    statements = [
        left_of(down, middle),
        left_of(middle, up),
    ],
)
";
    let exp = expanded(shared_pin_chain)
        .unwrap_or_else(|errs| panic!("shared-pin reversed chain should expand: {errs:?}"));
    closed(&exp);
    let graph = exp.graph.as_option().expect("graph");
    assert!(!graph.orders.iter().any(|o| o.label == "left_of(up, down)"));
    assert!(
        graph
            .orders
            .iter()
            .any(|o| o.label == "left_of(down, middle)")
    );
    assert!(
        graph
            .orders
            .iter()
            .any(|o| o.label == "left_of(middle, up)")
    );
}

#[test]
fn mirror_y_columns_flush_cell_pins_at_disjoint_heights() {
    // X7 turned 270° places `l` ("outp", m3) at y = [1600, 2000] and
    // `r` ("outn", m3) at y = [400, 800], both at x = [1400, 2000].
    let flush = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", to = \"top\"),
                b := column(\"outn\", to = \"bottom\"),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(\"outp\", a, to = \"right\")),
                stage := cells(\"X7\", turned = {\"X7\": 270}),
                t_dn := track(wire(\"outn\", b, to = \"right\")),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {\"outp\": \"outn\"}, columns = {a: b}),
            ],
        ),
    ],
)
";
    let found = expanded(flush).expect("flush straps at disjoint pin heights should expand");
    let graph = found.graph.as_option().expect("graph");
    assert!(
        !graph.orders.iter().any(|o| o.label == "left_of(a, b)"),
        "disjoint top/bottom cell pins must not emit left_of(a, b): {:?}",
        graph.orders
    );
    assert!(
        graph.correspondences.iter().any(|c| {
            c.transform.as_known()
                == Some(graph_rust_proto::ledare::routing::correspondence::Transform::MIRROR_Y)
        }),
        "expected MIRROR_Y correspondence: {:?}",
        graph.correspondences
    );

    // Edge-only runs without tracks (landing flush on top/bottom pins and running to top/bottom).
    let edge_only = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", to = \"top\"),
                b := column(\"outn\", to = \"bottom\"),
                right_end(stage),
            ],
            rows = [
                stage := cells(\"X7\", turned = {\"X7\": 270}),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {\"outp\": \"outn\"}, columns = {a: b}),
            ],
        ),
    ],
)
";
    let found = expanded(edge_only).expect("edge-only flush straps at disjoint heights");
    assert!(
        !found
            .graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_of(a, b)"),
        "disjoint edge-only pins must not emit left_of(a, b)"
    );

    // Bracketed m4 columns landing by via over m3 straps on disjoint pins (hits
    // both run-vs-run on m4 and join-vs-join on m3), and single-station m4 vias
    // (hits join-vs-join on both m3 and m4).
    let via_runs = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", layer = \"m4\", to = \"top\", over = contact_set(stage, \"outp\")),
                b := column(\"outn\", layer = \"m4\", to = \"bottom\", over = contact_set(stage, \"outn\")),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(\"outp\", a, to = \"right\")),
                stage := cells(\"X7\", turned = {\"X7\": 270}),
                t_dn := track(wire(\"outn\", b, to = \"right\")),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {\"outp\": \"outn\"}, columns = {a: b}),
            ],
        ),
    ],
)
";
    let found = expanded(via_runs).expect("m4 via runs over m3 straps at disjoint heights");
    assert!(
        !found
            .graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_of(a, b)"),
        "disjoint m4-over-m3 runs must not emit left_of(a, b)"
    );

    // Two cells (even count of m3 pins -> middle-two gap via on the m3 strap).
    let two_cells_gap = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", layer = \"m4\", to = \"top\", over = contact_set(stage, \"outp\")),
                b := column(\"outn\", layer = \"m4\", to = \"bottom\", over = contact_set(stage, \"outn\")),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(\"outp\", a, to = \"right\")),
                stage := cells(\"X7 X9\", turned = {\"X7\": 270, \"X9\": 270}),
                t_dn := track(wire(\"outn\", b, to = \"right\")),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {\"outp\": \"outn\"}, columns = {a: b}),
            ],
        ),
    ],
)
";
    let found = expanded(two_cells_gap).expect("two-cell gap via runs at disjoint heights");
    assert!(
        !found
            .graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_of(a, b)"),
        "disjoint two-cell gap vias must not emit left_of(a, b)"
    );

    let single_vias = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", layer = \"m4\", over = contact_set(stage, \"outp\")),
                b := column(\"outn\", layer = \"m4\", over = contact_set(stage, \"outn\")),
                right_end(stage),
            ],
            rows = [
                stage := cells(\"X7\", turned = {\"X7\": 270}),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {\"outp\": \"outn\"}, columns = {a: b}),
            ],
        ),
    ],
)
";
    let found = expanded(single_vias).expect("single-station m4 vias at disjoint heights");
    assert!(
        !found
            .graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_of(a, b)"),
        "disjoint single-station m4 vias must not emit left_of(a, b)"
    );

    // Mixed run-vs-pin: a runs up from top pin, b is a single-station flush pin
    // on bottom pin -> apart; reversing a to run down from top pin crosses bottom
    // pin -> left_of(a, b) emitted.
    let mixed_apart = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", to = \"top\"),
                b := column(\"outn\"),
                right_end(stage),
            ],
            rows = [
                stage := cells(\"X7\", turned = {\"X7\": 270}),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
        ),
    ],
)
";
    let found = expanded(mixed_apart).expect("run up from top pin vs bottom flush pin");
    assert!(
        !found
            .graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_of(a, b)"),
        "run up from top pin must not face bottom flush pin"
    );

    let mixed_cross = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", to = \"bottom\"),
                b := column(\"outn\"),
                right_end(stage),
            ],
            rows = [
                stage := cells(\"X7\", turned = {\"X7\": 270}),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
        ),
    ],
)
";
    let found = expanded(mixed_cross).expect("run down from top pin vs bottom flush pin");
    assert!(
        found
            .graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_of(a, b)"),
        "run down from top pin crosses bottom flush pin and must emit left_of(a, b)"
    );
}

#[test]
fn mirror_y_columns_cell_pins_refuse_real_vertical_overlaps() {
    // 1. Crossed directions: `a` lands on bottom pin (`outn`, y=[400, 800]) and
    //    runs UP, while `b` lands on top pin (`outp`, y=[1600, 2000]) and runs DOWN.
    let crossed = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outn\", to = \"top\"),
                b := column(\"outp\", to = \"bottom\"),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(\"outn\", a, to = \"right\")),
                stage := cells(\"X7\", turned = {\"X7\": 270}),
                t_dn := track(wire(\"outp\", b, to = \"right\")),
            ],
            straps = [
                strap(\"outn\", [contacts(stage, \"outn\"), a], layer = \"m3\"),
                strap(\"outp\", [contacts(stage, \"outp\"), b], layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {\"outp\": \"outn\"}, columns = {a: b}),
            ],
        ),
    ],
)
";
    let err = expanded(crossed).unwrap_err();
    assert!(
        err.iter()
            .any(|m| m.contains("held at equal x by `mirror_y`") && m.contains("left_of(a, b)")),
        "crossed top/bottom pin runs must still be refused, got {err:?}"
    );

    // 2. Unturned X7: `outp` and `outn` stand at the same height y = [1400, 2000],
    //    so opposite-direction runs overlap across [1400, 2000] and emit left_of(a, b)
    //    (and conflict with `mirror_y` when paired).
    let same_height_runs = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", to = \"top\"),
                b := column(\"outn\", to = \"bottom\"),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(\"outp\", a, to = \"right\")),
                stage := cells(\"X7\"),
                t_dn := track(wire(\"outn\", b, to = \"right\")),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
        ),
    ],
)
";
    let found = expanded(same_height_runs).expect("same-height runs without mirror_y expand");
    assert!(
        found
            .graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_of(a, b)"),
        "same-height cell pins with opposite runs must emit left_of(a, b)"
    );

    // 3. Unturned X7 with single-station m4 vias over m3 straps: vias overlap
    //    at y = [1400, 2000], so left_of(a, b) is emitted.
    let same_height_vias = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", layer = \"m4\", over = contact_set(stage, \"outp\")),
                b := column(\"outn\", layer = \"m4\", over = contact_set(stage, \"outn\")),
                right_end(stage),
            ],
            rows = [
                stage := cells(\"X7\"),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
        ),
    ],
)
";
    let found = expanded(same_height_vias).expect("same-height m4 vias without mirror_y expand");
    assert!(
        found
            .graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_of(a, b)"),
        "same-height single-station m4 vias must emit left_of(a, b)"
    );

    // 3b. Crossed m4 via runs over m3 straps on X7 turned 270° with mirror_y:
    //     refused in expansion.
    let crossed_vias = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outn\", layer = \"m4\", to = \"top\", over = contact_set(stage, \"outn\")),
                b := column(\"outp\", layer = \"m4\", to = \"bottom\", over = contact_set(stage, \"outp\")),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(\"outn\", a, to = \"right\")),
                stage := cells(\"X7\", turned = {\"X7\": 270}),
                t_dn := track(wire(\"outp\", b, to = \"right\")),
            ],
            straps = [
                strap(\"outn\", [contacts(stage, \"outn\"), a], layer = \"m3\"),
                strap(\"outp\", [contacts(stage, \"outp\"), b], layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {\"outp\": \"outn\"}, columns = {a: b}),
            ],
        ),
    ],
)
";
    let err = expanded(crossed_vias).unwrap_err();
    assert!(
        err.iter()
            .any(|m| m.contains("held at equal x by `mirror_y`") && m.contains("left_of(a, b)")),
        "crossed m4-over-m3 pin runs must still be refused, got {err:?}"
    );

    // 4. Same direction: both run UP from X7 (turned 270°).
    let same_dir = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", to = \"top\"),
                b := column(\"outn\", to = \"top\"),
                right_end(stage),
            ],
            rows = [
                stage := cells(\"X7\", turned = {\"X7\": 270}),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
        ),
    ],
)
";
    let found = expanded(same_dir).expect("same-direction runs without mirror_y expand");
    assert!(
        found
            .graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_of(a, b)"),
        "both runs going up overlap above the top pin and must emit left_of(a, b)"
    );

    // 5. Passing through: `a` runs from t_up through stage to t_dn while `b` runs
    //    down from bottom pin.
    let passing_through = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", to = \"top\"),
                b := column(\"outn\", to = \"bottom\"),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(\"outp\", a, to = \"right\")),
                stage := cells(\"X7\", turned = {\"X7\": 270}),
                t_dn := track(wire(\"outp\", a, to = \"left\"), wire(\"outn\", b, to = \"right\")),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
        ),
    ],
)
";
    let found = expanded(passing_through).expect("passing-through without mirror_y expands");
    assert!(
        found
            .graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_of(a, b)"),
        "column passing strictly through cells row must emit left_of(a, b)"
    );
}

#[test]
fn mirror_y_columns_cross_frame_cell_pins_respect_vertical_direction() {
    // Second frame holds only `stage` (X7 turned 270°), so both columns have
    // frame-local span (0, 0) while extending up/down to tracks in the
    // neighbouring frame.
    let make = |a_net: &str, b_net: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(plug),
                right_end(plug),
            ],
            rows = [
                t_up := track(wire(\"{a_net}\", va_up := via(a), to = \"left\")),
                plug := cells(\"X3\"),
                t_dn := track(wire(\"{b_net}\", vb_dn := via(b), to = \"left\")),
            ],
        ),
        frame(
            columns = [
                left_end(stage),
                a := column(\"{a_net}\"),
                b := column(\"{b_net}\"),
                right_end(stage),
            ],
            rows = [
                stage := cells(\"X7\", turned = {{\"X7\": 270}}),
            ],
            straps = [
                strap(\"{a_net}\", [contacts(stage, \"{a_net}\"), va_cell := via(a)], layer = \"m3\"),
                strap(\"{b_net}\", [contacts(stage, \"{b_net}\"), vb_cell := via(b)], layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {{\"outp\": \"outn\"}}, columns = {{a: b}}),
            ],
        ),
    ],
    align = \"bottom\",
    statements = [
        above(va_up, va_cell),
        above(vb_cell, vb_dn),
    ],
)
"
        )
    };
    let ok = expanded(&make("outp", "outn"))
        .expect("cross-frame columns leaving top/bottom pins outward should expand");
    assert!(
        !ok.graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_of(a, b)"),
        "disjoint cross-frame cell-pin runs must not emit left_of(a, b)"
    );

    let err = expanded(&make("outn", "outp")).unwrap_err();
    assert!(
        err.iter()
            .any(|m| m.contains("held at equal x by `mirror_y`") && m.contains("left_of(a, b)")),
        "crossed cross-frame cell-pin runs must still be refused, got {err:?}"
    );

    // Also verify non-flush (`layer = "m5"` over `m4` straps above `m3` cell
    // pins) cross-frame cell pins: the front end defers via
    // `cells_pin_only_overlap` and expansion preserves each run's own-frame
    // `Def::Cells` endpoint.
    let make_m5 = |a_net: &str, b_net: &str| {
        make(a_net, b_net)
            .replace(
                &format!("a := column(\"{a_net}\"),"),
                &format!("a := column(\"{a_net}\", layer = \"m5\"),"),
            )
            .replace(
                &format!("b := column(\"{b_net}\"),"),
                &format!("b := column(\"{b_net}\", layer = \"m5\"),"),
            )
            .replace("layer = \"m3\"", "layer = \"m4\"")
    };
    let ok_m5 = expanded(&make_m5("outp", "outn"))
        .expect("non-flush cross-frame columns leaving top/bottom pins outward should expand");
    assert!(
        !ok_m5
            .graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_of(a, b)"),
        "disjoint non-flush cross-frame cell-pin runs must not emit left_of(a, b)"
    );
    let err_m5 = expanded(&make_m5("outn", "outp")).unwrap_err();
    assert!(
        err_m5
            .iter()
            .any(|m| m.contains("held at equal x by `mirror_y`") && m.contains("left_of(a, b)")),
        "crossed non-flush cross-frame cell-pin runs must still be refused, got {err_m5:?}"
    );

    // Different-layer same-direction case: M5 mixed column `a` leaves `stage`'s
    // bottom pin (`outn`) upward via an M4 strap to frame 0, while M4 local
    // column `b` leaves `stage`'s top pin (`outp`) upward. Their only shared
    // metal is M4 at `stage` (`va_cell`'s M4 via vs `b`'s upward M4 run), so
    // `cells_pin_only_overlap` defers to expansion and `left_of(b, va_cell,
    // layers = ["m4"])` is accepted when disjoint (`outn`/`outp`) and refused
    // when crossed (`outp`/`outn`) or when `b` passes strictly through `stage`.
    let make_mixed_diff_layer = |a_net: &str, b_net: &str, b_below: bool| {
        let extra_row = if b_below {
            format!("\n                t_dn := track(wire(\"{b_net}\", b, to = \"right\")),")
        } else {
            String::new()
        };
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(plug),
                right_end(plug),
            ],
            rows = [
                t_f := track(wire(\"{a_net}\", va_up := via(a), to = \"left\", layer = \"m4\")),
                plug := cells(\"X3\"),
            ],
        ),
        frame(
            columns = [
                left_end(stage),
                a := column(\"{a_net}\", layer = \"m5\"),
                b := column(\"{b_net}\", layer = \"m4\"),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(\"{b_net}\", b, to = \"right\", layer = \"m4\")),
                stage := cells(\"X7\", turned = {{\"X7\": 270}}),{extra_row}
            ],
            straps = [
                strap(\"{a_net}\", [contacts(stage, \"{a_net}\"), va_cell := via(a)], layer = \"m4\"),
                strap(\"{b_net}\", [contacts(stage, \"{b_net}\"), b], layer = \"m4\"),
            ],
        ),
    ],
    align = \"bottom\",
    statements = [
        above(va_up, va_cell),
        left_of(b, va_cell, layers = [\"m4\"]),
    ],
)
"
        )
    };
    let ok_diff = expanded(&make_mixed_diff_layer("outn", "outp", false))
        .expect("disjoint mixed M5-via vs local M4-run at cell pins should expand");
    assert!(
        !ok_diff
            .graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_of(a, b)"),
        "disjoint M4 via and upward M4 run must not emit bound left_of(a, b)"
    );
    let err_diff_crossed = expanded(&make_mixed_diff_layer("outp", "outn", false)).unwrap_err();
    assert!(
        err_diff_crossed
            .iter()
            .any(|m| m.contains("left_of(b, va_cell") && m.contains("left_of(a, b)")),
        "crossed M4 via and upward M4 run must be refused in expansion, got {err_diff_crossed:?}"
    );
    let err_diff_through = expanded(&make_mixed_diff_layer("outn", "outp", true)).unwrap_err();
    assert!(
        err_diff_through
            .iter()
            .any(|m| m.contains("against the written order")),
        "local M4 column passing strictly through stage must be refused by front end, \
         got {err_diff_through:?}"
    );
}

#[test]
fn reversed_left_of_across_cells_pins_refuses_crossed_and_keeps_disjoint() {
    // Helper returning raw diagnostics with source spans from expansion so we
    // verify conflicts are reported at the authored `left_of` statement.
    let expand_diagnostics = |text: &str| -> Result<Expanded, Vec<stick_frontend::Diagnostic>> {
        let pool =
            Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
        let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
        let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
        let circuit = runfile("FIXTURE_CIRCUIT");
        let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
            .unwrap()
            .without_port_pin_check();
        let pdk = Pdk::new("gf180mcuD");
        let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk))?;
        let document = read(text, &schema)?;
        let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
        let values = evaluate(&document, &parameters, pdk.clone())?;
        let switches = switches(&document, &parameters, pdk);
        let variant = resolve(&document, &switches, &values, &facts)?;
        let declarations = crate::declarations(&variant, "test.stk", text)?;
        let rows = stick_expansion_testing::placed(
            declarations,
            &Package::decode_from_slice(&circuit).unwrap(),
            &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
            &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
        )
        .expect("rows");
        super::expand_freeing(&variant, &rows, &facts, &super::Free::Nothing)
    };

    // 1. Crossed flush pins with NO `mirror_y`: `a` written before `b`, routed
    //    DOWN from top pin (`outp`, y=[1600, 2000]), `b` routed UP from bottom
    //    pin (`outn`, y=[400, 800]), plus reversed `left_of(b, a)`. Front end
    //    defers; expansion emits `left_of(a, b)` because the runs overlap and
    //    must refuse `left_of(b, a)` at the authored statement.
    let crossed_flush = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", to = \"bottom\"),
                b := column(\"outn\", to = \"top\"),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(\"outn\", b, to = \"right\")),
                stage := cells(\"X7\", turned = {\"X7\": 270}),
                t_dn := track(wire(\"outp\", a, to = \"right\")),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
        ),
    ],
    statements = [
        left_of(b, a),
    ],
)
";
    let diags = expand_diagnostics(crossed_flush).unwrap_err();
    let stmt_start = crossed_flush.find("left_of(b, a)").expect("statement") as u32;
    let stmt_end = stmt_start + "left_of(b, a)".len() as u32;
    assert!(
        diags.iter().any(|d| d.message.contains("left_of(b, a)")
            && d.message.contains("left_of(a, b)")
            && d.range.start == stmt_start
            && d.range.end == stmt_end),
        "expected crossed reversed left_of refusal at statement span ({stmt_start}..{stmt_end}), \
         got {diags:?}"
    );

    // 2. Disjoint flush pins with NO `mirror_y`: `a` routed UP from top pin,
    //    `b` routed DOWN from bottom pin, plus `left_of(b, a)`. No bound
    //    `left_of(a, b)` is emitted, so `left_of(b, a)` is kept cleanly.
    let disjoint_flush = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", to = \"top\"),
                b := column(\"outn\", to = \"bottom\"),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(\"outp\", a, to = \"right\")),
                stage := cells(\"X7\", turned = {\"X7\": 270}),
                t_dn := track(wire(\"outn\", b, to = \"right\")),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
        ),
    ],
    statements = [
        left_of(b, a),
    ],
)
";
    let ok = expanded(disjoint_flush).expect("disjoint reversed left_of should expand");
    let graph = ok.graph.as_option().expect("graph");
    assert!(
        !graph.orders.iter().any(|o| o.label == "left_of(a, b)"),
        "disjoint pins must not emit bound left_of(a, b)"
    );
    assert!(
        graph.orders.iter().any(|o| o.label == "left_of(b, a)"),
        "explicit left_of(b, a) must be emitted"
    );

    // 3. Crossed and disjoint m4-over-m3 via runs (both column-level and
    //    via-level `left_of`) without `mirror_y`.
    let crossed_vias = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", layer = \"m4\", to = \"bottom\", over = contact_set(stage, \"outp\")),
                b := column(\"outn\", layer = \"m4\", to = \"top\", over = contact_set(stage, \"outn\")),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(\"outn\", b, to = \"right\")),
                stage := cells(\"X7\", turned = {\"X7\": 270}),
                t_dn := track(wire(\"outp\", a, to = \"right\")),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), va := via(a)], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), vb := via(b)], layer = \"m3\"),
            ],
        ),
    ],
    statements = [
        left_of(vb, va),
    ],
)
";
    let err = expanded(crossed_vias).unwrap_err();
    assert!(
        err.iter()
            .any(|m| m.contains("left_of(vb, va)") && m.contains("left_of(a, b)")),
        "crossed via-level reversed left_of must be refused, got {err:?}"
    );

    let disjoint_vias = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", layer = \"m4\", to = \"top\", over = contact_set(stage, \"outp\")),
                b := column(\"outn\", layer = \"m4\", to = \"bottom\", over = contact_set(stage, \"outn\")),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(\"outp\", a, to = \"right\")),
                stage := cells(\"X7\", turned = {\"X7\": 270}),
                t_dn := track(wire(\"outn\", b, to = \"right\")),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
        ),
    ],
    statements = [
        left_of(b, a),
    ],
)
";
    let ok = expanded(disjoint_vias).expect("disjoint m4-over-m3 reversed left_of should expand");
    assert!(
        ok.graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_of(b, a)"),
        "explicit left_of(b, a) must be emitted on disjoint m4-over-m3 runs"
    );
    assert!(
        !ok.graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_of(a, b)"),
        "disjoint m4-over-m3 runs must not emit bound left_of(a, b)"
    );

    // 4. Same-height unturned X7 with opposite runs and reversed `left_of(b, a)`
    //    without `mirror_y`: must be refused in expansion.
    let same_height = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", to = \"top\"),
                b := column(\"outn\", to = \"bottom\"),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(\"outp\", a, to = \"right\")),
                stage := cells(\"X7\"),
                t_dn := track(wire(\"outn\", b, to = \"right\")),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
        ),
    ],
    statements = [
        left_of(b, a),
    ],
)
";
    let err = expanded(same_height).unwrap_err();
    assert!(
        err.iter()
            .any(|m| m.contains("left_of(b, a)") && m.contains("left_of(a, b)")),
        "same-height pins with reversed left_of must be refused, got {err:?}"
    );
}

#[test]
fn interframe_outer_column_orders_and_exclusions() {
    // Adjacent frames order outer columns against the neighbouring frame's
    // bands and outer columns on shared run metal, while:
    // - skipping a rail (or passive body rail for an m1 item) taken on to the
    //   column beyond its end;
    // - skipping different-layer outer columns (m3 vs m4);
    // - leaving same-frame outer columns to `Bound::Columns` (disjoint heights
    //   stay unordered);
    // - emitting no redundant direct orders across non-adjacent frames;
    // - catching reversed explicit `left_of` on inter-frame outer columns.
    let diagram = "layout(
    frames = [
        frame(
            columns = [
                left_end(tail, g0),
                right_end(tail, g0),
                r_m3 := column(\"outn\", to = \"top\"),
                r_m4 := column(\"outp\", layer = \"m4\", to = \"top\"),
                r_vss := column(\"vss\", to = \"bottom\"),
                r_body := column(\"vss\", layer = \"m1\"),
            ],
            rows = [
                t_l0 := track(wire(\"outn\", r_m3, to = \"left\")),
                t_l1 := track(wire(\"outp\", r_m4, layer = \"m4\", to = \"left\")),
                tail := row(\"M0\", sd = \"up\"),
                g0 := rail(\"vss\", v_g0 := via(r_vss)),
            ],
        ),
        frame(
            columns = [
                l_m3 := column(\"tail\", to = \"top\"),
                l_m4 := column(\"bias\", layer = \"m4\", to = \"top\"),
                left_end(pair, r1, body, g1),
                right_end(pair, r1, body, g1),
                m_top := column(\"outn\"),
                m_bot := column(\"outp\"),
            ],
            rows = [
                t_m_top := track(wire(\"outn\", m_top, to = \"right\")),
                t_m0 := track(wire(\"tail\", l_m3, contacts(pair, \"tail\"))),
                t_m1 := track(wire(\"bias\", l_m4, to = \"right\", layer = \"m4\")),
                pair := row(\"M1 | M2\", sd = \"up\"),
                r1 := resistors(\"R1\", body := rail(\"vss\", r_body), tap = \"down\"),
                g1 := rail(\"vss\", v_g1 := via(r_vss)),
                t_m_bot := track(wire(\"outp\", m_bot, to = \"right\")),
            ],
        ),
        frame(
            columns = [
                left_end(roof, load),
                right_end(roof, load),
            ],
            rows = [
                roof := rail(\"vdd\"),
                load := row(\"M3 | M4\", sd = \"down\"),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        above(v_g0, v_g1),
    ],
)
";
    let exp = expanded(diagram).unwrap_or_else(|errs| panic!("unexpected refusal: {errs:?}"));
    closed(&exp);
    let graph = exp.graph.as_option().expect("graph");
    let has = |label: &str, layer: Option<&str>| {
        graph.orders.iter().any(|o| {
            o.label == label
                && match layer {
                    Some(l) => o.layers.iter().any(|x| x == l),
                    None => true,
                }
        })
    };
    // Link A1: right-outer columns of `left` stand left of `mid`'s bands.
    assert!(has("left_of(r_m3, pair)", None));
    assert!(has("left_of(r_m3, r1)", None));
    assert!(has("left_of(r_m3, g1)", None));
    assert!(has("left_of(r_vss, pair)", None));
    // `g1` takes `r_vss` on beyond its end -> skipped.
    assert!(!has("left_of(r_vss, g1)", None));
    // `r1`'s `body` takes `r_body` (m1) on beyond its end -> skipped against `r1`,
    // while `r_body` still orders against `mid`'s other bands (`pair`, `g1`).
    assert!(!has("left_of(r_body, r1)", None));
    assert!(has("left_of(r_body, pair)", None));
    // Link A2: left-outer columns of `mid` stand right of `left`'s bands.
    assert!(has("left_of(tail, l_m3)", None));
    assert!(has("left_of(g0, l_m3)", None));
    assert!(has("left_of(tail, l_m4)", None));
    // Link B: shared run metal (m3 vs m3, m4 vs m4) ordered; different run layers skipped.
    assert!(has("left_of(r_m3, l_m3)", Some("m3")));
    assert!(has("left_of(r_m4, l_m4)", Some("m4")));
    assert!(!has("left_of(r_m3, l_m4)", None));
    assert!(!has("left_of(r_m4, l_m3)", None));
    // Same-frame outer columns with disjoint heights (`m_top` above, `m_bot` below) stay unordered.
    assert!(!has("left_of(m_top, m_bot)", None));
    // Adjacent pair `(mid, right)` orders `m_top` and `m_bot` left of `right`'s bands.
    assert!(has("left_of(m_top, load)", None));
    assert!(has("left_of(m_bot, roof)", None));
    // Non-adjacent frames (`left` vs `right`) emit no direct inter-frame order.
    assert!(!has("left_of(r_m3, load)", None));

    // Reversing an inter-frame Link B order with explicit `left_of` is refused.
    let reversed = "layout(
    frames = [
        frame(
            columns = [
                left_end(tail, g0),
                right_end(tail, g0),
                r_m3 := column(\"outn\", to = \"top\"),
            ],
            rows = [
                t_l0 := track(wire(\"outn\", r_m3, to = \"left\")),
                tail := row(\"M0\", sd = \"up\"),
                g0 := rail(\"vss\"),
            ],
        ),
        frame(
            columns = [
                l_m3 := column(\"tail\", to = \"top\"),
                left_end(pair, g1),
                right_end(pair, g1),
            ],
            rows = [
                t_m0 := track(wire(\"tail\", l_m3, contacts(pair, \"tail\"))),
                pair := row(\"M1 | M2\", sd = \"up\"),
                g1 := rail(\"vss\"),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        left_of(l_m3, r_m3),
    ],
)
";
    let errs = expanded(reversed).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("left_of(l_m3, r_m3)") && m.contains("left_of(r_m3, l_m3)")),
        "reversed inter-frame left_of must be refused, got {errs:?}"
    );

    // Link B skips a run-vs-single-station-node pair joined on their shared run
    // layer (`m3`), while still ordering a pair joined only on another layer
    // (`m2`).
    let joined_run_and_node = "layout(
    frames = [
        frame(
            columns = [
                left_end(tail, g0),
                right_end(tail, g0),
                r_same := column(\"outn\", to = \"top\"),
                r_diff := column(\"outp\", to = \"top\"),
            ],
            rows = [
                t_l0 := track(
                    wire(\"outn\", r_same, l_same, layer = \"m3\"),
                ),
                t_l1 := track(
                    wire(\"outp\", r_diff, l_diff, layer = \"m2\"),
                ),
                tail := row(\"M0\", sd = \"up\"),
                g0 := rail(\"vss\"),
            ],
        ),
        frame(
            columns = [
                l_same := column(\"outn\"),
                l_diff := column(\"outp\"),
                left_end(pair, g1),
                right_end(pair, g1),
            ],
            rows = [
                pair := row(\"M1 | M2\", sd = \"up\"),
                g1 := rail(\"vss\"),
            ],
        ),
    ],
    align = \"top\",
)
";
    let exp =
        expanded(joined_run_and_node).unwrap_or_else(|errs| panic!("unexpected refusal: {errs:?}"));
    closed(&exp);
    let graph = exp.graph.as_option().expect("graph");
    let has = |label: &str, layer: Option<&str>| {
        graph.orders.iter().any(|o| {
            o.label == label
                && match layer {
                    Some(l) => o.layers.iter().any(|x| x == l),
                    None => true,
                }
        })
    };
    // Joined directly on `m3`: horizontal `m3` wire already orders them.
    assert!(!has("left_of(r_same, l_same)", Some("m3")));
    // Joined only on `m2`: `m3` run and `m2->m3` via pad are not joined on `m3`.
    assert!(has("left_of(r_diff, l_diff)", Some("m3")));
}

#[test]
fn interframe_over_and_mixed_brackets_skip_contradictory_orders() {
    // Link A1 + Link B: a right-outer column anchored over a band of the next
    // frame via `over` and mixed-frame brackets stands inside that band and
    // must not receive `left_of(a, r)`, `left_of(a, g1)`, or `left_of(a, b)`.
    let link_a1_over = "layout(
    frames = [
        frame(
            columns = [
                left_end(pair, g0),
                right_end(pair, g0),
                a := column(\"outp\", layer = \"m4\", over = contact_set(r, \"outp\")),
            ],
            rows = [
                t_up := track(
                    wire(\"outp\", [contacts(pair, \"outp\"), contacts(r, \"outp\"), a], layer = \"m3\"),
                ),
                pair := row(\"M1 | M2\", sd = \"up\"),
                g0 := rail(\"vss\"),
            ],
        ),
        frame(
            columns = [
                b := column(\"outn\", layer = \"m4\", to = \"top\"),
                left_end(r, r_body, g1),
                right_end(r, r_body, g1),
            ],
            rows = [
                t_b := track(wire(\"outn\", b, to = \"right\", layer = \"m4\")),
                r := resistors(\"R1\", r_body := rail(\"vss\"), tap = \"down\"),
                g1 := rail(\"vss\"),
            ],
        ),
    ],
    align = \"bottom\",
)
";
    let exp = expanded(link_a1_over)
        .unwrap_or_else(|errs| panic!("mixed-frame over (Link A1) should expand: {errs:?}"));
    closed(&exp);
    let graph = exp.graph.as_option().expect("graph");
    assert!(
        !graph.orders.iter().any(|o| matches!(
            o.label.as_str(),
            "left_of(a, r)" | "left_of(a, g1)" | "left_of(a, b)"
        )),
        "Link A1/B must skip column anchored into next frame, got {:?}",
        graph.orders.iter().map(|o| &o.label).collect::<Vec<_>>()
    );
    // `b` is still an ordinary left-outer column of frame 1, so Link A2 keeps
    // ordering frame 0's bands left of `b`.
    assert!(graph.orders.iter().any(|o| o.label == "left_of(pair, b)"));

    // Link A2 + Link B mirror: a left-outer column of frame 1 anchored over a
    // band of frame 0 via `over` and mixed-frame brackets must not receive
    // `left_of(pair, b)`, `left_of(g0, b)`, or `left_of(a, b)`.
    let link_a2_over = "layout(
    frames = [
        frame(
            columns = [
                left_end(pair, g0),
                right_end(pair, g0),
                a := column(\"outn\", layer = \"m4\", to = \"top\"),
            ],
            rows = [
                t_a := track(wire(\"outn\", a, to = \"left\", layer = \"m4\")),
                t_up := track(
                    wire(\"outp\", [contacts(pair, \"outp\"), contacts(r, \"outp\"), b], layer = \"m3\"),
                ),
                pair := row(\"M1 | M2\", sd = \"up\"),
                g0 := rail(\"vss\"),
            ],
        ),
        frame(
            columns = [
                b := column(\"outp\", layer = \"m4\", over = contact_set(pair, \"outp\")),
                left_end(r, r_body, g1),
                right_end(r, r_body, g1),
            ],
            rows = [
                r := resistors(\"R1\", r_body := rail(\"vss\"), tap = \"down\"),
                g1 := rail(\"vss\"),
            ],
        ),
    ],
    align = \"bottom\",
)
";
    let exp = expanded(link_a2_over)
        .unwrap_or_else(|errs| panic!("mixed-frame over (Link A2) should expand: {errs:?}"));
    closed(&exp);
    let graph = exp.graph.as_option().expect("graph");
    assert!(
        !graph.orders.iter().any(|o| matches!(
            o.label.as_str(),
            "left_of(pair, b)" | "left_of(g0, b)" | "left_of(a, b)"
        )),
        "Link A2/B must skip column anchored into previous frame, got {:?}",
        graph.orders.iter().map(|o| &o.label).collect::<Vec<_>>()
    );
    // `a` is still an ordinary right-outer column of frame 0, so Link A1 keeps
    // ordering `a` left of frame 1's bands.
    assert!(graph.orders.iter().any(|o| o.label == "left_of(a, r)"));

    // Scoped `mirror_y` carrying a cross-frame anchor to a same-x mirror
    // partner (`c`) must also exclude `c` from Links A1 and B (and keep `b`'s
    // Link A2 order against frame 0's bands).
    let mirror_y_carried_anchor = "layout(
    frames = [
        frame(
            columns = [
                left_end(pair, g0),
                right_end(pair, g0),
                a := column(\"outp\", layer = \"m4\", over = contact_set(r, \"outp\")),
                c := column(\"outn\", layer = \"m4\", to = \"bottom\"),
            ],
            rows = [
                t_over := track(
                    wire(\"outp\", [contacts(pair, \"outp\"), contacts(r, \"outp\"), a], layer = \"m3\"),
                ),
                t_up := track(
                    wire(\"outp\", a, to = \"left\", layer = \"m2\"),
                ),
                t_dn := track(
                    wire(\"outn\", c, to = \"left\", layer = \"m2\"),
                ),
                pair := row(\"M1 | M2\", sd = \"up\"),
                g0 := rail(\"vss\"),
            ],
            symmetry = [
                mirror_y(
                    nets = {\"outp\": \"outn\"},
                    columns = {a: c},
                    within = [t_up, t_dn],
                ),
            ],
        ),
        frame(
            columns = [
                b := column(\"bias\", layer = \"m4\", to = \"top\"),
                left_end(r, r_body, g1),
                right_end(r, r_body, g1),
            ],
            rows = [
                t_b := track(wire(\"bias\", b, to = \"right\", layer = \"m4\")),
                r := resistors(\"R1\", r_body := rail(\"vss\"), tap = \"down\"),
                g1 := rail(\"vss\"),
            ],
        ),
    ],
    align = \"bottom\",
)
";
    let exp = expanded(mirror_y_carried_anchor).unwrap_or_else(|errs| {
        panic!("mirror_y carried cross-frame anchor should expand: {errs:?}")
    });
    closed(&exp);
    let graph = exp.graph.as_option().expect("graph");
    assert!(
        graph.correspondences.iter().any(|corr| {
            corr.pairs
                .iter()
                .any(|p| p.first.starts_with("a@") && p.second.starts_with("c@"))
        }),
        "expected mirror_y correspondence pairing `a` and `c`, got {:?}",
        graph.correspondences
    );
    assert!(
        !graph.orders.iter().any(|o| {
            matches!(
                o.label.as_str(),
                "left_of(a, r)"
                    | "left_of(a, g1)"
                    | "left_of(a, b)"
                    | "left_of(c, r)"
                    | "left_of(c, g1)"
                    | "left_of(c, b)"
            )
        }),
        "mirror_y partner `c` of cross-frame anchored `a` must skip Links A1/B, got {:?}",
        graph.orders.iter().map(|o| &o.label).collect::<Vec<_>>()
    );
    assert!(graph.orders.iter().any(|o| o.label == "left_of(pair, b)"));

    // Off-axis `half_turn` with `about` inside the neighbouring frame (`r`)
    // reflects `a` into `c` inside `r`, so `c` must also be excluded from
    // Links A1 and B (never receiving `left_of(c, r)`, `left_of(c, g1)`, or
    // `left_of(c, b)`).
    let half_turn_off_axis = "layout(
    frames = [
        frame(
            columns = [
                left_end(pair, g0),
                right_end(pair, g0),
                a := column(\"outp\", layer = \"m4\", over = contact_set(r, \"outp\")),
                c := column(\"outn\", layer = \"m4\", to = \"bottom\"),
            ],
            rows = [
                t_over := track(
                    wire(\"outp\", [contacts(pair, \"outp\"), contacts(r, \"outp\"), a], layer = \"m3\"),
                ),
                t_up := track(
                    wire(\"outp\", a, to = \"left\", layer = \"m2\"),
                ),
                t_dn := track(
                    wire(\"outn\", c, to = \"right\", layer = \"m2\"),
                ),
                pair := row(\"M1 | M2\", sd = \"up\"),
                g0 := rail(\"vss\"),
            ],
            symmetry = [
                half_turn(
                    nets = {\"outp\": \"outn\"},
                    columns = {a: c},
                    within = [t_up, t_dn],
                    about = [contact_set(r, \"outp\"), contact_set(r, \"outp\")],
                ),
            ],
        ),
        frame(
            columns = [
                b := column(\"bias\", layer = \"m4\", to = \"top\"),
                left_end(r, r_body, g1),
                right_end(r, r_body, g1),
            ],
            rows = [
                t_b := track(wire(\"bias\", b, to = \"right\", layer = \"m4\")),
                r := resistors(\"R1\", r_body := rail(\"vss\"), tap = \"down\"),
                g1 := rail(\"vss\"),
            ],
        ),
    ],
    align = \"bottom\",
)
";
    let exp = expanded(half_turn_off_axis)
        .unwrap_or_else(|errs| panic!("off-axis half_turn anchor should expand: {errs:?}"));
    closed(&exp);
    let graph = exp.graph.as_option().expect("graph");
    assert!(
        graph.correspondences.iter().any(|corr| {
            corr.pairs
                .iter()
                .any(|p| p.first.starts_with("a@") && p.second.starts_with("c@"))
        }),
        "expected half_turn correspondence pairing `a` and `c`, got {:?}",
        graph.correspondences
    );
    assert!(
        !graph.orders.iter().any(|o| {
            matches!(
                o.label.as_str(),
                "left_of(a, r)"
                    | "left_of(a, g1)"
                    | "left_of(a, b)"
                    | "left_of(c, r)"
                    | "left_of(c, g1)"
                    | "left_of(c, b)"
            )
        }),
        "off-axis half_turn partner `c` must skip Links A1/B, got {:?}",
        graph.orders.iter().map(|o| &o.label).collect::<Vec<_>>()
    );
    assert!(graph.orders.iter().any(|o| o.label == "left_of(pair, b)"));
}

#[test]
fn interframe_explicit_left_of_replaces_or_coexists_with_bound_order() {
    // Explicit `left_of(a, b)` agreeing with the frame order on two single-
    // station `m3` columns (each a via `m2 -> m3`) must replace Link B's weaker
    // `m3`-only `own` order without a duplicate-name failure, while explicit
    // `left_of(c, d, layers = ["m2"])` coexists with Link B's `m3`-only order.
    let diagram = "layout(
    frames = [
        frame(
            columns = [
                left_end(tail, g0),
                right_end(tail, g0),
                a := column(\"outn\"),
                c := column(\"vss\"),
            ],
            rows = [
                t0 := track(wire(\"outn\", a, to = \"left\")),
                tail := row(\"M0\", sd = \"up\"),
                g0 := rail(\"vss\", c),
            ],
        ),
        frame(
            columns = [
                b := column(\"outp\"),
                d := column(\"vdd\"),
                left_end(pair, g1),
                right_end(pair, g1),
            ],
            rows = [
                t1 := track(wire(\"outp\", b, to = \"right\")),
                t2 := track(wire(\"vdd\", d, to = \"right\")),
                pair := row(\"M1 | M2\", sd = \"up\"),
                g1 := rail(\"vss\"),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        left_of(a, b),
        left_of(c, d, layers = [\"m2\"]),
    ],
)
";
    let exp = expanded(diagram)
        .unwrap_or_else(|errs| panic!("agreeing explicit left_of must expand: {errs:?}"));
    closed(&exp);
    let graph = exp.graph.as_option().expect("graph");
    let ab_orders: Vec<_> = graph
        .orders
        .iter()
        .filter(|o| o.label == "left_of(a, b)")
        .collect();
    assert_eq!(
        ab_orders.len(),
        1,
        "expected 1 left_of(a, b), got {ab_orders:?}"
    );
    assert!(!ab_orders[0].own);
    assert_eq!(
        ab_orders[0].layers,
        vec!["m2".to_string(), "m3".to_string()]
    );
    assert!(
        graph
            .orders
            .iter()
            .any(|o| { o.label == "left_of(c, d)" && o.layers == vec!["m3".to_string()] && o.own }),
        "Link B m3-only order for (c, d) must stay alongside explicit m2-only left_of"
    );
    assert!(
        graph.orders.iter().any(|o| {
            o.label == "left_of(c, d, layers = [\"m2\"])"
                && o.layers == vec!["m2".to_string()]
                && !o.own
        }),
        "explicit m2-only left_of(c, d) must coexist with Link B"
    );
}

/// The graph's sites of `expanded`.
fn graph_sites(expanded: &Expanded) -> &[graph_rust_proto::ledare::routing::Site] {
    &expanded.graph.as_option().expect("a graph").sites
}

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
                u := column(\"vss\", layer = \"{column}\", to = \"top\"),
                v := column(\"vss\", layer = \"{column}\", to = \"top\"),
                left_end(n, g),
                right_end(n, g),
            ],
            rows = [
                n := row(\"M0\", sd = \"down\"),
                g := rail(\"vss\", contacts(n, \"vss\"), {join}{to}),
            ],
        ),
    ],
    straps = [strap(\"vss\", u, g, layer = \"{strap}\")],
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
                g1 := rail("vss", contacts(n1, "vss")),
            ],
        ),
        frame(
            columns = [
                u := column("vss", to = "top"),
                v := column("vss", to = "top"),
                left_end(n2, g2),
                right_end(n2, g2),
                w := column("vss", to = "top"),
            ],
            rows = [
                n2 := row("M1 M2", sd = "down"),
                g2 := rail("vss", u, v, w),
            ],
        ),
        frame(
            columns = [
                left_end(n3, g3),
                right_end(n3, g3),
            ],
            rows = [
                n3 := row("M0", sd = "down"),
                g3 := rail("vss", contacts(n3, "vss")),
            ],
        ),
    ],
    straps = [
        strap("vss", g1, g2, layer = "m2"),
        strap("vss", g2, g3, layer = "m2"),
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
                u := column("vss", layer = "m2", to = "top"),
            ],
            rows = [
                n1 := row("M0", sd = "down"),
                g := rail("vss", u),
            ],
        ),
        frame(
            columns = [
                v := column("vss", layer = "m2", to = "top"),
                left_end(n2, g2),
                right_end(n2, g2),
            ],
            rows = [
                n2 := row("M1", sd = "down"),
                g2 := rail("vss", v),
            ],
        ),
    ],
    straps = [strap("vss", g, g2, layer = "{layer}")],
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
                g1 := rail("vss", contacts(n1, "vss")),
            ],
        ),
        frame(
            columns = [
                v := column("vss", to = "top"),
                left_end(n2, g2),
                right_end(n2, g2),
            ],
            rows = [
                n2 := row("M1 M2", sd = "down"),
                g2 := rail("vss", v, width = 2000),
            ],
        ),
    ],
    straps = [
        strap("vss", g1, g2, layer = "m2"),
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
    // rail's line (`above(t, g)`), as in `landings_strap_over`: the order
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
                g1 := rail(\"vss\", contacts(n1, \"vss\")),
            ],
        ),
        frame(
            columns = [
                v := column(\"vss\", layer = \"m2\", to = \"top\"),
                left_end(n, g),
                right_end(n, g),
            ],
            rows = [
                n := row(\"M0\", below = [t := track(wire(\"tail\", contacts(n, \"tail\")))], sd = \"down\"),
                g := rail(\"vss\", contacts(n, \"vss\"), v),
            ],
        ),
    ],
    straps = [strap(\"vss\", g1, g, layer = \"m3\")],
)
";
    let found = expanded(text).expect("expanded");
    closed(&found);
    assert_eq!(graph_sites(&found).len(), 1);
    let graph = found.graph.as_option().expect("a graph");
    let above: Vec<&Vec<String>> = graph
        .orders
        .iter()
        .filter(|o| o.label == "above(t, g)")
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
                a := column(\"vss\", layer = \"m2\", to = \"top\"),
                u := column(\"vss\", layer = \"m2\", to = \"top\"),
                left_end(n, g),
                right_end(n, g),
                w := column(\"vss\", layer = \"m2\", to = \"top\"),
                b := column(\"vss\", layer = \"m2\", to = \"top\"),
            ],
            rows = [
                n := row(\"M0\", sd = \"down\"),
                g := rail(\"vss\", contacts(n, \"vss\"), u, w),
            ],
            symmetry = [mirror_x(columns = {a: b, u: w})],
        ),
    ],
    straps = [
        strap(\"vss\", a, g, layer = \"m3\"),
        strap(\"vss\", g, b, layer = \"m3\"),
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
                u := column(\"vss\", layer = \"m2\", to = [\"top\", \"bottom\"]),
                v := column(\"vss\", layer = \"m2\", to = [\"top\", \"bottom\"]),
                left_end(upper, g, lower),
                right_end(upper, g, lower),
            ],
            rows = [
                upper := row(\"M0\", sd = \"down\"),
                g := rail(\"vss\", contacts(upper, \"vss\"), contacts(lower, \"vss\"), v),
                lower := row(\"M0\", sd = \"up\"),
            ],
            symmetry = [mirror_y()],
        ),
    ],
    straps = [strap(\"vss\", u, g, layer = \"m3\")],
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
fn mixed_frame_column_run_emits_end_and_column_orders_for_foreign_leg() {
    // A mixed column (`mix_a`, declared in frame 0 on m3, landing at top track
    // `t_top` in frame 0 AND on `t_other` in frame 1) must emit both its
    // `Bound::End` order against lower band `mid_vss` and its `Bound::Columns`
    // order against lower own-frame column `local_bot` without hitting an
    // internal facing failure.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(pair, mid_vss),
                right_end(pair, mid_vss),
                mix_a := column(\"outp\", layer = \"m3\"),
                local_bot := column(\"outn\", layer = \"m3\", to = \"bottom\"),
            ],
            rows = [
                t_top := track(
                    wire(\"outp\", contacts(pair, \"outp\"), va_0 := via(mix_a)),
                ),
                pair := row(\"M1 | M2\", sd = \"up\"),
                mid_vss := rail(\"vss\"),
                t_bot := track(
                    wire(\"outn\", local_bot, to = \"left\"),
                ),
            ],
        ),
        frame(
            columns = [
                left_end(roof, load),
                right_end(roof, load),
            ],
            rows = [
                roof := rail(\"vdd\"),
                load := row(\"M3 | M4\", sd = \"down\"),
                t_other := track(
                    wire(\"outp\", va_f := via(mix_a), to = \"right\"),
                ),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        above(va_0, va_f),
    ],
)
";
    let exp = expanded(text).unwrap_or_else(|errs| panic!("unexpected refusal: {errs:?}"));
    let graph = exp.graph.as_option().expect("graph");
    let has_order = |label: &str, layer: Option<&str>| {
        graph.orders.iter().any(|o| {
            o.label == label
                && match layer {
                    Some(l) => o.layers.iter().any(|x| x == l),
                    None => true,
                }
        })
    };
    assert!(has_order("left_of(pair, mix_a)", None));
    assert!(has_order("left_of(mid_vss, mix_a)", None));
    assert!(has_order("left_of(mix_a, local_bot)", Some("m3")));
}

#[test]
fn pin_filter_splits_cuts_and_no_end_pads_on_unmirrored_cell_row() {
    // Unmirrored `stages := cells("X1 X2")`: `mid` has `X1.y` (two shapes .0,
    // .1) and `X2.a`. Splitting `without = ["X2.a"]` and `only = ["X2.a"],
    // cuts = "one"` with `no_end_pads(at = [x2])` must keep all three vias in
    // the wire while stating single-cut and releasing end pads ONLY on
    // `stages.X2.a.via`.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(stages),
                right_end(stages),
            ],
            rows = [
                stages := cells(
                    \"X1 X2\",
                    above = [
                        t := track(
                            wire(
                                \"mid\",
                                contacts(stages, \"mid\", without = [\"X2.a\"]),
                                x2 := contacts(stages, \"mid\", only = [\"X2.a\"], cuts = \"one\"),
                                layer = \"m4\",
                            ),
                        ),
                    ],
                ),
            ],
        ),
    ],
    statements = [
        no_end_pads(at = [x2], why = \"release only X2.a's via\"),
    ],
)
";
    let exp = expanded(text).expect("split filtered joins expand");
    closed(&exp);
    let m = made(&exp);
    assert_eq!(
        m.vias.iter().map(|v| v.0.as_str()).collect::<Vec<_>>(),
        [
            "t.mid/stages.X1.y.0.via",
            "t.mid/stages.X1.y.1.via",
            "t.mid/stages.X2.a.via",
        ]
    );
    let stmts: Vec<String> = exp
        .statements
        .iter()
        .map(expanded_text::statement_text)
        .collect();
    assert!(
        stmts
            .iter()
            .any(|s| s.contains("single cuts") && s.contains("t.mid/stages.X2.a.via")),
        "expected single cuts on X2.a alone, got {stmts:?}"
    );
    assert!(
        !stmts.iter().any(|s| s.contains("stages.X1.y")),
        "X1.y vias must not be named by single cuts or no end pads: {stmts:?}"
    );
    assert!(
        stmts
            .iter()
            .any(|s| s.contains("no end pads") && s.contains("t.mid/stages.X2.a.via")),
        "expected no end pads on X2.a alone, got {stmts:?}"
    );
}

#[test]
fn pin_filter_supports_subset_wires_column_between_split_joins_over_left_of_and_passives() {
    // 1. Two separate subset wires on one track (testing distinct wire names
    //    and multi-shape `X1.y` selection).
    let two_wires = stages(
        "                    above = [\n\
         \x20                       t := track(\n\
         \x20                           wire(\"mid\", contacts(stages, \"mid\", only = [\"X1.y\"]), layer = \"m4\"),\n\
         \x20                           wire(\"mid\", contacts(stages, \"mid\", only = [\"X2.a\"]), layer = \"m4\"),\n\
         \x20                       ),\n\
         \x20                   ],\n",
    );
    let exp = expanded(&two_wires).expect("two filtered wires on one track expand");
    closed(&exp);
    let m = made(&exp);
    assert_eq!(
        m.vias.iter().map(|v| v.0.as_str()).collect::<Vec<_>>(),
        [
            "t.mid.stages.only.X1.y/stages.X1.y.0.via",
            "t.mid.stages.only.X1.y/stages.X1.y.1.via",
            "t.mid.stages.only.X2.a/stages.X2.a.via",
        ]
    );

    // 2. Column placed between two split filtered joins + `left_of` against a
    //    filtered `contact_set` + flush column on m3 with filtered `over`.
    let column_between = "layout(
    frames = [
        frame(
            columns = [
                left_end(stages),
                mid_col := column(\"mid\", layer = \"m5\", to = \"top\"),
                flush_col := column(
                    \"mid\",
                    over = contact_set(stages, \"mid\", only = [\"X2.a\"]),
                    layer = \"m4\",
                    to = \"top\",
                ),
                right_end(stages),
            ],
            rows = [
                stages := cells(
                    \"X1 X2\",
                    above = [
                        t := track(
                            wire(
                                \"mid\",
                                contacts(stages, \"mid\", only = [\"X1.y\"]),
                                mid_col,
                                [contacts(stages, \"mid\", only = [\"X2.a\"]), flush_col],
                                layer = \"m4\",
                            ),
                        ),
                    ],
                ),
            ],
        ),
    ],
    statements = [
        left_of(mid_col, contact_set(stages, \"mid\", only = [\"X2.a\"])),
    ],
)
";
    let exp = expanded(column_between).expect("split joins with column and filtered over/left_of");
    closed(&exp);
    let graph = exp.graph.as_option().expect("graph");
    assert!(
        graph
            .orders
            .iter()
            .any(|o| o.label.contains("only = [\"X2.a\"]")
                && o.items.iter().any(|i| i == "native.stages.X2.a")),
        "expected left_of order targeting X2.a support alone"
    );
    assert!(
        !graph
            .orders
            .iter()
            .any(|o| o.label.contains("only = [\"X2.a\"]")
                && o.items.iter().any(|i| i.contains("X1.y"))),
        "left_of on only=[\"X2.a\"] must not emit order against X1.y"
    );

    // 3. Passive row (`resistors("R1 R2")`) on shared net `"mid"` (`R1.b`, `R2.a`).
    let passive = "layout(
    frames = [
        frame(
            columns = [
                left_end(chain, body),
                right_end(chain, body),
            ],
            rows = [
                chain := resistors(\"R1 R2\", body := rail(\"vss\"), tap = \"down\"),
            ],
            straps = [
                strap(
                    \"mid\",
                    contacts(chain, \"mid\", without = [\"R2.a\"]),
                    contacts(chain, \"mid\", only = [\"R2.a\"], cuts = \"one\"),
                    layer = \"m2\",
                ),
            ],
        ),
    ],
)
";
    let exp = expanded(passive).expect("filtered resistor strap expands");
    closed(&exp);
    let stmts: Vec<String> = exp
        .statements
        .iter()
        .map(expanded_text::statement_text)
        .collect();
    assert!(
        stmts
            .iter()
            .any(|s| s.contains("single cuts") && s.contains("chain.R2.a.via")),
        "expected single cuts on R2.a alone: {stmts:?}"
    );
    assert!(
        !stmts.iter().any(|s| s.contains("chain.R1.b")),
        "R1.b must not be forced single_cuts: {stmts:?}"
    );
}

#[test]
fn pin_filter_flows_to_meet_and_line_up_and_over_images() {
    // 1. `meet` and `line_up` carry `filter` into declarations and `Expanded.meets`.
    let text = "layout(
    frames = [
        frame(
            columns = [left_end(upper, lower, third), right_end(upper, lower, third)],
            rows = [
                upper := cells(\"X1 X2\"),
                lower := cells(\"XP\", turned = [\"XP\"]),
                third := cells(\"XN\"),
            ],
        ),
    ],
    statements = [
        exact_gap(upper, lower, 0),
        meet(
            contact_set(upper, \"vss\", only = [\"X2.vss\"]),
            contact_set(lower, \"vss\"),
        ),
        line_up(
            contact_set(upper, \"vdd\", without = [\"X1.vdd\"]),
            contact_set(third, \"vdd\"),
        ),
    ],
)
";
    let exp = expanded(text).expect("filtered meet and line_up expand");
    let [meeting] = &exp.meets[..] else {
        panic!("expected one meeting: {:?}", exp.meets);
    };
    assert_eq!(meeting.a, ["upper.X2.vss"]);
    assert_eq!(meeting.b, ["lower.XP.vss"]);

    // 2. Under `mirror_x`, matching `over` pin filters (`X1.vss` outer left
    //    and `X2.vss` outer right) pass, while mismatched pins (`X1.vss` outer
    //    left and `XN.vss` inner right) are refused by expansion's
    //    `over_images`.
    let mirror_over = |right_pin: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(pair),
                c_left := column(
                    \"vss\",
                    over = contact_set(left(pair), \"vss\", only = [\"X1.vss\"]),
                    layer = \"m5\",
                    to = \"top\",
                ),
                c_right := column(
                    \"vss\",
                    over = contact_set(right(pair), \"vss\", only = [\"{right_pin}\"]),
                    layer = \"m5\",
                    to = \"top\",
                ),
                right_end(pair),
            ],
            rows = [
                t := track(
                    wire(
                        \"vss\",
                        [contacts(left(pair), \"vss\"), c_left],
                        [contacts(right(pair), \"vss\"), c_right],
                        layer = \"m4\",
                    ),
                ),
                pair := cells(\"X1 XP | XN X2\", mirrored = [\"X1\", \"XP\"]),
            ],
            symmetry = [
                mirror_x(
                    columns = {{c_left: c_right}},
                ),
            ],
        ),
    ],
)
"
        )
    };
    assert!(
        expanded(&mirror_over("X2.vss")).is_ok(),
        "outer left X1.vss and outer right X2.vss are images under mirror_x"
    );
    let err = expanded(&mirror_over("XN.vss")).unwrap_err();
    assert!(
        err.iter()
            .any(|d| d.contains("don't stand at each other's mirror places")),
        "expected over_images refusal under mirror_x, got {err:?}"
    );

    // 3. Filtered passive row (`resistors`) with asymmetric terminal selection
    //    across `mirror_x` lists the unmatched terminal in `Expanded.unpaired`
    //    instead of silently dropping it.
    let mirrored_resistors = |mid_joins: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                outp_col := column(\"outp\", to = \"top\"),
                mid_left := column(\"mid\", to = \"top\"),
                left_end(pair, body),
                right_end(pair, body),
                mid_right := column(\"mid\", to = \"top\"),
                outn_col := column(\"outn\", to = \"top\"),
            ],
            rows = [
                pair := resistors(
                    \"R1 | R3\",
                    body := rail(\"vss\"),
                    tap = \"down\",
                    turned = {{\"R1\": 90, \"R3\": 270}},
                ),
            ],
            straps = [
                strap(\"outp\", outp_col, contacts(pair, \"outp\"), layer = \"m2\"),
                strap(\"mid\", mid_left, {mid_joins}, mid_right, layer = \"m2\"),
                strap(\"outn\", contacts(pair, \"outn\"), outn_col, layer = \"m2\"),
            ],
            symmetry = [
                mirror_x(
                    nets = schematic(),
                    columns = {{mid_left: mid_right}},
                ),
            ],
        ),
    ],
)
"
        )
    };
    // When both mirror-image terminals (`R1.b` and `R3.b`) are taken via
    // separate filtered joins, nothing is unpaired.
    let matched_res = expanded(&mirrored_resistors(
        "contacts(pair, \"mid\", only = [\"R1.b\"]), contacts(pair, \"mid\", only = [\"R3.b\"])",
    ))
    .expect("matched filtered resistors expand");
    assert!(
        matched_res.unpaired.is_empty(),
        "matched filtered resistor pair must have no unpaired pins: {:?}",
        matched_res.unpaired
    );
    // When only `R1.b` is taken on the wire, its via has no mirror partner and
    // is listed in `Expanded.unpaired`.
    let asym_res = expanded(&mirrored_resistors(
        "contacts(pair, \"mid\", only = [\"R1.b\"])",
    ))
    .expect("unpaired filtered resistor expands");
    let unpaired_contacts: Vec<&str> = asym_res
        .unpaired
        .iter()
        .map(|u| u.contact.as_str())
        .collect();
    assert!(
        unpaired_contacts.contains(&"pair.R1.b"),
        "expected pair.R1.b listed in Expanded.unpaired, got {unpaired_contacts:?}"
    );

    // 4. Filtered strap on a mirrored `cells` row matches only the pins the
    //    strap actually took, not untaken pins of the row.
    let mirrored_cell_strap = |right_pin: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [left_end(pair), right_end(pair)],
            rows = [
                pair := cells(\"X1 XP | XN X2\", mirrored = [\"X1\", \"XP\"]),
            ],
            straps = [
                strap(
                    \"vss\",
                    contacts(left(pair), \"vss\", only = [\"X1.vss\"]),
                    contacts(right(pair), \"vss\", only = [\"{right_pin}\"]),
                    layer = \"m4\",
                ),
            ],
            symmetry = [
                mirror_x(),
            ],
        ),
    ],
)
"
        )
    };
    let matched_strap =
        expanded(&mirrored_cell_strap("X2.vss")).expect("matched filtered cell strap expands");
    assert!(
        matched_strap.unpaired.is_empty(),
        "matched filtered cell strap must have no unpaired pins: {:?}",
        matched_strap.unpaired
    );
    let mismatched_strap =
        expanded(&mirrored_cell_strap("XN.vss")).expect("mismatched filtered cell strap expands");
    let strap_unpaired: Vec<&str> = mismatched_strap
        .unpaired
        .iter()
        .map(|u| u.contact.as_str())
        .collect();
    assert!(
        strap_unpaired.contains(&"pair.X1.vss") && strap_unpaired.contains(&"pair.XN.vss"),
        "expected both pair.X1.vss and pair.XN.vss in Expanded.unpaired, got {strap_unpaired:?}"
    );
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
                c_mid := column(\"mid\", layer = \"m3\", to = \"top\"),
                right_end(stages, pair, tie, chain, body),
            ],
            rows = [
                t_vss := track(
                    wire(\"vss\", contacts(stages, \"vss\"), layer = \"m4\"),
                ),
                stages := cells(\"X1 X2\"),
                t_tail := track(
                    wire(\"tail\", contacts(pair, \"tail\"), layer = \"m2\"),
                ),
                pair := row(\"M1 M2\", sd = \"up\"),
                tie := rail(\"vss\"),
                chain := resistors(\"R1 R2\", body := rail(\"vss\"), tap = \"down\"),
            ],
            straps = [
                strap(\"mid\", contacts(chain, \"mid\"), c_mid, layer = \"m2\"),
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
                t_vss := track(wire(\"vss\", contacts(stages, \"vss\"), layer = \"m4\")),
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
    let sub_exp = super::expand_freeing(&variant, &rows, &facts, &super::Free::Nothing).unwrap();
    assert_eq!(pin_of(&sub_exp, "t_vss.vss/stages.X1.vss.via"), "");
    assert_eq!(pin_of(&sub_exp, "t_vss.vss/stages.X2.vss.via"), "");
}

/// Expands `text` against `FIXTURE_CIRCUIT` after applying `edit_circuit` to
/// the top module (for varying transistor widths), returning diagnostics with
/// their spans so callers can check both wording and source location.
fn expanded_with_circuit(
    text: &str,
    edit_circuit: impl FnOnce(&mut Package),
) -> Result<(Expanded, Rows), Vec<stick_frontend::Diagnostic>> {
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let mut package = Package::decode_from_slice(&runfile("FIXTURE_CIRCUIT")).unwrap();
    edit_circuit(&mut package);
    let circuit_bytes = package.encode_to_vec();
    let facts = Facts::decode(&circuit_bytes, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk))?;
    let document = read(text, &schema)?;
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone())?;
    let switches = switches(&document, &parameters, pdk);
    let variant = resolve(&document, &switches, &values, &facts)?;
    let declarations = crate::declarations(&variant, "test.stk", text)?;
    let rows = stick_expansion_testing::placed(
        declarations,
        &package,
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .unwrap_or_else(|problems| panic!("rows failed to place: {problems}"));
    let expanded = super::expand_freeing(&variant, &rows, &facts, &super::Free::Nothing)?;
    Ok((expanded, rows))
}

fn set_mos_finger_width(package: &mut Package, device_name: &str, width_nm: i64) {
    let module = package
        .modules
        .iter_mut()
        .find(|m| m.name == package.top)
        .expect("top module");
    let Some(circuit_rust_proto::ledare::module::Body::Netlist(netlist)) = module.body.as_mut()
    else {
        panic!("expected netlist module");
    };
    let dev = netlist
        .devices
        .iter_mut()
        .find(|d| d.name == device_name)
        .unwrap_or_else(|| panic!("missing device {device_name}"));
    let Some(circuit_rust_proto::ledare::device::Kind::Mosfet(mos)) = dev.kind.as_mut() else {
        panic!("{device_name} is not a MOSFET");
    };
    mos.finger_width_nm = width_nm;
}

#[test]
fn mirror_y_refuses_unequal_image_rows_between_paired_bands() {
    let text = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(vdd_p, outer_p, mid_p, inner_p, ax, inner_n, mid_n, outer_n, vdd_n),
                right_end(vdd_p, outer_p, mid_p, inner_p, ax, inner_n, mid_n, outer_n, vdd_n),
            ],
            rows = [
                vdd_p := rail("vdd", contacts(outer_p, "vdd")),
                outer_p := row("M4", sd = "up"),
                mid_p := row("ME", sd = "up"),
                inner_p := row("M0", sd = "down"),
                ax := rail("vss", contacts(inner_p, "vss"), contacts(inner_n, "vss")),
                inner_n := row("M0", sd = "up"),
                mid_n := row("MF", sd = "down"),
                outer_n := row("M3", sd = "down"),
                vdd_n := rail("vdd", contacts(outer_n, "vdd")),
            ],
            symmetry = [
                mirror_y(nets = {"outp": "outn"}),
            ],
        ),
    ],
)
"#;
    // Unequal interior rows: ME (1000 nm) vs MF (2000 nm) refused at mirror_y.
    let diags = expanded_with_circuit(text, |pkg| {
        set_mos_finger_width(pkg, "ME", 1000);
        set_mos_finger_width(pkg, "MF", 2000);
    })
    .unwrap_err();
    assert_eq!(diags.len(), 1, "{diags:?}");
    let msg = &diags[0].message;
    assert!(
        msg.contains("this mirror_y holds image gaps between its bands equal"),
        "{msg}"
    );
    assert!(
        msg.contains("`vdd_p`/`vdd_n`") || msg.contains("`outer_p`/`outer_n`"),
        "{msg}"
    );
    assert!(msg.contains("`ax`"), "{msg}");
    assert!(
        msg.contains("`mid_p` (") && msg.contains("and `mid_n` ("),
        "{msg}"
    );
    let span_text = &text[diags[0].range.start as usize..diags[0].range.end as usize];
    assert!(span_text.starts_with("mirror_y("), "{span_text:?}");

    // Matching their widths fixes the height mismatch and expands cleanly.
    let (ok, _) = expanded_with_circuit(text, |pkg| {
        set_mos_finger_width(pkg, "ME", 2000);
        set_mos_finger_width(pkg, "MF", 2000);
    })
    .expect("equal-height image rows expand");
    closed(&ok);

    // Small height mismatch (280 nm < raw 320 nm rail height, > shrunk m1 pin
    // window slack) is still caught early thanks to native pin pad shrinking.
    let small = expanded_with_circuit(text, |pkg| {
        set_mos_finger_width(pkg, "ME", 1000);
        set_mos_finger_width(pkg, "MF", 1280);
    })
    .unwrap_err();
    assert_eq!(small.len(), 1, "{small:?}");
    assert!(small[0].message.contains("`mid_p` ("), "{small:?}");
    assert!(small[0].message.contains("`mid_n` ("), "{small:?}");
}

#[test]
fn mirror_y_reports_multiple_unequal_image_rows_and_even_bands_and_half_turn() {
    // 1. Two unequal image row pairs in the same conflicting span (a transistor
    //    row pair and a rail pair of different widths) are both named together.
    let two_unequal = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(vdd_p, outer_p, mid_p, bar_p, inner_p, ax, inner_n, bar_n, mid_n, outer_n, vdd_n),
                right_end(vdd_p, outer_p, mid_p, bar_p, inner_p, ax, inner_n, bar_n, mid_n, outer_n, vdd_n),
            ],
            rows = [
                vdd_p := rail("vdd", contacts(outer_p, "vdd")),
                outer_p := row("M4", sd = "up"),
                mid_p := row("ME", sd = "up"),
                bar_p := rail("vss", width = 500),
                inner_p := row("M0", sd = "down"),
                ax := rail("vss", contacts(inner_p, "vss"), contacts(inner_n, "vss")),
                inner_n := row("M0", sd = "up"),
                bar_n := rail("vss", width = 1100),
                mid_n := row("MF", sd = "down"),
                outer_n := row("M3", sd = "down"),
                vdd_n := rail("vdd", contacts(outer_n, "vdd")),
            ],
            symmetry = [
                mirror_y(nets = {"outp": "outn"}),
            ],
        ),
    ],
)
"#;
    let diags = expanded_with_circuit(two_unequal, |pkg| {
        set_mos_finger_width(pkg, "ME", 1000);
        set_mos_finger_width(pkg, "MF", 2000);
    })
    .unwrap_err();
    assert_eq!(diags.len(), 1, "{diags:?}");
    let msg = &diags[0].message;
    assert!(
        msg.contains("`mid_p` (") && msg.contains("`mid_n` ("),
        "{msg}"
    );
    assert!(
        msg.contains("`bar_p` (") && msg.contains("`bar_n` ("),
        "{msg}"
    );
    assert!(
        msg.find("`mid_p`").unwrap() < msg.find("`bar_p`").unwrap(),
        "outer unequal pair should appear before inner: {msg}"
    );

    // 2. Even number of bands (no middle rail, axis track between xv_p and xv_n).
    let even_bands = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(vdd_p, outer_p, mid_p, inner_p, xv_p, xv_n, inner_n, mid_n, outer_n, vdd_n),
                tail_c := column("tail"),
                right_end(vdd_p, outer_p, mid_p, inner_p, xv_p, xv_n, inner_n, mid_n, outer_n, vdd_n),
            ],
            rows = [
                vdd_p := rail("vdd", contacts(outer_p, "vdd")),
                outer_p := row("M4", sd = "up"),
                mid_p := row("ME", sd = "up"),
                inner_p := row("M0", sd = "down"),
                xv_p := rail("vss", contacts(inner_p, "vss")),
                t_axis := track(wire("tail", tail_c, to = "right")),
                xv_n := rail("vss", contacts(inner_n, "vss")),
                inner_n := row("M0", sd = "up"),
                mid_n := row("MF", sd = "down"),
                outer_n := row("M3", sd = "down"),
                vdd_n := rail("vdd", contacts(outer_n, "vdd")),
            ],
            symmetry = [
                mirror_y(nets = {"outp": "outn"}, about = t_axis),
            ],
        ),
    ],
)
"#;
    let diags = expanded_with_circuit(even_bands, |pkg| {
        set_mos_finger_width(pkg, "ME", 1000);
        set_mos_finger_width(pkg, "MF", 2000);
    })
    .unwrap_err();
    assert_eq!(diags.len(), 1, "{diags:?}");
    let msg = &diags[0].message;
    assert!(msg.contains("`xv_p`/`xv_n`"), "{msg}");
    assert!(
        msg.contains("`mid_p` (") && msg.contains("`mid_n` ("),
        "{msg}"
    );

    // 3. `half_turn` derives the same equal gaps and reports at `half_turn`.
    let half_turn_text = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(vdd_p, outer_p, mid_p, inner_p, ax, inner_n, mid_n, outer_n, vdd_n),
                right_end(vdd_p, outer_p, mid_p, inner_p, ax, inner_n, mid_n, outer_n, vdd_n),
            ],
            rows = [
                vdd_p := rail("vdd", contacts(outer_p, "vdd")),
                outer_p := row("M4", sd = "up"),
                mid_p := row("ME", sd = "up"),
                inner_p := row("M0 | M0", sd = "down"),
                ax := rail("vss", contacts(inner_p, "vss"), contacts(inner_n, "vss")),
                inner_n := row("M0 | M0", sd = "up"),
                mid_n := row("MF", sd = "down"),
                outer_n := row("M3", sd = "down"),
                vdd_n := rail("vdd", contacts(outer_n, "vdd")),
            ],
            symmetry = [
                half_turn(nets = {"outp": "outn"}),
            ],
        ),
    ],
)
"#;
    let diags = expanded_with_circuit(half_turn_text, |pkg| {
        set_mos_finger_width(pkg, "ME", 1000);
        set_mos_finger_width(pkg, "MF", 2000);
        let Some(circuit_rust_proto::ledare::module::Body::Netlist(netlist)) =
            pkg.modules[0].body.as_mut()
        else {
            panic!("netlist");
        };
        let m0 = netlist.devices.iter_mut().find(|d| d.name == "M0").unwrap();
        let Some(circuit_rust_proto::ledare::device::Kind::Mosfet(mos)) = m0.kind.as_mut() else {
            panic!("mosfet");
        };
        mos.fingers = 4;
    })
    .unwrap_err();
    assert_eq!(diags.len(), 1, "{diags:?}");
    let msg = &diags[0].message;
    assert!(
        msg.contains("this half_turn holds image gaps between its bands equal"),
        "{msg}"
    );
    assert!(
        msg.contains("`mid_p` (") && msg.contains("`mid_n` ("),
        "{msg}"
    );
    let span_text = &half_turn_text[diags[0].range.start as usize..diags[0].range.end as usize];
    assert!(span_text.starts_with("half_turn("), "{span_text:?}");

    // 4. Minimal conflicting span: when `bar_p`/`bar_n` differs slightly
    //    between `outer` and `mid_rail` (within pin-window slack, so `outer`
    //    and `mid_rail` agree) while `mid_p`/`mid_n` differs by 1000 nm
    //    between `mid_rail` and `ax`, only the minimal conflicting span
    //    (`mid_rail_p`/`mid_rail_n` vs `ax`) is reported and only
    //    `mid_p`/`mid_n` is blamed.
    let minimal_span = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(vdd_p, outer_p, bar_p, mrail_p, mid_p, inner_p, ax, inner_n, mid_n, mrail_n, bar_n, outer_n, vdd_n),
                vss_c := column("vss"),
                right_end(vdd_p, outer_p, bar_p, mrail_p, mid_p, inner_p, ax, inner_n, mid_n, mrail_n, bar_n, outer_n, vdd_n),
            ],
            rows = [
                vdd_p := rail("vdd", contacts(outer_p, "vdd")),
                outer_p := row("M4", sd = "up"),
                bar_p := rail("vss", width = 400),
                mrail_p := rail("vss", vss_c),
                mid_p := row("ME", sd = "up"),
                inner_p := row("M0", sd = "down"),
                ax := rail("vss", contacts(inner_p, "vss"), contacts(inner_n, "vss")),
                inner_n := row("M0", sd = "up"),
                mid_n := row("MF", sd = "down"),
                mrail_n := rail("vss", vss_c),
                bar_n := rail("vss", width = 420),
                outer_n := row("M3", sd = "down"),
                vdd_n := rail("vdd", contacts(outer_n, "vdd")),
            ],
            symmetry = [
                mirror_y(nets = {"outp": "outn"}),
            ],
        ),
    ],
)
"#;
    let diags = expanded_with_circuit(minimal_span, |pkg| {
        set_mos_finger_width(pkg, "ME", 1000);
        set_mos_finger_width(pkg, "MF", 2000);
    })
    .unwrap_err();
    assert_eq!(diags.len(), 1, "{diags:?}");
    let msg = &diags[0].message;
    assert!(
        msg.contains("`mrail_p`/`mrail_n`") && msg.contains("`ax`"),
        "{msg}"
    );
    assert!(
        msg.contains("`mid_p` (") && msg.contains("`mid_n` ("),
        "{msg}"
    );
    assert!(
        !msg.contains("`bar_p`"),
        "subsumed outer mismatch must not be blamed: {msg}"
    );
}

#[test]
fn mirror_y_image_height_check_has_no_false_positives() {
    // 1. Two-band `within` has only one gap (no `Alike`), so unequal heights
    //    are not refused by the equal-gap height check.
    let two_bands = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(gnd, mid_p, mid_n),
                b_c := column("bias"),
                right_end(gnd, mid_p, mid_n),
            ],
            rows = [
                gnd := rail("vss"),
                mid_p := row("ME", sd = "up"),
                t_up := track(wire("bias", gate(mid_p, "bias"), b_c)),
                t_dn := track(wire("bias", gate(mid_n, "bias"), b_c)),
                mid_n := row("MF", sd = "down"),
            ],
            symmetry = [
                mirror_y(nets = {"outp": "outn"}, within = [mid_p, mid_n]),
            ],
        ),
    ],
)
"#;
    let (ok, _) = expanded_with_circuit(two_bands, |pkg| {
        set_mos_finger_width(pkg, "ME", 1000);
        set_mos_finger_width(pkg, "MF", 2000);
    })
    .expect("two-band mirror_y has no Alike gaps");
    closed(&ok);

    // 2. Unequal interior rows with only one constrained band pair (outer
    //    vdd rails paired, no inner native-pin pair) leave the axis height
    //    uncontradicted and expand cleanly.
    let single_constrained = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(vdd_p, outer_p, mid_p, ax, mid_n, outer_n, vdd_n),
                right_end(vdd_p, outer_p, mid_p, ax, mid_n, outer_n, vdd_n),
            ],
            rows = [
                vdd_p := rail("vdd", contacts(outer_p, "vdd")),
                outer_p := row("M4", sd = "up"),
                mid_p := row("ME", sd = "up"),
                ax := rail("vss"),
                mid_n := row("MF", sd = "down"),
                outer_n := row("M3", sd = "down"),
                vdd_n := rail("vdd", contacts(outer_n, "vdd")),
            ],
            symmetry = [
                mirror_y(nets = {"outp": "outn"}),
            ],
        ),
    ],
)
"#;
    let (ok, _) = expanded_with_circuit(single_constrained, |pkg| {
        set_mos_finger_width(pkg, "ME", 1000);
        set_mos_finger_width(pkg, "MF", 2000);
    })
    .expect("single constrained band pair has no height contradiction");
    closed(&ok);

    // 3. Outermost image rows whose outer heights differ while their facing
    //    inner edges (gates) and the middle axis rail mirror cleanly.
    let outermost_unequal = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(outer_p, inner_p, ax, inner_n, outer_n),
                b_c := column("bias"),
                right_end(outer_p, inner_p, ax, inner_n, outer_n),
            ],
            rows = [
                outer_p := row("ME", sd = "up"),
                t_up := track(wire("bias", gate(outer_p, "bias"), b_c)),
                inner_p := row("M0", sd = "down"),
                ax := rail("vss", contacts(inner_p, "vss"), contacts(inner_n, "vss")),
                inner_n := row("M0", sd = "up"),
                t_dn := track(wire("bias", gate(outer_n, "bias"), b_c)),
                outer_n := row("MF", sd = "down"),
            ],
            symmetry = [
                mirror_y(nets = {"outp": "outn"}),
            ],
        ),
    ],
)
"#;
    let (ok, _) = expanded_with_circuit(outermost_unequal, |pkg| {
        set_mos_finger_width(pkg, "ME", 1000);
        set_mos_finger_width(pkg, "MF", 2000);
    })
    .expect("outermost rows with differing outer heights still mirror on facing edges");
    closed(&ok);

    // 3b. When outermost unequal rows DO fix `about` through their outer S/D
    //     straps (which stretch to each row's full height), directional
    //     endpoint attribution catches the mismatch and blames `outer_p`/`outer_n`.
    let outermost_sd_about = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(outer_p, inner_p, ax, inner_n, outer_n),
                o_c := column("outp"),
                n_c := column("outn"),
                right_end(outer_p, inner_p, ax, inner_n, outer_n),
            ],
            rows = [
                t_up := track(wire("outp", contacts(outer_p, "outp"), o_c)),
                outer_p := row("ME", sd = "up"),
                inner_p := row("M0", sd = "down"),
                ax := rail("vss", contacts(inner_p, "vss"), contacts(inner_n, "vss")),
                inner_n := row("M0", sd = "up"),
                outer_n := row("MF", sd = "down"),
                t_dn := track(wire("outn", contacts(outer_n, "outn"), n_c)),
            ],
            symmetry = [
                mirror_y(nets = {"outp": "outn"}, columns = {o_c: n_c}),
            ],
        ),
    ],
)
"#;
    let diags = expanded_with_circuit(outermost_sd_about, |pkg| {
        set_mos_finger_width(pkg, "ME", 1000);
        set_mos_finger_width(pkg, "MF", 2000);
    })
    .unwrap_err();
    assert_eq!(diags.len(), 1, "{diags:?}");
    let msg = &diags[0].message;
    assert!(
        msg.contains("`outer_p`/`outer_n`") && msg.contains("`ax`"),
        "{msg}"
    );
    assert!(
        msg.contains("`outer_p` (") && msg.contains("`outer_n` ("),
        "{msg}"
    );

    // 4. Equal-height rows with mismatched `sd` orientation are not falsely
    //    blamed on unequal image row heights.
    let equal_heights_same_sd = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(outer_p, inner_p, ax, inner_n, outer_n),
                b_c := column("bias"),
                right_end(outer_p, inner_p, ax, inner_n, outer_n),
            ],
            rows = [
                outer_p := row("ME", sd = "up"),
                t_up := track(wire("bias", gate(outer_p, "bias"), b_c)),
                inner_p := row("M0", sd = "down"),
                ax := rail("vss", contacts(inner_p, "vss"), contacts(inner_n, "vss")),
                inner_n := row("M0", sd = "up"),
                t_dn := track(wire("bias", gate(outer_n, "bias"), b_c)),
                outer_n := row("MF", sd = "up"),
            ],
            symmetry = [
                mirror_y(nets = {"outp": "outn"}),
            ],
        ),
    ],
)
"#;
    let res = expanded_with_circuit(equal_heights_same_sd, |pkg| {
        set_mos_finger_width(pkg, "ME", 2000);
        set_mos_finger_width(pkg, "MF", 2000);
    });
    if let Err(diags) = res {
        for d in &diags {
            assert!(
                !d.message.contains("differ in height"),
                "equal-height rows must not be blamed for differing heights: {}",
                d.message
            );
        }
    }

    // 5. `head_cuts = "one"` on a row inside the span re-places that row in
    //    `draw/lowering.rs`, where its shrunk gate head can cancel an initial
    //    imbalance (M9 with `head_cuts = "one"` drops by 470 nm, canceling
    //    bar_p=710 vs bar_n=500 and M9 vs MF); expansion must not refuse it.
    let head_cuts_cancels = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(vdd_p, outer_p, mid_p, bar_p, inner_p, ax, inner_n, bar_n, mid_n, outer_n, vdd_n),
                right_end(vdd_p, outer_p, mid_p, bar_p, inner_p, ax, inner_n, bar_n, mid_n, outer_n, vdd_n),
            ],
            rows = [
                vdd_p := rail("vdd", contacts(outer_p, "vdd")),
                outer_p := row("M4", sd = "up"),
                mid_p := row("M9", sd = "up"),
                take_bias := track(wire("bias", gate(mid_p, "bias", head_cuts = "one"))),
                bar_p := rail("vss", width = 710),
                inner_p := row("M0", sd = "down"),
                ax := rail("vss", contacts(inner_p, "vss"), contacts(inner_n, "vss")),
                inner_n := row("M0", sd = "up"),
                bar_n := rail("vss", width = 500),
                mid_n := row("MF", sd = "down"),
                outer_n := row("M3", sd = "down"),
                vdd_n := rail("vdd", contacts(outer_n, "vdd")),
            ],
            symmetry = [
                mirror_y(nets = {"outp": "outn"}),
            ],
        ),
    ],
)
"#;
    let (ok, _) = expanded_with_circuit(head_cuts_cancels, |_| {})
        .expect("head_cuts re-places mid_p in draw/lowering so span must be skipped");
    closed(&ok);

    // 6. Canceling interior height differences (mid: +600 nm, bar: -600 nm)
    //    expand cleanly when orientations match, and are not falsely blamed
    //    when an orientation mismatch (`outer_p` `sd = "down"`) breaks
    //    symmetry.
    let canceling_rails = |outer_p_sd: &str| {
        format!(
            r#"layout(
    frames = [
        frame(
            columns = [
                left_end(vdd_p, outer_p, mid_p, bar_p, inner_p, ax, inner_n, bar_n, mid_n, outer_n, vdd_n),
                right_end(vdd_p, outer_p, mid_p, bar_p, inner_p, ax, inner_n, bar_n, mid_n, outer_n, vdd_n),
            ],
            rows = [
                vdd_p := rail("vdd", contacts(outer_p, "vdd")),
                outer_p := row("M4", sd = "{outer_p_sd}"),
                mid_p := rail("vss", width = 1100),
                bar_p := rail("vss", width = 500),
                inner_p := row("M0", sd = "down"),
                ax := rail("vss", contacts(inner_p, "vss"), contacts(inner_n, "vss")),
                inner_n := row("M0", sd = "up"),
                bar_n := rail("vss", width = 1100),
                mid_n := rail("vss", width = 500),
                outer_n := row("M3", sd = "down"),
                vdd_n := rail("vdd", contacts(outer_n, "vdd")),
            ],
            symmetry = [
                mirror_y(nets = {{"outp": "outn"}}),
            ],
        ),
    ],
)
"#
        )
    };
    let (ok, _) = expanded_with_circuit(&canceling_rails("up"), |_| {})
        .expect("canceling interior heights expand cleanly");
    closed(&ok);
    let flipped = expanded_with_circuit(&canceling_rails("down"), |_| {});
    if let Err(diags) = flipped {
        for d in &diags {
            assert!(
                !d.message.contains("differ in height"),
                "canceling interior heights must not be blamed for an orientation mismatch: {}",
                d.message
            );
        }
    }
    // Same flipped orientation with M4 wider than M3 (1100 vs 1000 nm): making
    // outer_p taller moves its fixed mirror centre closer to ax rather than
    // causing the mismatch, so directional endpoint attribution must not blame
    // outer_p/outer_n either.
    let flipped_wider = expanded_with_circuit(&canceling_rails("down"), |pkg| {
        set_mos_finger_width(pkg, "M4", 1100);
    });
    if let Err(diags) = flipped_wider {
        for d in &diags {
            assert!(
                !d.message.contains("differ in height"),
                "an endpoint height difference that reduces an orientation mismatch must not be \
                 blamed: {}",
                d.message
            );
        }
    }
}

#[test]
fn column_joining_opposite_aligned_rails_merges_into_one_station() {
    // 1. Two mirrored frames aligned via `align_lines(axis(s_left), axis(s_right))` with a shared
    //    `vss` column between them, joining a track above `g1` in frame 0 and a
    //    track below `g2` in frame 1: both rails merge into one station node
    //    with no vertical segment between them and no `above` needed.
    let opposite = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1, l1),
                right_end(u1, g1, l1),
                vss_c := column("vss"),
            ],
            rows = [
                t_top := track(wire("vss", vss_c, to = "left")),
                u1 := row("ME", sd = "down"),
                g1 := rail("vss", contacts(u1, "vss"), contacts(l1, "vss"), v1 := via(vss_c)),
                l1 := row("MF", sd = "up"),
            ],
            symmetry = [s_left := mirror_y(nets = {"outp": "outn"})],
        ),
        frame(
            columns = [left_end(u2, g2, l2), right_end(u2, g2, l2)],
            rows = [
                u2 := row("MC", sd = "down"),
                g2 := rail("vss", contacts(u2, "vss"), contacts(l2, "vss"), v2 := via(vss_c)),
                l2 := row("MD", sd = "up"),
                t_bot := track(wire("vss", vss_c, to = "right")),
            ],
            symmetry = [s_right := mirror_y(nets = {"outp": "outn"})],
        ),
    ],
    statements = [
        align_lines(axis(s_left), axis(s_right)),
        no_end_pads(at = [v1, v2], why = "merged station test"),
    ],
    interface = interface(
        ports = [
            port("vss", between_joins(vss_c, t_top, g2)),
        ],
    ),
)
"#;
    let found = expanded(opposite).expect("opposite aligned rails expand cleanly");
    closed(&found);
    let graph = found.graph.as_option().expect("a graph");

    // One shared station via (`v1`), no second node `v2`, and no vertical segment
    // between `g1` and `g2`.
    let vias: Vec<&str> = graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(node::Kind::Via(v)) if v.name == "v1" || v.name == "v2" => Some(v.name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(vias, ["v1"], "both rail joins must share one via: {vias:?}");

    // Both rails continue on m1 into the single shared station `v1`, from opposite sides.
    let continuations: Vec<(&str, &str, &str, i32)> = graph
        .segments
        .iter()
        .filter(|s| s.continues)
        .map(|s| {
            (
                s.name.as_str(),
                s.start.as_str(),
                s.end.as_str(),
                s.direction.to_i32(),
            )
        })
        .collect();
    assert_eq!(
        continuations,
        [
            (
                "g1/right_end-vss_c",
                "g1.right_end",
                "v1",
                graph_rust_proto::ledare::routing::segment::Direction::RIGHT as i32
            ),
            (
                "g2/left_end-vss_c",
                "g2.left_end",
                "v1",
                graph_rust_proto::ledare::routing::segment::Direction::LEFT as i32
            ),
        ],
        "{continuations:?}"
    );

    // Column segments go `t_bot -> v1 -> t_top` directly, with no segment between `g1` and `g2`.
    let col_segs: Vec<(&str, &str, &str)> = graph
        .segments
        .iter()
        .filter(|s| s.name.starts_with("vss_c/"))
        .map(|s| (s.name.as_str(), s.start.as_str(), s.end.as_str()))
        .collect();
    assert_eq!(
        col_segs,
        [
            ("vss_c/g1-t_top", "v1", "vss_c@t_top"),
            ("vss_c/t_bot-g1", "vss_c@t_bot", "v1"),
        ],
        "{col_segs:?}"
    );

    // `pin = [t_top, g2]` resolves `g2` to the merged station and exports `vss_c/g1-t_top`.
    assert!(
        graph
            .exports
            .iter()
            .any(|e| e.net == "vss" && e.segment == "vss_c/g1-t_top"),
        "{:?}",
        graph.exports
    );

    // `no_end_pads(at = [v1, v2])` deduplicates onto the single via `v1`.
    let no_pads: Vec<&[String]> = found
        .statements
        .iter()
        .filter_map(|s| match &s.kind {
            Some(statements_rust_proto::ledare::statement::Kind::NoEndPads(r)) => {
                Some(r.at.as_slice())
            }
            _ => None,
        })
        .collect();
    assert_eq!(no_pads, [vec!["v1".to_string()].as_slice()]);

    // 2. Labelling only the second rail's via names the merged station by that label.
    let second_label = opposite
        .replace("v1 := via(vss_c)", "vss_c")
        .replace("at = [v1, v2]", "at = [v2]");
    let found_second = expanded(&second_label).expect("second-via label expands");
    closed(&found_second);
    let graph_second = found_second.graph.as_option().expect("a graph");
    assert!(
        graph_second
            .nodes
            .iter()
            .any(|n| matches!(&n.kind, Some(node::Kind::Via(v)) if v.name == "v2")),
        "merged station should take the written via label `v2`"
    );

    // 3. Conflicting `cuts` on the two joins of the merged station is refused; matching `cuts` passes.
    let conflict_cuts = opposite
        .replace("v1 := via(vss_c)", "v1 := via(vss_c, cuts = \"one\")")
        .replace("v2 := via(vss_c)", "v2 := via(vss_c, cuts = \"two_x\")");
    let errs = expanded(&conflict_cuts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("state the via v1 two ways in their `cuts`")),
        "{errs:?}"
    );
    let same_cuts = opposite
        .replace("v1 := via(vss_c)", "v1 := via(vss_c, cuts = \"one\")")
        .replace("v2 := via(vss_c)", "v2 := via(vss_c, cuts = \"one\")");
    let found_cuts = expanded(&same_cuts).expect("matching cuts expand cleanly");
    closed(&found_cuts);

    // 4. Opposite-side rail (m1) + strap (m2) on aligned rails merges into one m1..m3 via,
    //    and a within-ends rail + aligned strap merges into one rail-pin via (`Via.at`).
    let rail_plus_strap = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1),
                right_end(u1, g1),
                vss_c := column("vss", to = ["top", "bottom"]),
            ],
            rows = [
                u1 := row("M0", sd = "down"),
                g1 := rail("vss", contacts(u1, "vss")),
            ],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [
                u2 := row("M9", sd = "down"),
                g2 := rail("vss", contacts(u2, "vss"), vss_c),
            ],
        ),
    ],
    straps = [strap("vss", g1, vss_c, layer = "m2")],
    statements = [align_lines(midline(g1), midline(g2))],
)
"#;
    let found_rs = expanded(rail_plus_strap).expect("rail + aligned strap expands cleanly");
    closed(&found_rs);
    let g_rs = found_rs.graph.as_option().expect("a graph");
    assert!(
        g_rs.nodes
            .iter()
            .any(|n| matches!(&n.kind, Some(node::Kind::Via(v)) if v.name == "vss_c@g2" && v.bottom == "m1" && v.top == "m3")),
        "{:?}",
        g_rs.nodes
    );

    let within_plus_strap = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1),
                vss_c := column("vss", to = ["top", "bottom"]),
                right_end(u1, g1),
            ],
            rows = [
                u1 := row("M0", sd = "down"),
                g1 := rail("vss", contacts(u1, "vss"), vss_c),
            ],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [
                u2 := row("M9", sd = "down"),
                g2 := rail("vss", contacts(u2, "vss")),
            ],
        ),
    ],
    straps = [strap("vss", vss_c, g2, layer = "m2")],
    statements = [align_lines(midline(g1), midline(g2))],
)
"#;
    let found_ws = expanded(within_plus_strap).expect("within-ends rail + aligned strap expands");
    closed(&found_ws);
    let g_ws = found_ws.graph.as_option().expect("a graph");
    assert!(
        g_ws.nodes.iter().any(|n| matches!(
            &n.kind,
            Some(node::Kind::Via(v)) if v.name == "vss_c@g1" && v.at.as_deref() == Some("vss_c@g1.pin")
        )),
        "merged within-ends station must keep its rail pin `at`: {:?}",
        g_ws.nodes
    );

    // 5. Merged station under an inter-frame strap does not open as a single-end `rail_end` site.
    let merged_under_strap = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1),
                right_end(u1, g1),
                vss_c := column("vss", to = ["top", "bottom"]),
            ],
            rows = [
                u1 := row("M0", sd = "down"),
                g1 := rail("vss", contacts(u1, "vss"), vss_c),
            ],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [
                u2 := row("M9", sd = "down"),
                g2 := rail("vss", contacts(u2, "vss"), vss_c),
            ],
        ),
    ],
    straps = [strap("vss", g1, g2, layer = "m4")],
)
"#;
    let found_ms = expanded(merged_under_strap).expect("merged station under strap expands");
    closed(&found_ms);
    assert!(
        graph_sites(&found_ms).is_empty(),
        "merged station must not become a rail_end site: {:?}",
        graph_sites(&found_ms)
    );

    // 6. Defense-in-depth in expansion (`stations.rs`) when an explicit `above`
    //    between merged aligned rail vias reaches expansion directly.
    let errs = expanded_with(opposite, |variant| {
        let v1 = variant
            .things
            .iter()
            .position(|t| t.label.as_deref() == Some("v1"))
            .map(|i| stick_frontend::Id(i as u32))
            .expect("v1");
        let v2 = variant
            .things
            .iter()
            .position(|t| t.label.as_deref() == Some("v2"))
            .map(|i| stick_frontend::Id(i as u32))
            .expect("v2");
        variant.statements.push(stick_frontend::variant::Statement {
            kind: stick_frontend::variant::StatementKind::Above {
                a: v1,
                b: v2,
                layers: None,
            },
            range: stick_frontend::Span::default(),
            why: None,
            text: "above(v1, v2)".to_string(),
        });
    })
    .unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("stand at one height") && m.contains("`align_lines`")),
        "{errs:?}"
    );

    // 7. Merged m1..m4 station (m3 column joining own-frame aligned rail via m4 strap
    //    and foreign-frame aligned rail directly on m1) emits an m2 column order
    //    against an adjacent m2 column spanning that height.
    let merged_m1_m4_order = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1),
                right_end(u1, g1),
                vss_c := column("vss", layer = "m3", to = ["top", "bottom"]),
                side_m2 := column("tail", layer = "m2", to = "bottom"),
            ],
            rows = [
                t_top := track(wire("tail", contacts(u1, "tail"), side_m2)),
                u1 := row("M0", sd = "down"),
                g1 := rail("vss", contacts(u1, "vss")),
            ],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [
                u2 := row("M9", sd = "down"),
                g2 := rail("vss", contacts(u2, "vss"), vss_c),
            ],
        ),
    ],
    straps = [strap("vss", g1, vss_c, layer = "m4")],
    statements = [align_lines(midline(g1), midline(g2))],
)
"#;
    let found_order = expanded(merged_m1_m4_order).expect("merged m1..m4 beside m2 expands");
    closed(&found_order);
    let g_order = found_order.graph.as_option().expect("a graph");
    assert!(
        g_order.nodes.iter().any(|n| matches!(
            &n.kind,
            Some(node::Kind::Via(v)) if v.name == "vss_c@g2" && v.bottom == "m1" && v.top == "m4"
        )),
        "expected merged m1..m4 via: {:?}",
        g_order.nodes
    );
    assert!(
        g_order.orders.iter().any(|o| {
            o.direction.as_known()
                == Some(graph_rust_proto::ledare::routing::spatial_order::Direction::LEFT_TO_RIGHT)
                && o.items.iter().any(|i| i == "vss_c@g2")
                && o.items.iter().any(|i| i.starts_with("side_m2/"))
                && (o.layers.is_empty() || o.layers.iter().any(|l| l == "m2"))
        }),
        "expected LEFT_TO_RIGHT order on m2 between vss_c@g2 and side_m2: {:?}",
        g_order.orders
    );
}

#[test]
fn between_joins_station_membership_tracks_multi_piece_exports_vertical_strap_and_device_contact_set()
 {
    use expansion_rust_proto::ledare::stick::authored_access_leaf;
    use physical_interface_rust_proto::ledare::Axis;
    use stick_frontend::variant::{AccessExpr, JoinEndpoint, PortBody};

    // 1. Three-stop column `c_out`: authored `port("outn", between_joins(c_out, t_top, t_bot))`
    //    using Def::Track endpoints must emit individual per-piece Export entries
    //    (not combined via `export_parts`), while `authored_interface` groups both
    //    pieces into ONE public site.
    let extra_port_cols = r#"
                p_bias := column("bias", layer = "m3", to = ["top", "bottom"]),
                p_inn := column("inn", layer = "m3", to = ["top", "bottom"]),
                p_inp := column("inp", layer = "m3", to = ["top", "bottom"]),
                p_mid := column("mid", layer = "m3", to = ["top", "bottom"]),
                p_outp := column("outp", layer = "m3", to = ["top", "bottom"]),
                p_vdd := column("vdd", layer = "m3", to = ["top", "bottom"]),
                p_vss := column("vss", layer = "m3", to = ["top", "bottom"]),
"#;
    let extra_port_decls = r#"
            port("bias", p_bias),
            port("inn", p_inn),
            port("inp", p_inp),
            port("mid", p_mid),
            port("outp", p_outp),
            port("vdd", p_vdd),
            port("vss", p_vss),
"#;

    let authored_three_stop = format!(
        r#"layout(
    interface = interface(
        ports = [
            port("outn", between_joins(c_out, t_top, t_bot)),
            {extra_port_decls}
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(g1, r1, r2, g2, r3, g3),
                c_out := column("outn", layer = "m3"),
                right_end(g1, r1, r2, g2, r3, g3),
                {extra_port_cols}
            ],
            rows = [
                g1 := rail("vss"),
                r1 := row(
                    "M1",
                    below = [t_top := track(wire("outn", c_out, contacts(r1, "outn")))],
                    sd = "up",
                ),
                r2 := row(
                    "MB",
                    below = [t_mid := track(wire("outn", c_out, contacts(r2, "outn")))],
                    sd = "up",
                ),
                g2 := rail("vss"),
                r3 := row(
                    "M3",
                    below = [t_bot := track(wire("outn", c_out, contacts(r3, "outn")))],
                    sd = "up",
                ),
                g3 := rail("vdd"),
            ],
        ),
    ],
)
"#
    );
    let exp_authored = expanded(&authored_three_stop).expect("authored three-stop expands");
    let authored_exports: Vec<_> = exp_authored
        .graph
        .as_option()
        .unwrap()
        .exports
        .iter()
        .filter(|e| e.net == "outn")
        .cloned()
        .collect();
    assert_eq!(authored_exports.len(), 2, "expected 2 per-piece exports");
    assert!(
        authored_exports
            .iter()
            .all(|e| !e.run && e.parts.is_empty()),
        "individual piece exports must not merge via parts: {authored_exports:?}"
    );
    let iface = exp_authored
        .authored_interface
        .as_option()
        .expect("authored_interface");
    let outn_port = iface
        .ports
        .iter()
        .find(|p| p.name == "outn")
        .expect("outn port");
    assert_eq!(outn_port.sites.len(), 1);
    let Some(authored_access_leaf::Kind::Segments(segs)) = &outn_port.sites[0].leaves[0].kind
    else {
        panic!("expected Segments leaf");
    };
    assert_eq!(segs.segments.len(), 2);

    // 2. Defense-in-depth in expansion: mutating a valid `between_joins(c_out, vp, vb)`
    //    to reference `other := via(aux)` on a different same-net column sharing the track
    //    must be rejected by expansion, naming both `c_out` and `aux`.
    let two_cols_valid = format!(
        r#"layout(
    interface = interface(
        ports = [
            port("outn", between_joins(c_out, vp, vb)),
            {extra_port_decls}
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(g1, r1, r3),
                c_out := column("outn", layer = "m3"),
                aux := column("outn", layer = "m3", to = "bottom"),
                right_end(g1, r1, r3),
                {extra_port_cols}
            ],
            rows = [
                g1 := rail("vss"),
                r1 := row(
                    "M1",
                    below = [
                        t_top := track(
                            wire("outn", vp := via(c_out), other := via(aux), contacts(r1, "outn")),
                        ),
                    ],
                    sd = "up",
                ),
                r3 := row(
                    "MB",
                    below = [
                        t_bot := track(
                            wire("outn", vb := via(c_out), contacts(r3, "outn")),
                        ),
                    ],
                    sd = "up",
                ),
            ],
        ),
    ],
    statements = [
        left_of(vp, other),
    ],
)
"#
    );
    let errs_wrong_col = expanded_with(&two_cols_valid, |variant| {
        let other = variant
            .things
            .iter()
            .position(|t| t.label.as_deref() == Some("other"))
            .map(|i| stick_frontend::Id(i as u32))
            .expect("other");
        let iface = variant.interface.as_mut().expect("interface");
        let PortBody::Single(AccessExpr::BetweenJoins { first, .. }) = &mut iface.ports[0].body
        else {
            panic!("expected BetweenJoins");
        };
        **first = JoinEndpoint::Thing(other, first.range());
    })
    .expect_err("expansion must reject via belonging to another column");
    let msg = errs_wrong_col.join("\n");
    assert!(
        msg.contains("`c_out`") && msg.contains("`aux`") && msg.contains("`other`"),
        "{msg}"
    );

    // 3. Defense-in-depth in expansion: horizontal wire `between_joins(w_top, j_top, vp)`
    //    mutated to reference `vb` (via on `w_bot`) is rejected naming both `w_top` and `w_bot`.
    let horiz_valid = format!(
        r#"layout(
    interface = interface(
        ports = [
            port("outn", between_joins(w_top, j_top, vp)),
            {extra_port_decls}
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(g1, r1, r3),
                c_out := column("outn", layer = "m3"),
                right_end(g1, r1, r3),
                {extra_port_cols}
            ],
            rows = [
                g1 := rail("vss"),
                r1 := row(
                    "M1",
                    below = [
                        t_top := track(
                            w_top := wire("outn", vp := via(c_out), j_top := contacts(r1, "outn")),
                        ),
                    ],
                    sd = "up",
                ),
                r3 := row(
                    "MB",
                    below = [
                        t_bot := track(
                            w_bot := wire("outn", vb := via(c_out), contacts(r3, "outn")),
                        ),
                    ],
                    sd = "up",
                ),
            ],
        ),
    ],
    statements = [
        above(w_top, w_bot),
        above(vp, vb),
    ],
)
"#
    );
    let errs_wrong_wire_via = expanded_with(&horiz_valid, |variant| {
        let vb = variant
            .things
            .iter()
            .position(|t| t.label.as_deref() == Some("vb"))
            .map(|i| stick_frontend::Id(i as u32))
            .expect("vb");
        let iface = variant.interface.as_mut().expect("interface");
        let PortBody::Single(AccessExpr::BetweenJoins { last, .. }) = &mut iface.ports[0].body
        else {
            panic!("expected BetweenJoins");
        };
        **last = JoinEndpoint::Thing(vb, last.range());
    })
    .expect_err("expansion must reject via from another wire on the same column");
    let msg = errs_wrong_wire_via.join("\n");
    assert!(
        msg.contains("`w_top`") && msg.contains("`w_bot`") && msg.contains("`vb`"),
        "{msg}"
    );

    // 4. Vertical gate-to-gate strap `bridge` expands `line_at(midline(bridge), x = 0)`
    //    and `midline(bridge, c_out)` cleanly as vertical `BoundLine`s, and rejects `y = 0`.
    let vert_strap = r#"layout(
    interface = interface(
        ports = [
            port("bias", bridge),
            port("inn", p_inn),
            port("inp", p_inp),
            port("mid", p_mid),
            port("outn", c_out),
            port("outp", p_outp),
            port("vdd", p_vdd),
            port("vss", p_vss),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(g1, r1, r2),
                c_out := column("outn", layer = "m3", to = "top"),
                right_end(g1, r1, r2),
                p_inn := column("inn", layer = "m3", to = ["top", "bottom"]),
                p_inp := column("inp", layer = "m3", to = ["top", "bottom"]),
                p_mid := column("mid", layer = "m3", to = ["top", "bottom"]),
                p_outp := column("outp", layer = "m3", to = ["top", "bottom"]),
                p_vdd := column("vdd", layer = "m3", to = ["top", "bottom"]),
                p_vss := column("vss", layer = "m3", to = ["top", "bottom"]),
            ],
            rows = [
                g1 := rail("vss"),
                r1 := row(
                    "M0",
                    below = [t_top := track(wire("outn", c_out, contacts(r2, "outn")))],
                    sd = "up",
                ),
                r2 := row("MB", sd = "down"),
            ],
            straps = [
                bridge := strap("bias", gate(r1, "bias"), gate(r2, "bias")),
            ],
        ),
    ],
    statements = [
        line_at(midline(bridge), x = 0),
        line_at(midline(bridge, c_out), x = 0),
    ],
)
"#;
    let exp_strap = expanded(vert_strap).unwrap_or_else(|e| panic!("vertical strap failed: {e:?}"));
    assert_eq!(exp_strap.bound_lines.len(), 2);
    let strap_iface = exp_strap
        .authored_interface
        .as_option()
        .expect("authored_interface");
    assert_eq!(
        strap_iface.line_positions[0].axis.as_known(),
        Some(Axis::AXIS_VERTICAL)
    );
    assert_eq!(
        strap_iface.line_positions[1].axis.as_known(),
        Some(Axis::AXIS_VERTICAL)
    );
    let vert_strap_bad_y = vert_strap.replace(
        "line_at(midline(bridge), x = 0),",
        "line_at(midline(bridge), y = 0),",
    );
    let errs_y = expanded(&vert_strap_bad_y).expect_err("vertical strap with y=0 must fail");
    assert!(
        errs_y.join("\n").contains("vertical") && errs_y.join("\n").contains("`x`"),
        "{errs_y:?}"
    );

    // 5. Defense-in-depth in expansion: device-row `contact_set` in port access rejected.
    let errs_device_cs = expanded_with(&horiz_valid, |variant| {
        let r1 = variant
            .things
            .iter()
            .position(|t| t.label.as_deref() == Some("r1"))
            .map(|i| stick_frontend::Id(i as u32))
            .expect("r1");
        let iface = variant.interface.as_mut().expect("interface");
        iface.ports[0].body = PortBody::Single(AccessExpr::ContactSet(
            stick_frontend::variant::ContactSet {
                of: stick_frontend::variant::Of {
                    band: r1,
                    half: None,
                },
                net: "outn".into(),
                parts: Vec::new(),
                pins: None,
                range: iface.ports[0].range,
            },
        ));
    })
    .expect_err("expansion must reject device-row contact_set in port access");
    let msg = errs_device_cs.join("\n");
    assert!(
        msg.contains("`r1`") && msg.contains("placed block or private subcell site"),
        "{msg}"
    );
}

#[test]
fn designated_conductor_strip_sets_stick_midline_bound_line() {
    use buffa::{EnumValue, MessageField};
    use cell_rust_proto::ledare::Rect as ProtoRect;
    use lowering_rust_proto::ledare::lowering::{bound_line, line_term};
    use physical_interface_rust_proto::ledare::{Axis, CanonicalRegion, RegionSlab, YInterval};

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let diagram = r#"layout(
    interface = interface(
        ports = [
            port("bias", p_bias),
            port("inn", p_inn),
            port("inp", p_inp),
            port("mid", p_mid),
            port("outn", p_outn),
            port("outp", p_outp),
            port("vdd", p_vdd),
            port("vss", site("X3.vss")),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(plug_row),
                right_end(plug_row),
                p_bias := column("bias", layer = "m3", to = ["top", "bottom"]),
                p_inn := column("inn", layer = "m3", to = ["top", "bottom"]),
                p_inp := column("inp", layer = "m3", to = ["top", "bottom"]),
                p_mid := column("mid", layer = "m3", to = ["top", "bottom"]),
                p_outn := column("outn", layer = "m3", to = ["top", "bottom"]),
                p_outp := column("outp", layer = "m3", to = ["top", "bottom"]),
                p_vdd := column("vdd", layer = "m3", to = ["top", "bottom"]),
            ],
            rows = [
                plug_row := cells("X3"),
            ],
        ),
    ],
    statements = [
        line_at(midline(site("X3.vss")), x = 3955),
    ],
)
"#;
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
    let document = read(diagram, &schema).unwrap();
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let switches = switches(&document, &parameters, pdk);
    let variant = resolve(&document, &switches, &values, &facts).unwrap();
    let declarations = crate::declarations(&variant, "test.stk", diagram).unwrap();
    let mut rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .unwrap();

    // Mark X3.vss as a checked L-shaped site (x = 3915..4195, bbox centre 4055 nm)
    // whose vertical designated strip spans x = 3915..4000 (midline 3957.5 nm = 15830 quarter-nm).
    let l_region = CanonicalRegion {
        slabs: vec![
            RegionSlab {
                x0: 3915,
                x1: 4000,
                y_intervals: vec![YInterval {
                    y0: 200,
                    y1: 3805,
                    ..Default::default()
                }],
                ..Default::default()
            },
            RegionSlab {
                x0: 4000,
                x1: 4195,
                y_intervals: vec![YInterval {
                    y0: 200,
                    y1: 600,
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let x3_contact = rows
        .rows
        .iter_mut()
        .flat_map(|r| r.contacts.iter_mut())
        .find(|c| c.device == "X3" && c.terminal == "vss")
        .expect("X3.vss contact");
    x3_contact.checked_site = true;
    x3_contact.site_region = MessageField::some(l_region);
    x3_contact.site_orientation = EnumValue::from(Axis::AXIS_VERTICAL);
    x3_contact.site_designated_rect = MessageField::some(ProtoRect {
        x0: 3915,
        y0: 200,
        x1: 4000,
        y1: 3805,
        ..Default::default()
    });
    if let Some(s) = x3_contact.shape.as_option_mut() {
        s.rect = MessageField::some(ProtoRect {
            x0: 3915,
            y0: 200,
            x1: 4195,
            y1: 3805,
            ..Default::default()
        });
    }

    let exp = super::expand_freeing(&variant, &rows, &facts, &super::Free::Nothing)
        .map_err(messages)
        .expect("designated L-shaped child site midline expands");
    assert_eq!(exp.bound_lines.len(), 1);
    let Some(bound_line::Source::Single(term)) = &exp.bound_lines[0].source else {
        panic!("expected Single bound_line");
    };
    let Some(line_term::Kind::Placed(pl)) = &term.kind else {
        panic!("expected PlacedLine");
    };
    assert_eq!(
        pl.local_quarter_nm, 15830,
        "Stick expansion must bind exact designated strip midline 3957.5 nm (15830 quarter-nm), \
         not bbox centre 4055 nm (16220 quarter-nm)"
    );

    // Clearing `site_designated_rect` leaves an undesignated L-shaped bend, which must be rejected.
    let x3_contact = rows
        .rows
        .iter_mut()
        .flat_map(|r| r.contacts.iter_mut())
        .find(|c| c.device == "X3" && c.terminal == "vss")
        .expect("X3.vss contact");
    x3_contact.site_designated_rect = MessageField::none();
    let errs = super::expand_freeing(&variant, &rows, &facts, &super::Free::Nothing)
        .map_err(messages)
        .expect_err("undesignated nonrectangular bend must be rejected by Stick midline");
    assert!(errs.join("\n").contains("undirected or bent"), "{errs:?}");
}

#[test]
fn run_at_end_multi_piece_rail_matches_whole_run_export() {
    let diagram = r#"layout(
    interface = interface(
        ports = [
            port("vss", run_at_end(g1, "left")),
            port("bias", p_bias),
            port("inn", p_inn),
            port("inp", p_inp),
            port("mid", p_mid),
            port("outn", p_outn),
            port("outp", p_outp),
            port("vdd", p_vdd),
        ],
    ),
    frames = [
        frame(
            columns = [
                vss_col := column("vss", layer = "m3", to = ["top", "bottom"]),
                left_end(g1, r1),
                right_end(g1, r1),
                p_bias := column("bias", layer = "m3", to = ["top", "bottom"]),
                p_inn := column("inn", layer = "m3", to = ["top", "bottom"]),
                p_inp := column("inp", layer = "m3", to = ["top", "bottom"]),
                p_mid := column("mid", layer = "m3", to = ["top", "bottom"]),
                p_outn := column("outn", layer = "m3", to = ["top", "bottom"]),
                p_outp := column("outp", layer = "m3", to = ["top", "bottom"]),
                p_vdd := column("vdd", layer = "m3", to = ["top", "bottom"]),
            ],
            rows = [
                g1 := rail("vss", contacts(r1, "vss"), vss_col, to = ["left", "right"]),
                r1 := row("M0", sd = "up"),
            ],
        ),
    ],
)
"#;
    let exp = expanded(diagram).unwrap_or_else(|e| panic!("multi-piece run_at_end failed: {e:?}"));
    let graph = exp.graph.as_option().expect("graph");
    let vss_exp = graph
        .exports
        .iter()
        .find(|e| e.net == "vss")
        .expect("vss export");
    assert!(
        vss_exp.run,
        "multi-piece rail run_at_end must export the whole run (`run = true`)"
    );
    let iface = exp
        .authored_interface
        .as_option()
        .expect("authored_interface");
    let vss_port = iface
        .ports
        .iter()
        .find(|p| p.name == "vss")
        .expect("vss port");
    let leaf = &vss_port.sites[0].leaves[0];
    let Some(expansion_rust_proto::ledare::stick::authored_access_leaf::Kind::Segments(segs)) =
        &leaf.kind
    else {
        panic!("expected AuthoredSegments for run_at_end(rail)");
    };
    assert!(
        segs.expand_whole_run,
        "AuthoredSegments must set expand_whole_run = true to match the whole-run export"
    );
    assert_eq!(segs.segments, vec![vss_exp.segment.clone()]);
}

#[test]
fn between_joins_resolves_both_joins_sharing_a_via() {
    let make_diagram = |endpoint: &str, label_bot: bool| {
        let bot_join = if label_bot {
            r#"g_bot := gate(r2, "bias")"#
        } else {
            r#"gate(r2, "bias")"#
        };
        format!(
            r#"layout(
    interface = interface(
        ports = [
            port("bias", between_joins(w_bias, c_bias, {endpoint})),
            port("inn", p_inn),
            port("inp", p_inp),
            port("mid", p_mid),
            port("outn", p_outn),
            port("outp", p_outp),
            port("vdd", p_vdd),
            port("vss", p_vss),
        ],
    ),
    frames = [
        frame(
            columns = [
                c_bias := column("bias", layer = "m3", to = ["top", "bottom"]),
                left_end(g1, r1, r2),
                right_end(g1, r1, r2),
                p_inn := column("inn", layer = "m3", to = ["top", "bottom"]),
                p_inp := column("inp", layer = "m3", to = ["top", "bottom"]),
                p_mid := column("mid", layer = "m3", to = ["top", "bottom"]),
                p_outn := column("outn", layer = "m3", to = ["top", "bottom"]),
                p_outp := column("outp", layer = "m3", to = ["top", "bottom"]),
                p_vdd := column("vdd", layer = "m3", to = ["top", "bottom"]),
                p_vss := column("vss", layer = "m3", to = ["top", "bottom"]),
            ],
            rows = [
                g1 := rail("vss"),
                r1 := row("M0", sd = "up"),
                t_b := track(
                    w_bias := wire("bias", c_bias, gate(r1, "bias"), {bot_join}),
                ),
                r2 := row("MB", sd = "down"),
            ],
        ),
    ],
)
"#
        )
    };
    let segments_for = |ep: &str, label_bot: bool| -> Vec<String> {
        let exp = expanded(&make_diagram(ep, label_bot))
            .unwrap_or_else(|e| panic!("between_joins with endpoint `{ep}` failed: {e:?}"));
        let iface = exp
            .authored_interface
            .as_option()
            .expect("authored_interface");
        let port = iface
            .ports
            .iter()
            .find(|p| p.name == "bias")
            .expect("bias port");
        let Some(expansion_rust_proto::ledare::stick::authored_access_leaf::Kind::Segments(segs)) =
            &port.sites[0].leaves[0].kind
        else {
            panic!("expected AuthoredSegments");
        };
        segs.segments.clone()
    };

    let via_top = segments_for(r#"gate(r1, "bias")"#, false);
    let via_bot = segments_for(r#"gate(r2, "bias")"#, false);
    let via_bot_label = segments_for("g_bot", true);
    assert!(!via_top.is_empty());
    assert_eq!(
        via_bot, via_top,
        "lower shared-via gate must match upper gate stop"
    );
    assert_eq!(
        via_bot_label, via_top,
        "lower shared-via join label must match upper gate stop"
    );
}

#[test]
fn straight_diode_strap_preserves_orientation_and_midline_while_bent_is_rejected() {
    use physical_interface_rust_proto::ledare::Axis;

    // 1. Single-piece straight diode strap on M3 (`d = outn, g = outn`):
    //    preserves AXIS_VERTICAL in port access and supports `midline(...)` with `x = 0`,
    //    rejecting `y = 0`.
    let straight_diagram = r#"layout(
    interface = interface(
        ports = [
            port("outn", d_strap),
            port("bias", p_bias),
            port("inn", p_inn),
            port("inp", p_inp),
            port("mid", p_mid),
            port("outp", p_outp),
            port("vdd", p_vdd),
            port("vss", p_vss),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(vdd_r, load),
                right_end(vdd_r, load),
                p_bias := column("bias", layer = "m3", to = ["top", "bottom"]),
                p_inn := column("inn", layer = "m3", to = ["top", "bottom"]),
                p_inp := column("inp", layer = "m3", to = ["top", "bottom"]),
                p_mid := column("mid", layer = "m3", to = ["top", "bottom"]),
                p_outp := column("outp", layer = "m3", to = ["top", "bottom"]),
                p_vdd := column("vdd", layer = "m3", to = ["top", "bottom"]),
                p_vss := column("vss", layer = "m3", to = ["top", "bottom"]),
            ],
            rows = [
                vdd_r := rail("vdd", contacts(load, "vdd")),
                load := row("M3", sd = "up"),
            ],
            straps = [
                d_strap := strap("outn", contacts(load, "outn"), gate(load, "outn")),
            ],
        ),
    ],
    statements = [
        line_at(midline(d_strap), x = 0),
    ],
)
"#;
    let exp =
        expanded(straight_diagram).unwrap_or_else(|e| panic!("straight diode strap failed: {e:?}"));
    let iface = exp
        .authored_interface
        .as_option()
        .expect("authored_interface");
    let outn_port = iface
        .ports
        .iter()
        .find(|p| p.name == "outn")
        .expect("outn port");
    let Some(expansion_rust_proto::ledare::stick::authored_access_leaf::Kind::Segments(segs)) =
        &outn_port.sites[0].leaves[0].kind
    else {
        panic!("expected AuthoredSegments");
    };
    assert_eq!(segs.segments.len(), 1);
    assert_eq!(
        segs.straight_orientation.as_known(),
        Some(Axis::AXIS_VERTICAL),
        "single-piece diode strap must preserve vertical orientation"
    );
    assert_eq!(exp.bound_lines.len(), 1);
    assert_eq!(
        iface.line_positions[0].axis.as_known(),
        Some(Axis::AXIS_VERTICAL)
    );

    let wrong_axis = straight_diagram.replace(
        "line_at(midline(d_strap), x = 0),",
        "line_at(midline(d_strap), y = 0),",
    );
    let errs_y = expanded(&wrong_axis).expect_err("vertical diode strap with y = 0 must fail");
    let errs_y_text = errs_y.join("\n");
    assert!(
        (errs_y_text.contains("vertical") || errs_y_text.contains("AXIS_VERTICAL"))
            && errs_y_text.contains("`x`"),
        "{errs_y:?}"
    );

    // 2. Multi-piece bent diode strap (`M3 M4`, drain on M3 plus bus to M4 gate):
    //    keeps AXIS_UNSPECIFIED in port access and is rejected by `midline(...)`.
    let bent_access = straight_diagram
        .replace(
            r#"load := row("M3", sd = "up"),"#,
            r#"load := row("M3 M4", sd = "up"),"#,
        )
        .replace("line_at(midline(d_strap), x = 0),", "");
    let exp_bent =
        expanded(&bent_access).unwrap_or_else(|e| panic!("bent diode strap access failed: {e:?}"));
    let bent_iface = exp_bent
        .authored_interface
        .as_option()
        .expect("authored_interface");
    let bent_outn = bent_iface
        .ports
        .iter()
        .find(|p| p.name == "outn")
        .expect("outn port");
    let Some(expansion_rust_proto::ledare::stick::authored_access_leaf::Kind::Segments(bent_segs)) =
        &bent_outn.sites[0].leaves[0].kind
    else {
        panic!("expected AuthoredSegments");
    };
    assert!(
        bent_segs.segments.len() > 1,
        "expected multi-piece bent diode strap"
    );
    assert_eq!(
        bent_segs.straight_orientation.as_known(),
        Some(Axis::AXIS_UNSPECIFIED),
        "bent diode strap must remain undirected"
    );
    let bent_midline = straight_diagram.replace(
        r#"load := row("M3", sd = "up"),"#,
        r#"load := row("M3 M4", sd = "up"),"#,
    );
    let errs_bent = expanded(&bent_midline).expect_err("bent diode strap midline must be rejected");
    assert!(
        errs_bent.join("\n").contains("single straight conductor"),
        "{errs_bent:?}"
    );
}

#[test]
fn axis_mirror_y_uses_subcell_twice_axis_y_instead_of_arbitrary_landmark() {
    use buffa::EnumValue;
    use lowering_rust_proto::ledare::lowering::{bound_line, mirror_source};
    use physical_interface_rust_proto::ledare::Axis;
    use placed_rust_proto::ledare::rows::{PlacedInstance, PlacedLandmark};

    let diagram = r#"def stage_sub():
    return layout(
        frames = [
            frame(
                columns = [
                    left_end(c1, c2),
                    right_end(c1, c2),
                    vss_col := column("vss", to = ["top", "bottom"]),
                ],
                rows = [
                    c1 := capacitors("C1", contacts = "right"),
                    c2 := capacitors("C2", contacts = "right"),
                ],
                straps = [
                    s_outp := strap("outp", contacts(c1, "outp"), layer = "m5"),
                    s_outn := strap("outn", contacts(c2, "outn"), layer = "m5"),
                    strap("vss", contacts(c1, "vss"), vss_col, layer = "m5"),
                    strap("vss", contacts(c2, "vss"), vss_col, layer = "m5"),
                ],
                symmetry = [
                    mirror_y(nets = {"outn": "outp"}),
                ],
            ),
        ],
        interface = interface(
            ports = [
                port("vss", vss_col),
                port("outp", s_outp),
                port("outn", s_outn),
            ],
        ),
    )

layout(
    interface = interface(
        ports = [
            port("bias", p_bias),
            port("inn", p_inn),
            port("inp", p_inp),
            port("mid", p_mid),
            port("outn", p_outn),
            port("outp", p_outp),
            port("vdd", p_vdd),
            port("vss", p_vss),
        ],
        landmarks = {
            "stage_axis": axis(my),
        },
    ),
    frames = [
        left := frame(
            columns = [
                left_end(stage),
                right_end(stage),
            ],
            rows = [
                stage := cells(stage_sub()),
            ],
            symmetry = [
                my := mirror_y(axis = stage),
            ],
        ),
        side := frame(
            columns = [
                left_end(r1),
                right_end(r1),
                p_bias := column("bias", layer = "m3", to = ["top", "bottom"]),
                p_inn := column("inn", layer = "m3", to = ["top", "bottom"]),
                p_inp := column("inp", layer = "m3", to = ["top", "bottom"]),
                p_mid := column("mid", layer = "m3", to = ["top", "bottom"]),
                p_outn := column("outn", layer = "m3", to = ["top", "bottom"]),
                p_outp := column("outp", layer = "m3", to = ["top", "bottom"]),
                p_vdd := column("vdd", layer = "m3", to = ["top", "bottom"]),
                p_vss := column("vss", layer = "m3", to = ["top", "bottom"]),
            ],
            rows = [
                r1 := row("M0", sd = "up"),
            ],
        ),
    ],
    align = "bottom",
    statements = [
        least_gap(left, side, 6000),
        line_at(axis(my), y = 13050),
    ],
)
"#;
    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let mut package = Package::decode_from_slice(&runfile("FIXTURE_CIRCUIT")).unwrap();
    for module in &mut package.modules {
        if module.name == package.top
            && let Some(circuit_rust_proto::ledare::module::Body::Netlist(netlist)) =
                &mut module.body
        {
            netlist
                .devices
                .retain(|d| matches!(d.name.as_str(), "C1" | "C2" | "M0"));
            netlist.instances.clear();
            netlist.intents.clear();
        }
    }
    let circuit = package.encode_to_vec();
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
    let document = read(diagram, &schema).unwrap();
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let switches = switches(&document, &parameters, pdk);
    let variant = resolve(&document, &switches, &values, &facts).unwrap();

    // Synthesize placed rows with `stage` having `offset = 500`, `subcell_twice_axis_y = Some(27100)`
    // (placed y = 13550 nm -> local_quarter_nm = 2 * 27100 - 4 * 500 = 52200), PLUS an unrelated
    // horizontal landmark at a completely different height (`99999`) to prove it is ignored.
    let mut rows = Rows::default();
    rows.rows.push(placed_rust_proto::ledare::rows::Row {
        name: "stage".into(),
        frame: "left".into(),
        offset: 500,
        subcell_twice_axis_y: Some(27100),
        placed_instances: vec![PlacedInstance {
            instance: "stage_sub".into(),
            checked: true,
            landmarks: vec![PlacedLandmark {
                name: "unrelated_h".into(),
                axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
                coordinate_quarter_nm: 99999,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    });
    rows.rows.push(placed_rust_proto::ledare::rows::Row {
        name: "r1".into(),
        frame: "side".into(),
        offset: 0,
        ..Default::default()
    });
    for row_name in ["stage", "r1"] {
        rows.objects.push(placed_rust_proto::ledare::rows::Object {
            name: format!("row.{row_name}"),
            row: row_name.into(),
            role: EnumValue::from(Role::BOUND),
            rect: buffa::MessageField::some(cell_rust_proto::ledare::Rect {
                x0: 0,
                y0: 0,
                x1: 2000,
                y1: 2000,
                ..Default::default()
            }),
            ..Default::default()
        });
        rows.anchors.push(placed_rust_proto::ledare::rows::Anchor {
            name: format!("row.{row_name}"),
            row: row_name.into(),
            ..Default::default()
        });
    }

    let exp = super::expand_freeing(&variant, &rows, &facts, &super::Free::Nothing)
        .map_err(messages)
        .expect("mirror_y(axis = stage) must resolve via Row.subcell_twice_axis_y");
    assert_eq!(exp.bound_lines.len(), 1);
    let Some(bound_line::Source::Mirror(mirror)) = &exp.bound_lines[0].source else {
        panic!("expected Mirror bound_line");
    };
    assert_eq!(mirror.sources.len(), 1);
    let Some(mirror_source::Kind::Placed(pl)) = &mirror.sources[0].kind else {
        panic!("expected MirrorSource::Placed");
    };
    assert_eq!(pl.row, "stage");
    assert_eq!(pl.frame, "left");
    assert_eq!(
        pl.local_quarter_nm, 52200,
        "local_quarter_nm must come from subcell_twice_axis_y (2*27100 - 4*500), never unrelated_h"
    );

    // Clearing `subcell_twice_axis_y` while leaving `unrelated_h` landmark present must fail:
    // an arbitrary horizontal landmark must never supply `mirror_y(axis = stage)`.
    rows.rows[0].subcell_twice_axis_y = None;
    let errs = super::expand_freeing(&variant, &rows, &facts, &super::Free::Nothing)
        .map_err(messages)
        .expect_err("missing subcell_twice_axis_y must fail even when unrelated landmarks exist");
    assert!(
        errs.join("\n").contains("no checked axis source"),
        "{errs:?}"
    );
}

#[test]
fn stick_interface_rejects_duplicate_and_overlapping_union_operands() {
    let make_doc = |vdd_expr: &str, outn_expr: &str| {
        format!(
            r#"layout(
    interface = interface(
        ports = [
            port("bias", p_bias),
            port("inn", p_inn),
            port("inp", p_inp),
            port("mid", p_mid),
            port("outn", {outn_expr}),
            port("outp", p_outp),
            port("vdd", {vdd_expr}),
            port("vss", vss),
        ],
    ),
    frames = [
        frame(
            columns = [
                vdd_l := column("vdd"),
                left_end(vdd, loads, vss),
                outn_col := column("outn", to = "top"),
                right_end(vdd, loads, vss),
                p_bias := column("bias", to = ["top", "bottom"]),
                p_inn := column("inn", to = ["top", "bottom"]),
                p_inp := column("inp", to = ["top", "bottom"]),
                p_mid := column("mid", to = ["top", "bottom"]),
                p_outp := column("outp", to = ["top", "bottom"]),
            ],
            rows = [
                vdd := rail("vdd", vdd_l, to = ["left", "right"]),
                t1 := track(wire("outn", outn_col, contacts(loads, "outn"))),
                loads := row("M3", sd = "up"),
                vss := rail("vss"),
            ],
        ),
    ],
)
"#
        )
    };

    for (label, vdd_expr, outn_expr) in [
        ("repeated column", "vdd", "union(outn_col, outn_col)"),
        (
            "column plus edge_part",
            "vdd",
            "union(outn_col, edge_part(outn_col, \"top\"))",
        ),
        (
            "rail plus run_at_end",
            "union(vdd, run_at_end(vdd, \"left\"))",
            "outn_col",
        ),
        (
            "run_at_end plus edge_part on rail",
            "union(run_at_end(vdd, \"left\"), edge_part(vdd, \"left\"))",
            "outn_col",
        ),
    ] {
        let errs = expanded(&make_doc(vdd_expr, outn_expr))
            .expect_err(&format!("{label}: overlapping union must be rejected"));
        let joined = errs.join("\n");
        assert!(
            joined.contains("more than once") || joined.contains("overlaps earlier"),
            "{label}: unexpected diagnostic:\n{joined}"
        );
    }
}

#[test]
fn stick_align_lines_allows_midline_across_exact_gaps_and_rejects_free_gaps() {
    let make_doc = |gap_stmts: &str| {
        format!(
            r#"layout(
    frames = [
        frame(
            columns = [
                left_end(vdd, loads, vss),
                right_end(vdd, loads, vss),
            ],
            rows = [
                vdd := rail("vdd"),
                loads := row("M3", sd = "up"),
                vss := rail("vss"),
            ],
        ),
        frame(
            columns = [
                left_end(pair, s),
                right_end(pair, s),
            ],
            rows = [
                pair := row("M1", sd = "down"),
                s := rail("vss"),
            ],
        ),
    ],
    statements = [
        {gap_stmts}
        align_lines(midline(vdd, vss), midline(s)),
    ],
)
"#
        )
    };

    // Exact gaps between `vdd` and `vss` succeed through declarations, row placement, and expansion.
    expanded(&make_doc(
        "exact_gap(vdd, loads, 2000),\n        exact_gap(loads, vss, 2000),",
    ))
    .unwrap_or_else(|e| panic!("align_lines midline across exact_gaps must succeed: {e:?}"));

    // Free gaps (omitted or least_gap) are refused during row placement.
    for (label, gap_stmts) in [
        ("no gaps", ""),
        (
            "one least_gap",
            "exact_gap(vdd, loads, 2000),\n        least_gap(loads, vss, 2000),",
        ),
    ] {
        let errs = expanded(&make_doc(gap_stmts))
            .expect_err(&format!("{label}: free gap between midline rows must fail"));
        let joined = errs.join("\n");
        assert!(
            joined.contains("depends on a free gap"),
            "{label}: expected free-gap refusal, got:\n{joined}"
        );
    }
}

#[test]
fn between_joins_repeated_bracketed_endpoint_is_refused_and_distinct_bracketed_pair_succeeds() {
    let make_doc = |mid_expr: &str| {
        format!(
            r#"layout(
    interface = interface(
        ports = [
            port("bias", p_bias),
            port("inn", p_inn),
            port("inp", p_inp),
            port("mid", {mid_expr}),
            port("outn", p_outn),
            port("outp", p_outp),
            port("vdd", p_vdd),
            port("vss", ground),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(pair, tail, ground),
                right_end(pair, tail, ground),
                p_bias := column("bias", to = ["top", "bottom"]),
                p_inn := column("inn", to = ["top", "bottom"]),
                p_inp := column("inp", to = ["top", "bottom"]),
                p_outn := column("outn", to = ["top", "bottom"]),
                p_outp := column("outp", to = ["top", "bottom"]),
                p_vdd := column("vdd", to = ["top", "bottom"]),
            ],
            rows = [
                pair := row(
                    "M1 M2",
                    above = [t := track(w := wire("mid", [contacts(chain, "mid"), a, b]))],
                    sd = "up",
                ),
                tail := row("M0", sd = "up"),
                ground := rail("vss"),
            ],
        ),
        frame(
            columns = [
                left_end(chain, body),
                a := column("mid", to = "top"),
                b := column("mid", to = "top"),
                right_end(chain, body),
            ],
            rows = [
                chain := resistors("R1 R2", body := rail("vss"), tap = "down", turned = ["R1"]),
            ],
        ),
    ],
    align = "top",
)
"#
        )
    };
    let errs = expanded(&make_doc("between_joins(w, a, a)"))
        .expect_err("repeated bracketed endpoint `between_joins(w, a, a)` must fail");
    assert!(
        errs.iter().any(|m| m.contains("two distinct endpoints")),
        "expected distinct-endpoints diagnostic, got: {errs:?}"
    );
    for (label, expr) in [
        (
            "repeated contact_set",
            r#"between_joins(w, contact_set(chain, "mid"), contact_set(chain, "mid"))"#,
        ),
        (
            "contact_set and equivalent filtered contact_set",
            r#"between_joins(w, contact_set(chain, "mid", only = ["R1.b", "R2.a"]), contact_set(chain, "mid"))"#,
        ),
    ] {
        let cs_errs = expanded(&make_doc(expr))
            .expect_err(&format!("{label} must fail on bracketed contacts"));
        assert!(
            cs_errs.iter().any(|m| m.contains("two distinct endpoints")),
            "{label}: expected distinct-endpoints diagnostic, got: {cs_errs:?}"
        );
    }
    let ok = expanded(&make_doc("between_joins(w, a, b)"))
        .unwrap_or_else(|e| panic!("distinct bracketed columns must succeed: {e:?}"));
    let graph = ok.graph.as_option().expect("graph");
    assert!(
        graph
            .exports
            .iter()
            .any(|e| e.net == "mid" && e.segment == "w/chain.R1.b-chain.R2.a"),
        "expected bracketed piece export, got: {:?}",
        graph.exports
    );
}

#[test]
fn multi_piece_straight_vertical_strap_supports_subruns_vertical_axis_and_midline() {
    use expansion_rust_proto::ledare::stick::{authored_access_leaf, authored_line};
    use physical_interface_rust_proto::ledare::Axis;

    // Three stacked cell rows XS, XV, XW joined vertically by one straight m3 strap `bridge`.
    let make_doc = |vss_expr: &str, with_midline: bool| {
        let landmarks = if with_midline {
            "        landmarks = {\"bridge_x\": midline(bridge)},\n"
        } else {
            ""
        };
        format!(
            r#"layout(
    interface = interface(
        ports = [
            port("bias", p_bias),
            port("inn", p_inn),
            port("inp", p_inp),
            port("mid", p_mid),
            port("outn", p_outn),
            port("outp", p_outp),
            port("vdd", p_vdd),
            port("vss", {vss_expr}),
        ],
{landmarks}    ),
    frames = [
        frame(
            columns = [
                left_end(r_s, r_v, r_w),
                right_end(r_s, r_v, r_w),
                p_bias := column("bias", to = ["top", "bottom"]),
                p_inn := column("inn", to = ["top", "bottom"]),
                p_inp := column("inp", to = ["top", "bottom"]),
                p_mid := column("mid", to = ["top", "bottom"]),
                p_outn := column("outn", to = ["top", "bottom"]),
                p_outp := column("outp", to = ["top", "bottom"]),
                p_vdd := column("vdd", to = ["top", "bottom"]),
            ],
            rows = [
                r_s := cells("XS"),
                r_v := cells("XV"),
                r_w := cells("XW"),
            ],
            straps = [
                bridge := strap("vss", contacts(r_s, "vss"), contacts(r_v, "vss"), contacts(r_w, "vss"), layer = "m3"),
            ],
        ),
    ],
)
"#
        )
    };

    // 1. Whole straight multi-piece vertical strap keeps AXIS_VERTICAL and accepts `midline(bridge)`.
    let whole = expanded(&make_doc("bridge", true)).unwrap_or_else(|e| {
        panic!("whole multi-piece straight vertical strap must succeed: {e:?}")
    });
    let authored = whole.authored_interface.as_option().expect("authored");
    let vss_port = authored
        .ports
        .iter()
        .find(|p| p.name == "vss")
        .expect("vss port");
    let leaf = &vss_port.sites[0].leaves[0];
    let Some(authored_access_leaf::Kind::Segments(segs)) = &leaf.kind else {
        panic!("expected Segments leaf, got: {leaf:?}");
    };
    assert_eq!(segs.segments.len(), 2, "expected 2 chained vertical pieces");
    assert_eq!(
        segs.straight_orientation.as_known(),
        Some(Axis::AXIS_VERTICAL),
        "straight multi-piece vertical strap must keep AXIS_VERTICAL"
    );
    assert_eq!(authored.landmarks.len(), 1);
    assert_eq!(
        authored.landmarks[0]
            .line
            .as_option()
            .and_then(|l| l.axis.as_known()),
        Some(Axis::AXIS_VERTICAL),
        "midline(bridge) must resolve to AXIS_VERTICAL"
    );
    assert!(matches!(
        authored.landmarks[0]
            .line
            .as_option()
            .and_then(|l| l.kind.as_ref()),
        Some(authored_line::Kind::Single(_))
    ));
    let graph = whole.graph.as_option().expect("graph");
    let vss_exports: Vec<_> = graph.exports.iter().filter(|e| e.net == "vss").collect();
    assert_eq!(vss_exports.len(), 1);
    assert_eq!(vss_exports[0].parts.len(), 1);

    // 2. `between_joins(bridge, contact_set(r_s, "vss"), contact_set(r_w, "vss"))` selects
    //    both chained vertical pieces across the intermediate row `r_v`.
    let subrun = expanded(&make_doc(
        r#"between_joins(bridge, contact_set(r_s, "vss"), contact_set(r_w, "vss"))"#,
        false,
    ))
    .unwrap_or_else(|e| panic!("vertical strap multi-link between_joins must succeed: {e:?}"));
    let sub_authored = subrun.authored_interface.as_option().expect("authored");
    let sub_vss = sub_authored
        .ports
        .iter()
        .find(|p| p.name == "vss")
        .expect("vss port");
    let Some(authored_access_leaf::Kind::Segments(sub_segs)) = &sub_vss.sites[0].leaves[0].kind
    else {
        panic!("expected Segments leaf");
    };
    assert_eq!(sub_segs.segments.len(), 2);
    assert_eq!(
        sub_segs.straight_orientation.as_known(),
        Some(Axis::AXIS_VERTICAL)
    );
}

#[test]
fn authored_child_site_exports_participate_in_unpaired_symmetry_checks() {
    // Equivalent to `cells_passed_within.stk`, written with explicit `interface` child-site
    // exports instead of `pass_through`: `mirror_x` within [lone, other] must list the
    // unpaired child pins instead of failing with a fatal "mirror_x pairs no node" refusal.
    let doc = r#"layout(
    interface = interface(
        ports = [
            port("inp", site("X7.p")),
            port("inn", site("X7.q")),
            port("outp", site("X9.l")),
            port("outn", site("X9.r")),
            port("bias", site("XT.c")),
            port("mid", p_mid),
            port("vdd", p_vdd),
            port("vss", p_vss),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(lone, other, axis),
                right_end(lone, other, axis),
                p_mid := column("mid", to = ["top", "bottom"]),
                p_vdd := column("vdd", to = ["top", "bottom"]),
                p_vss := column("vss", to = ["top", "bottom"]),
            ],
            rows = [
                lone := cells("X7"),
                other := cells("X9"),
                axis := cells("XT"),
            ],
            symmetry = [
                mirror_x(nets = {"inp": "inn", "outp": "outn"}, within = [lone, other]),
            ],
        ),
    ],
)
"#;
    let out = expanded(doc).unwrap_or_else(|e| {
        panic!(
            "authored child-site exports must list unpaired pins, not refuse idle mirror_x: {e:?}"
        )
    });
    assert!(
        !out.unpaired.is_empty(),
        "expected unpaired child-site pins listed for mirror_x, got empty"
    );
    assert!(
        out.unpaired
            .iter()
            .any(|u| u.contact.contains("X7.") || u.contact.contains("X9.")),
        "expected unpaired pins from X7/X9, got: {:?}",
        out.unpaired
    );
}

#[test]
fn nonrectangular_sites_require_exact_region_reflection_under_symmetry() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect as ProtoRect;
    use physical_interface_rust_proto::ledare::{CanonicalRegion, RegionSlab, YInterval};

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let doc = r#"layout(
    interface = interface(
        ports = [
            port("bias", p_bias),
            port("inn", p_inn),
            port("inp", p_inp),
            port("mid", p_mid),
            port("outn", p_outn),
            port("outp", p_outp),
            port("vdd", p_vdd),
            port("vss", sites = {"top_vss": site("XS.s"), "bot_vss": site("XV.s")}),
        ],
        requires_from_parent = [
            connect("vss", all_sites = True),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(r_top, r_bot),
                right_end(r_top, r_bot),
                p_bias := column("bias", to = ["top", "bottom"]),
                p_inn := column("inn", to = ["top", "bottom"]),
                p_inp := column("inp", to = ["top", "bottom"]),
                p_mid := column("mid", to = ["top", "bottom"]),
                p_outn := column("outn", to = ["top", "bottom"]),
                p_outp := column("outp", to = ["top", "bottom"]),
                p_vdd := column("vdd", to = ["top", "bottom"]),
            ],
            rows = [
                r_top := cells("XS"),
                r_bot := cells("XV"),
            ],
            symmetry = [
                mirror_y(),
            ],
        ),
    ],
)
"#;
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
    let document = read(doc, &schema).unwrap();
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let switches = switches(&document, &parameters, pdk);
    let variant = resolve(&document, &switches, &values, &facts).unwrap();
    let declarations = crate::declarations(&variant, "test.stk", doc).unwrap();
    let base_rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .unwrap();

    let make_l = |y_base: i64, arm_at_top: bool| -> CanonicalRegion {
        let (arm_y0, arm_y1) = if arm_at_top {
            (y_base + 1200, y_base + 1600)
        } else {
            (y_base, y_base + 400)
        };
        CanonicalRegion {
            slabs: vec![
                RegionSlab {
                    x0: 1000,
                    x1: 1200,
                    y_intervals: vec![YInterval {
                        y0: y_base,
                        y1: y_base + 1600,
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                RegionSlab {
                    x0: 1200,
                    x1: 1600,
                    y_intervals: vec![YInterval {
                        y0: arm_y0,
                        y1: arm_y1,
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    };
    let set_l_site = |rows: &mut Rows, device: &str, y_base: i64, arm_at_top: bool| {
        let c = rows
            .rows
            .iter_mut()
            .flat_map(|r| r.contacts.iter_mut())
            .find(|c| c.device == device && c.terminal == "s")
            .unwrap_or_else(|| panic!("missing {device}.s"));
        c.checked_site = true;
        c.site_region = MessageField::some(make_l(y_base, arm_at_top));
        if let Some(s) = c.shape.as_option_mut() {
            s.rect = MessageField::some(ProtoRect {
                x0: 1000,
                y0: y_base,
                x1: 1600,
                y1: y_base + 1600,
                ..Default::default()
            });
        }
    };

    // 1. Two upright L-shapes (both horizontal arms at the bottom) are NOT vertical mirror images:
    //    `mirror_y` must not pair them and must list both as unpaired at their `site(...)` spans.
    let mut upright_rows = base_rows.clone();
    set_l_site(&mut upright_rows, "XS", 4000, false);
    set_l_site(&mut upright_rows, "XV", 1000, false);
    let exp_upright = super::expand_freeing(&variant, &upright_rows, &facts, &super::Free::Nothing)
        .map_err(messages)
        .expect("upright L expansion succeeds and lists unpaired pins");
    let has_s_pair = |exp: &expansion_rust_proto::ledare::stick::Expanded| {
        exp.cell_pin_pairs.iter().any(|cp| {
            cp.pins.iter().any(|pair| {
                (pair.first.contains("XS.s") && pair.second.contains("XV.s"))
                    || (pair.first.contains("XV.s") && pair.second.contains("XS.s"))
            })
        })
    };
    assert!(
        !has_s_pair(&exp_upright),
        "upright L-shapes must not pair under mirror_y: {:?}",
        exp_upright.cell_pin_pairs
    );
    assert_eq!(
        exp_upright.unpaired.len(),
        2,
        "both upright L-shapes must be reported unpaired: {:?}",
        exp_upright.unpaired
    );
    let xs_span_start = doc.find(r#"site("XS.s")"#).expect("XS span") as u32;
    let xv_span_start = doc.find(r#"site("XV.s")"#).expect("XV span") as u32;
    for u in &exp_upright.unpaired {
        if u.contact.contains("XS") {
            assert_eq!(
                u.start, xs_span_start,
                "XS unpaired span must point to site(\"XS.s\")"
            );
        } else {
            assert_eq!(
                u.start, xv_span_start,
                "XV unpaired span must point to site(\"XV.s\")"
            );
        }
    }

    // 2. Flipping the top L-shape vertically (arm at top, bottom L arm at bottom) makes them
    //    exact mirror_y reflections: they pair cleanly with zero unpaired pins.
    let mut mirrored_rows = base_rows;
    set_l_site(&mut mirrored_rows, "XS", 4000, true);
    set_l_site(&mut mirrored_rows, "XV", 1000, false);
    let exp_mirrored =
        super::expand_freeing(&variant, &mirrored_rows, &facts, &super::Free::Nothing)
            .map_err(messages)
            .expect("mirrored L expansion succeeds");
    assert!(
        has_s_pair(&exp_mirrored),
        "mirrored L-shapes must pair under mirror_y: {:?}",
        exp_mirrored.cell_pin_pairs
    );
    assert!(
        exp_mirrored.unpaired.is_empty(),
        "mirrored L-shapes must have zero unpaired pins: {:?}",
        exp_mirrored.unpaired
    );
}

#[test]
fn authored_stacked_unpaired_sites_point_to_their_own_site_expressions() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect as ProtoRect;

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let doc = r#"layout(
    interface = interface(
        ports = [
            port("bias", p_bias),
            port("inn", p_inn),
            port("inp", p_inp),
            port("mid", p_mid),
            port("outn", p_outn),
            port("outp", p_outp),
            port("vdd", p_vdd),
            port(
                "vss",
                sites = {
                    "xs_n": site("XS.s", "north"),
                    "xs_s": site("XS.s", "south"),
                    "xv_n": site("XV.s", "north"),
                    "xv_s": site("XV.s", "south"),
                },
            ),
        ],
        requires_from_parent = [
            connect("vss", all_sites = True),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(r_top, r_bot),
                right_end(r_top, r_bot),
                p_bias := column("bias", to = ["top", "bottom"]),
                p_inn := column("inn", to = ["top", "bottom"]),
                p_inp := column("inp", to = ["top", "bottom"]),
                p_mid := column("mid", to = ["top", "bottom"]),
                p_outn := column("outn", to = ["top", "bottom"]),
                p_outp := column("outp", to = ["top", "bottom"]),
                p_vdd := column("vdd", to = ["top", "bottom"]),
            ],
            rows = [
                r_top := cells("XS"),
                r_bot := cells("XV"),
            ],
            symmetry = [
                mirror_y(),
            ],
        ),
    ],
)
"#;
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
    let document = read(doc, &schema).unwrap();
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let switches = switches(&document, &parameters, pdk);
    let variant = resolve(&document, &switches, &values, &facts).unwrap();
    let declarations = crate::declarations(&variant, "test.stk", doc).unwrap();
    let mut rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .unwrap();

    // Give both XS and XV two vertically stacked vss sites ("north" and "south") sharing x = 1000..1200.
    for (row_name, device, y_base) in [("r_top", "XS", 4000i64), ("r_bot", "XV", 1000i64)] {
        let row = rows
            .rows
            .iter_mut()
            .find(|r| r.name == row_name)
            .expect("row");
        let base = row
            .contacts
            .iter()
            .find(|c| c.device == device && c.terminal == "s")
            .expect("s contact")
            .clone();
        row.contacts
            .retain(|c| !(c.device == device && c.terminal == "s"));
        for (site_key, dy) in [("north", 800i64), ("south", 0i64)] {
            let mut c = base.clone();
            c.name = format!("{row_name}.{device}.s.{site_key}");
            c.site_key = site_key.into();
            c.checked_site = true;
            c.site_region =
                MessageField::some(physical_interface_rust_proto::ledare::CanonicalRegion {
                    slabs: vec![physical_interface_rust_proto::ledare::RegionSlab {
                        x0: 1000,
                        x1: 1200,
                        y_intervals: vec![physical_interface_rust_proto::ledare::YInterval {
                            y0: y_base + dy,
                            y1: y_base + dy + 400,
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                });
            if let Some(s) = c.shape.as_option_mut() {
                s.rect = MessageField::some(ProtoRect {
                    x0: 1000,
                    y0: y_base + dy,
                    x1: 1200,
                    y1: y_base + dy + 400,
                    ..Default::default()
                });
            }
            row.contacts.push(c);
        }
    }

    let exp = super::expand_freeing(&variant, &rows, &facts, &super::Free::Nothing)
        .map_err(messages)
        .expect("stacked two-site mirror_y expands and lists four unpaired sites");
    let mirror_pos = doc.find("mirror_y()").expect("mirror_y span") as u32;
    assert_eq!(
        exp.unpaired.len(),
        4,
        "expected 4 unpaired sites: {:?}",
        exp.unpaired
    );
    for (contact_suffix, snippet) in [
        ("XS.s.north", r#"site("XS.s", "north")"#),
        ("XS.s.south", r#"site("XS.s", "south")"#),
        ("XV.s.north", r#"site("XV.s", "north")"#),
        ("XV.s.south", r#"site("XV.s", "south")"#),
    ] {
        let u = exp
            .unpaired
            .iter()
            .find(|u| u.contact.ends_with(contact_suffix))
            .unwrap_or_else(|| {
                panic!(
                    "missing unpaired entry for {contact_suffix}: {:?}",
                    exp.unpaired
                )
            });
        let want_start = doc.find(snippet).expect("snippet") as u32;
        let want_end = want_start + snippet.len() as u32;
        assert_ne!(
            u.start, mirror_pos,
            "{contact_suffix} must not point to mirror_y()"
        );
        assert_eq!(
            (u.start, u.end),
            (want_start, want_end),
            "{contact_suffix} must point to its own `{snippet}` expression"
        );
    }
}

#[test]
fn shield_grounding_respects_inner_outer_part_selection_after_placement() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect as ProtoRect;

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let make_doc = |vss_export: &str| {
        format!(
            r#"layout(
    interface = interface(
        ports = [
            port("bias", p_bias),
            port("inn", p_inn),
            port("inp", p_inp),
            port("mid", p_mid),
            port("outn", p_outn),
            port("outp", p_outp),
            port("vdd", p_vdd),
            port("vss", {vss_export}),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(supply),
                sh_l := column("vss", layer = "m3", to = ["top", "bottom"]),
                p_bias := column("bias", layer = "m3", to = ["top", "bottom"]),
                sh_r := column("vss", layer = "m3", to = ["top", "bottom"]),
                right_end(supply),
                p_inn := column("inn", layer = "m3", to = ["top", "bottom"]),
                p_inp := column("inp", layer = "m3", to = ["top", "bottom"]),
                p_mid := column("mid", layer = "m3", to = ["top", "bottom"]),
                p_outn := column("outn", layer = "m3", to = ["top", "bottom"]),
                p_outp := column("outp", layer = "m3", to = ["top", "bottom"]),
                p_vdd := column("vdd", layer = "m3", to = ["top", "bottom"]),
            ],
            rows = [
                t_gnd := track(
                    wire(
                        "vss",
                        sh_l,
                        contacts(left(supply), "vss", only_sites = ["left"]),
                        sh_r,
                        layer = "m4",
                    ),
                ),
                supply := cells("XS | XU", mirrored = ["XU"]),
            ],
        ),
    ],
    statements = [
        shield("bias", by = "vss"),
    ],
)
"#
        )
    };
    let run_case =
        |vss_export: &str| -> Result<expansion_rust_proto::ledare::stick::Expanded, Vec<String>> {
            let doc = make_doc(vss_export);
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
            let variant = resolve(&document, &switches, &values, &facts).map_err(messages)?;
            let declarations = crate::declarations(&variant, "test.stk", &doc).map_err(messages)?;
            let mut rows = stick_expansion_testing::placed(
                declarations,
                &Package::decode_from_slice(&circuit).unwrap(),
                &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
                &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
            )
            .unwrap();

            // Give XS (in left half, axis at x = 0) two vss sites:
            // "left" at x = -2200..-2000 (outer) and "right" at x = -400..-200 (inner).
            let row = rows
                .rows
                .iter_mut()
                .find(|r| r.name == "supply")
                .expect("supply row");
            let base = row
                .contacts
                .iter()
                .find(|c| c.device == "XS" && c.terminal == "s")
                .expect("XS.s contact")
                .clone();
            row.contacts
                .retain(|c| !(c.device == "XS" && c.terminal == "s"));
            for (site_key, x0, x1) in [("left", -2200i64, -2000i64), ("right", -400i64, -200i64)] {
                let mut c = base.clone();
                c.name = format!("supply.XS.s.{site_key}");
                c.site_key = site_key.into();
                c.checked_site = true;
                c.site_region =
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
            super::expand_freeing(&variant, &rows, &facts, &super::Free::Nothing).map_err(messages)
        };

    // `inner(contact_set(left(supply), "vss"))` selects `XS.s.right`, while shields wire
    // exclusively to `only_sites = ["left"]` (`XS.s.left`) -> must fail with ungrounded shields.
    let errs = run_case(r#"inner(contact_set(left(supply), "vss"))"#)
        .expect_err("inner() selecting right site must not ground shields wired only to left site");
    assert!(
        errs.iter()
            .any(|m| m.contains("joins no rail") && m.contains("sh_l")),
        "expected sh_l ungrounded diagnostic, got: {errs:?}"
    );
    assert!(
        errs.iter()
            .any(|m| m.contains("joins no rail") && m.contains("sh_r")),
        "expected sh_r ungrounded diagnostic, got: {errs:?}"
    );

    // `outer(contact_set(left(supply), "vss"))` selects `XS.s.left`, matching the shield wire -> succeeds.
    run_case(r#"outer(contact_set(left(supply), "vss"))"#)
        .unwrap_or_else(|e| panic!("outer() selecting left site must ground shields: {e:?}"));
}

#[test]
fn explicitly_exported_optional_sites_participate_in_symmetry_pairing_and_unpaired() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect as ProtoRect;
    use physical_interface_rust_proto::ledare::{CanonicalRegion, RegionSlab, YInterval};

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let make_doc = |vss_port: &str, connect_clause: &str| {
        format!(
            r#"layout(
    interface = interface(
        ports = [
            port("bias", p_bias),
            port("inn", p_inn),
            port("inp", p_inp),
            port("mid", p_mid),
            port("outn", p_outn),
            port("outp", p_outp),
            port("vdd", p_vdd),
            {vss_port}
        ],
        {connect_clause}
    ),
    frames = [
        frame(
            columns = [
                left_end(r_top, r_bot),
                right_end(r_top, r_bot),
                p_bias := column("bias", to = ["top", "bottom"]),
                p_inn := column("inn", to = ["top", "bottom"]),
                p_inp := column("inp", to = ["top", "bottom"]),
                p_mid := column("mid", to = ["top", "bottom"]),
                p_outn := column("outn", to = ["top", "bottom"]),
                p_outp := column("outp", to = ["top", "bottom"]),
                p_vdd := column("vdd", to = ["top", "bottom"]),
            ],
            rows = [
                r_top := cells("XS"),
                r_bot := cells("XV"),
            ],
            symmetry = [
                mirror_y(),
            ],
        ),
    ],
)
"#
        )
    };
    let run_case = |doc: &str| {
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
        let document = read(doc, &schema).unwrap();
        let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
        let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
        let switches = switches(&document, &parameters, pdk);
        let variant = resolve(&document, &switches, &values, &facts).unwrap();
        let declarations = crate::declarations(&variant, "test.stk", doc).unwrap();
        let mut rows = stick_expansion_testing::placed(
            declarations,
            &Package::decode_from_slice(&circuit).unwrap(),
            &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
            &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
        )
        .unwrap();

        // Give both XS and XV a default `left` site (x = 100..300) AND an optional
        // `bus` site (x = 600..1400) whose vertical positions reflect under mirror_y.
        for (row_name, device, y_base) in [("r_top", "XS", 4000i64), ("r_bot", "XV", 1000i64)] {
            let row = rows
                .rows
                .iter_mut()
                .find(|r| r.name == row_name)
                .expect("row");
            let base = row
                .contacts
                .iter()
                .find(|c| c.device == device && c.terminal == "s")
                .expect("s contact")
                .clone();
            row.contacts
                .retain(|c| !(c.device == device && c.terminal == "s"));
            for (site_key, x0, x1, optional) in [
                ("left", 100i64, 300i64, false),
                ("bus", 600i64, 1400i64, true),
            ] {
                let mut c = base.clone();
                c.name = format!("{row_name}.{device}.s.{site_key}");
                c.site_key = site_key.into();
                c.checked_site = true;
                c.optional_site = optional;
                c.site_region = MessageField::some(CanonicalRegion {
                    slabs: vec![RegionSlab {
                        x0,
                        x1,
                        y_intervals: vec![YInterval {
                            y0: y_base,
                            y1: y_base + 400,
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                });
                if let Some(s) = c.shape.as_option_mut() {
                    s.rect = MessageField::some(ProtoRect {
                        x0,
                        y0: y_base,
                        x1,
                        y1: y_base + 400,
                        ..Default::default()
                    });
                }
                row.contacts.push(c);
            }
        }
        super::expand_freeing(&variant, &rows, &facts, &super::Free::Nothing)
            .map_err(messages)
            .expect("expansion succeeds")
    };

    // 1. Exporting BOTH optional `bus` sites pairs them in `cell_pin_pairs` with zero unpaired.
    let both_doc = make_doc(
        r#"port("vss", sites = {"top_bus": site("XS.s", "bus"), "bot_bus": site("XV.s", "bus")}),"#,
        r#"requires_from_parent = [connect("vss", all_sites = True)],"#,
    );
    let exp_both = run_case(&both_doc);
    assert!(
        exp_both.cell_pin_pairs.iter().any(|cp| {
            cp.pins.iter().any(|p| {
                (p.first == "r_top.XS.s.bus" && p.second == "r_bot.XV.s.bus")
                    || (p.first == "r_bot.XV.s.bus" && p.second == "r_top.XS.s.bus")
            })
        }),
        "explicitly exported optional `bus` sites must appear in cell_pin_pairs: {:?}",
        exp_both.cell_pin_pairs
    );
    assert!(
        exp_both.unpaired.is_empty(),
        "mirrored optional `bus` sites must have zero unpaired: {:?}",
        exp_both.unpaired
    );

    // 2. Exporting ONLY `XS.s.bus` (without exporting or wiring `XV.s.bus`) must report
    //    `r_top.XS.s.bus` as unpaired rather than suppressing it via unused optional `XV.s.bus`.
    let one_doc = make_doc(r#"port("vss", site("XS.s", "bus")),"#, "");
    let exp_one = run_case(&one_doc);
    assert!(
        exp_one
            .unpaired
            .iter()
            .any(|u| u.contact == "r_top.XS.s.bus"),
        "sole exported optional `bus` site must be reported unpaired: {:?}",
        exp_one.unpaired
    );
}

#[test]
fn stacked_contact_set_part_exports_report_each_parts_own_span() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect as ProtoRect;

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let doc = r#"layout(
    interface = interface(
        ports = [
            port("bias", p_bias),
            port("inn", p_inn),
            port("inp", p_inp),
            port("mid", p_mid),
            port("outn", p_outn),
            port("outp", p_outp),
            port("vdd", p_vdd),
            port(
                "vss",
                sites = {
                    "top_in": inner(contact_set(left(r_top), "vss")),
                    "top_out": outer(contact_set(left(r_top), "vss")),
                    "bot_in": inner(contact_set(left(r_bot), "vss")),
                    "bot_out": outer(contact_set(left(r_bot), "vss")),
                },
            ),
        ],
        requires_from_parent = [
            connect("vss", all_sites = True),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(r_top, r_bot),
                right_end(r_top, r_bot),
                p_bias := column("bias", to = ["top", "bottom"]),
                p_inn := column("inn", to = ["top", "bottom"]),
                p_inp := column("inp", to = ["top", "bottom"]),
                p_mid := column("mid", to = ["top", "bottom"]),
                p_outn := column("outn", to = ["top", "bottom"]),
                p_outp := column("outp", to = ["top", "bottom"]),
                p_vdd := column("vdd", to = ["top", "bottom"]),
            ],
            rows = [
                r_top := cells("XS | XU", mirrored = ["XU"]),
                r_bot := cells("XV | XW", mirrored = ["XW"]),
            ],
            symmetry = [
                mirror_y(),
            ],
        ),
    ],
)
"#;
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
    let document = read(doc, &schema).unwrap();
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let switches = switches(&document, &parameters, pdk);
    let variant = resolve(&document, &switches, &values, &facts).unwrap();
    let declarations = crate::declarations(&variant, "test.stk", doc).unwrap();
    let mut rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .unwrap();

    // Give left-half XS (in r_top) and XV (in r_bot) two vertically stacked vss contacts
    // sharing the exact same x interval (-1200..-1000) so `outer` selects contact 0 (first)
    // and `inner` selects contact 1 (second, nearest axis x = 0).
    for (row_name, device, y_base) in [("r_top", "XS", 4000i64), ("r_bot", "XV", 1000i64)] {
        let row = rows
            .rows
            .iter_mut()
            .find(|r| r.name == row_name)
            .expect("row");
        let base = row
            .contacts
            .iter()
            .find(|c| c.device == device && c.terminal == "s")
            .expect("s contact")
            .clone();
        row.contacts
            .retain(|c| !(c.device == device && c.terminal == "s"));
        for (idx, dy) in [(0usize, 0i64), (1usize, 800i64)] {
            let mut c = base.clone();
            c.name = format!("{row_name}.{device}.s.{idx}");
            if let Some(s) = c.shape.as_option_mut() {
                s.rect = MessageField::some(ProtoRect {
                    x0: -1200,
                    y0: y_base + dy,
                    x1: -1000,
                    y1: y_base + dy + 400,
                    ..Default::default()
                });
            }
            row.contacts.push(c);
        }
    }

    let exp = super::expand_freeing(&variant, &rows, &facts, &super::Free::Nothing)
        .map_err(messages)
        .expect("stacked contact_set parts expand and report unpaired pins");
    for (contact_name, snippet) in [
        ("r_top.XS.s.0", r#"outer(contact_set(left(r_top), "vss"))"#),
        ("r_top.XS.s.1", r#"inner(contact_set(left(r_top), "vss"))"#),
        ("r_bot.XV.s.0", r#"outer(contact_set(left(r_bot), "vss"))"#),
        ("r_bot.XV.s.1", r#"inner(contact_set(left(r_bot), "vss"))"#),
    ] {
        let u = exp
            .unpaired
            .iter()
            .find(|u| u.contact == contact_name)
            .unwrap_or_else(|| {
                panic!(
                    "missing unpaired entry for {contact_name}: {:?}",
                    exp.unpaired
                )
            });
        let want_start = doc.find(snippet).expect("snippet") as u32;
        let want_end = want_start + snippet.len() as u32;
        assert_eq!(
            (u.start, u.end),
            (want_start, want_end),
            "{contact_name} must point to `{snippet}`, not another part"
        );
    }
}

#[test]
fn half_turn_about_honors_keyed_and_site_filters() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect as ProtoRect;
    use physical_interface_rust_proto::ledare::{CanonicalRegion, RegionSlab, YInterval};

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let run_case = |straps: &str, sym: &str| {
        let doc = format!(
            r#"layout(
    frames = [
        frame(
            columns = [
                left_end(pair),
                right_end(pair),
            ],
            rows = [
                pair := cells("XS | XU", mirrored = ["XU"]),
            ],
            straps = [
                {straps}
            ],
            symmetry = [
                {sym}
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
        let variant = resolve(&document, &switches, &values, &facts).map_err(messages)?;
        let declarations = crate::declarations(&variant, "test.stk", &doc).map_err(messages)?;
        let mut rows = stick_expansion_testing::placed(
            declarations,
            &Package::decode_from_slice(&circuit).unwrap(),
            &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
            &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
        )
        .unwrap();

        // Give XS (left half) and XU (right half, mirrored about x = 0) two default
        // checked sites ("left", "right") and one optional site ("bus") on port `s`.
        let row = rows
            .rows
            .iter_mut()
            .find(|r| r.name == "pair")
            .expect("pair row");
        for (device, specs) in [
            (
                "XS",
                [
                    ("left", -2200i64, -2000i64, false),
                    ("right", -600i64, -400i64, false),
                    ("bus", -1400i64, -1000i64, true),
                ],
            ),
            (
                "XU",
                [
                    ("right", 400i64, 600i64, false),
                    ("left", 2000i64, 2200i64, false),
                    ("bus", 1000i64, 1400i64, true),
                ],
            ),
        ] {
            let base = row
                .contacts
                .iter()
                .find(|c| c.device == device && c.terminal == "s")
                .expect("s contact")
                .clone();
            row.contacts
                .retain(|c| !(c.device == device && c.terminal == "s"));
            for (site_key, x0, x1, optional) in specs {
                let mut c = base.clone();
                c.name = format!("pair.{device}.s.{site_key}");
                c.site_key = site_key.into();
                c.checked_site = true;
                c.optional_site = optional;
                c.site_region = MessageField::some(CanonicalRegion {
                    slabs: vec![RegionSlab {
                        x0,
                        x1,
                        y_intervals: vec![YInterval {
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
        super::expand_freeing(&variant, &rows, &facts, &super::Free::Nothing).map_err(messages)
    };

    // 1. Keyed `without = [site("XS.s", "left")]` excludes `XS.s.left` so `about`
    //    picks `XS.s.right` paired with `XU.s.right` (the inner mirrored pair).
    let exp = run_case(
        r#"strap("vss", contacts(pair, "vss"), layer = "m4"),"#,
        r#"half_turn(
            about = [
                contact_set(left(pair), "vss", without = [site("XS.s", "left")]),
                contact_set(right(pair), "vss", without = [site("XU.s", "left")]),
            ],
        ),"#,
    )
    .unwrap_or_else(|e| panic!("keyed `without` in half_turn(about=...) should succeed: {e:?}"));
    let about = exp
        .graph
        .as_option()
        .expect("graph")
        .correspondences
        .iter()
        .find_map(|c| c.about.as_option())
        .expect("half_turn correspondence about");
    assert_eq!(about.first, "pair.XS.s.right");
    assert_eq!(about.second, "pair.XU.s.right");

    // 2. Unknown site key in `half_turn(about=...)` is refused.
    let errs = run_case(
        r#"strap("vss", contacts(pair, "vss"), layer = "m4"),"#,
        r#"half_turn(
            about = [
                contact_set(left(pair), "vss", without = [site("XS.s", "bogus")]),
                contact_set(right(pair), "vss", without = [site("XU.s", "left")]),
            ],
        ),"#,
    )
    .expect_err("unknown site key in half_turn(about=...) must fail");
    assert!(
        errs.iter().any(|m| m.contains("bogus")),
        "expected unknown-site diagnostic mentioning `bogus`, got: {errs:?}"
    );

    // 3. `only_sites = ["bus"]` in `half_turn(about=...)` selects the optional site.
    let exp_opt = run_case(
        r#"strap("vss", contacts(pair, "vss", only_sites = ["bus"]), layer = "m4"),"#,
        r#"half_turn(
            about = [
                contact_set(left(pair), "vss", only_sites = ["bus"]),
                contact_set(right(pair), "vss", only_sites = ["bus"]),
            ],
        ),"#,
    )
    .unwrap_or_else(|e| panic!("only_sites in half_turn(about=...) should succeed: {e:?}"));
    let about_opt = exp_opt
        .graph
        .as_option()
        .expect("graph")
        .correspondences
        .iter()
        .find_map(|c| c.about.as_option())
        .expect("optional site half_turn about");
    assert_eq!(about_opt.first, "pair.XS.s.bus");
    assert_eq!(about_opt.second, "pair.XU.s.bus");
}

#[test]
fn whole_row_optional_site_strap_pairs_and_establishes_centre() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect as ProtoRect;
    use physical_interface_rust_proto::ledare::{CanonicalRegion, RegionSlab, YInterval};

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let doc = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(pair),
                right_end(pair),
            ],
            rows = [
                pair := cells("XS | XU", mirrored = ["XU"]),
            ],
            straps = [
                strap("vss", contacts(pair, "vss", only_sites = ["bus"]), layer = "m4"),
            ],
            symmetry = [
                mirror_x(),
            ],
        ),
    ],
)
"#;
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
    let document = read(doc, &schema).unwrap();
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let switches = switches(&document, &parameters, pdk);
    let variant = resolve(&document, &switches, &values, &facts).unwrap();
    let declarations = crate::declarations(&variant, "test.stk", doc).unwrap();
    let mut rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .unwrap();

    // Give XS and XU an unjoined default site ("left") and a symmetric optional site
    // ("bus"). Because only the optional site is joined, it must both appear in the
    // mirror_x correspondence / cell_pin_pairs and establish the automatic centre.
    let row = rows
        .rows
        .iter_mut()
        .find(|r| r.name == "pair")
        .expect("pair row");
    for (device, default_x, opt_x) in [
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
        for (site_key, (x0, x1), optional) in [("left", default_x, false), ("bus", opt_x, true)] {
            let mut c = base.clone();
            c.name = format!("pair.{device}.s.{site_key}");
            c.site_key = site_key.into();
            c.checked_site = true;
            c.optional_site = optional;
            c.site_region = MessageField::some(CanonicalRegion {
                slabs: vec![RegionSlab {
                    x0,
                    x1,
                    y_intervals: vec![YInterval {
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

    let exp = super::expand_freeing(&variant, &rows, &facts, &super::Free::Nothing)
        .map_err(messages)
        .expect("whole-row optional-site strap must pair under mirror_x and find centre");
    let corr = exp
        .graph
        .as_option()
        .expect("graph")
        .correspondences
        .first()
        .expect("mirror_x correspondence");
    let about = corr
        .about
        .as_option()
        .expect("automatic centre from optional sites");
    assert_eq!(about.first, "pair.XS.s.bus");
    assert_eq!(about.second, "pair.XU.s.bus");
    assert!(
        !corr.pairs.is_empty(),
        "mirror_x correspondence must pair the optional-site vias"
    );
    assert!(
        exp.cell_pin_pairs.iter().any(|cp| {
            cp.pins.iter().any(|p| {
                (p.first == "pair.XS.s.bus" && p.second == "pair.XU.s.bus")
                    || (p.first == "pair.XU.s.bus" && p.second == "pair.XS.s.bus")
            })
        }),
        "cell_pin_pairs must include the mirrored optional bus sites: {:?}",
        exp.cell_pin_pairs
    );
}

#[test]
fn distinct_site_filtered_straps_on_same_row_get_unique_names() {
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
                pair := cells("XS | XU", mirrored = ["XU"]),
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
            for (site_key, (x0, x1), optional) in [("left", left_x, false), ("bus", bus_x, true)] {
                let mut c = base.clone();
                c.name = format!("pair.{device}.s.{site_key}");
                c.site_key = site_key.into();
                c.checked_site = true;
                c.optional_site = optional;
                c.site_region =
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
        super::expand_freeing(&variant, &rows, &facts, &super::Free::Nothing).map_err(messages)
    };

    // 1. Two `only_sites` straps on the same row and net get distinct names.
    let exp_sites = run_case(
        r#"strap("vss", contacts(pair, "vss", only_sites = ["left"]), layer = "m4"),
           strap("vss", contacts(pair, "vss", only_sites = ["bus"]), layer = "m5"),"#,
    )
    .unwrap_or_else(|e| panic!("distinct only_sites straps must not collide: {e:?}"));
    let seg_names: Vec<&str> = exp_sites
        .graph
        .as_option()
        .expect("graph")
        .segments
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert!(
        seg_names.iter().any(|n| n.contains(".only_sites.left/")),
        "expected only_sites.left strap segment, got: {seg_names:?}"
    );
    assert!(
        seg_names.iter().any(|n| n.contains(".only_sites.bus/")),
        "expected only_sites.bus strap segment, got: {seg_names:?}"
    );

    // 2. Two keyed `only` straps naming the same ports with different sites get distinct names.
    let exp_keyed = run_case(
        r#"strap("vss", contacts(pair, "vss", only = [site("XS.s", "left"), site("XU.s", "left")]), layer = "m4"),
           strap("vss", contacts(pair, "vss", only = [site("XS.s", "bus"), site("XU.s", "bus")]), layer = "m5"),"#,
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

#[test]
fn shield_grounding_keeps_independent_vertical_strap_arms_separate() {
    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let run_case = |vss_export: &str| {
        let doc = format!(
            r#"layout(
    interface = interface(
        ports = [
            port("bias", p_bias),
            port("inn", p_inn),
            port("inp", p_inp),
            port("mid", p_mid),
            port("outn", p_outn),
            port("outp", p_outp),
            port("vdd", p_vdd),
            port("vss", {vss_export}),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(supply, lower),
                sh_l := column("vss", layer = "m3", to = ["top", "bottom"]),
                p_bias := column("bias", layer = "m3", to = ["top", "bottom"]),
                sh_r := column("vss", layer = "m3", to = ["top", "bottom"]),
                right_end(supply, lower),
                p_inn := column("inn", layer = "m3", to = ["top", "bottom"]),
                p_inp := column("inp", layer = "m3", to = ["top", "bottom"]),
                p_mid := column("mid", layer = "m3", to = ["top", "bottom"]),
                p_outn := column("outn", layer = "m3", to = ["top", "bottom"]),
                p_outp := column("outp", layer = "m3", to = ["top", "bottom"]),
                p_vdd := column("vdd", layer = "m3", to = ["top", "bottom"]),
            ],
            rows = [
                t_gnd := track(
                    wire("vss", sh_l, contacts(left(supply), "vss"), sh_r, layer = "m4"),
                ),
                supply := cells("XS | XU", mirrored = ["XU"]),
                lower := cells("XV | XW", mirrored = ["XW"]),
            ],
            straps = [
                bridge := strap(
                    "vss",
                    contacts(supply, "vss"),
                    contacts(lower, "vss"),
                    layer = "m3",
                ),
            ],
        ),
    ],
    statements = [
        shield("bias", by = "vss"),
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
        let variant = resolve(&document, &switches, &values, &facts).map_err(messages)?;
        let declarations = crate::declarations(&variant, "test.stk", &doc).map_err(messages)?;
        let rows = stick_expansion_testing::placed(
            declarations,
            &Package::decode_from_slice(&circuit).unwrap(),
            &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
            &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
        )
        .unwrap();
        super::expand_freeing(&variant, &rows, &facts, &super::Free::Nothing).map_err(messages)
    };

    // Exporting only the right vertical arm (`XU`–`XW`) does not ground shields wired
    // exclusively to the disconnected left arm (`XS`).
    let errs = run_case(
        r#"between_joins(bridge, contact_set(right(supply), "vss"), contact_set(right(lower), "vss"))"#,
    )
    .expect_err("exporting only the right vertical arm must not ground left-wired shields");
    assert!(
        errs.iter()
            .any(|m| m.contains("joins no rail") && m.contains("sh_l")),
        "expected sh_l ungrounded diagnostic, got: {errs:?}"
    );
    assert!(
        errs.iter()
            .any(|m| m.contains("joins no rail") && m.contains("sh_r")),
        "expected sh_r ungrounded diagnostic, got: {errs:?}"
    );

    // Exporting the left arm (`XS`–`XV`) grounds both shields cleanly.
    run_case(
        r#"between_joins(bridge, contact_set(left(supply), "vss"), contact_set(left(lower), "vss"))"#,
    )
    .unwrap_or_else(|e| panic!("exporting the left vertical arm must ground shields: {e:?}"));
}

#[test]
fn mirror_y_optional_site_centre_ignores_unjoined_same_width_default_site() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect as ProtoRect;
    use physical_interface_rust_proto::ledare::{CanonicalRegion, RegionSlab, YInterval};

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let doc = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(r_top, r_bot),
                right_end(r_top, r_bot),
            ],
            rows = [
                r_top := cells("XS"),
                r_bot := cells("XV"),
            ],
            straps = [
                strap(
                    "vss",
                    contacts(r_top, "vss", only_sites = ["bus"]),
                    contacts(r_bot, "vss", only_sites = ["bus"]),
                    layer = "m4",
                ),
            ],
            symmetry = [
                mirror_y(),
            ],
        ),
    ],
)
"#;
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
    let document = read(doc, &schema).unwrap();
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let switches = switches(&document, &parameters, pdk);
    let variant = resolve(&document, &switches, &values, &facts).unwrap();
    let declarations = crate::declarations(&variant, "test.stk", doc).unwrap();
    let mut rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .unwrap();

    // Give both XS (r_top) and XV (r_bot) vertically stacked, identically sized
    // `normal` (default, unjoined) and `bus` (optional, joined) sites on `s`.
    // Automatic `mirror_y()` centre discovery must skip unjoined `normal` and
    // pair `r_top.XS.s.bus` with `r_bot.XV.s.bus`.
    for (row_name, device, normal_y, bus_y) in [
        ("r_top", "XS", (4000i64, 4400i64), (4800i64, 5200i64)),
        ("r_bot", "XV", (1000i64, 1400i64), (200i64, 600i64)),
    ] {
        let row = rows
            .rows
            .iter_mut()
            .find(|r| r.name == row_name)
            .expect("row");
        let base = row
            .contacts
            .iter()
            .find(|c| c.device == device && c.terminal == "s")
            .expect("s contact")
            .clone();
        row.contacts
            .retain(|c| !(c.device == device && c.terminal == "s"));
        for (site_key, (y0, y1), optional) in [("normal", normal_y, false), ("bus", bus_y, true)] {
            let mut c = base.clone();
            c.name = format!("{row_name}.{device}.s.{site_key}");
            c.site_key = site_key.into();
            c.checked_site = true;
            c.optional_site = optional;
            c.site_region = MessageField::some(CanonicalRegion {
                slabs: vec![RegionSlab {
                    x0: 200,
                    x1: 1000,
                    y_intervals: vec![YInterval {
                        y0,
                        y1,
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            });
            if let Some(s) = c.shape.as_option_mut() {
                s.rect = MessageField::some(ProtoRect {
                    x0: 200,
                    y0,
                    x1: 1000,
                    y1,
                    ..Default::default()
                });
            }
            row.contacts.push(c);
        }
    }

    let exp = super::expand_freeing(&variant, &rows, &facts, &super::Free::Nothing)
        .map_err(messages)
        .expect("mirror_y must find centre from joined optional bus sites");
    let about = exp
        .graph
        .as_option()
        .expect("graph")
        .correspondences
        .iter()
        .find_map(|c| c.about.as_option())
        .expect("mirror_y correspondence about");
    assert_eq!(about.first, "r_top.XS.s.bus");
    assert_eq!(about.second, "r_bot.XV.s.bus");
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
                u := column("vss", layer = "m2", to = "top"),
                v := column("vss", layer = "m2", to = "top"),
                left_end(n, g),
                right_end(n, g),
            ],
            rows = [
                n := row("M0", sd = "down"),
                g := rail("vss", contacts(n, "vss"), v),
            ],
        ),
    ],
    straps = [span := strap("vss", u, g, layer = "m3")],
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
        ports = [
            port("bias", p_bias),
            port("inn", p_inn),
            port("inp", p_inp),
            port("mid", p_mid),
            port("outn", p_outn),
            port("outp", p_outp),
            port("vdd", p_vdd),
            port("vss", u),
        ],
        landmarks = {
            "bus": midline(span),
        },
    ),
    frames = [
        frame(
            columns = [
                u := column("vss", layer = "m2", to = "top"),
                v := column("vss", layer = "m2", to = "top"),
                left_end(n, g),
                right_end(n, g),
                p_bias := column("bias", layer = "m3", to = ["top", "bottom"]),
                p_inn := column("inn", layer = "m3", to = ["top", "bottom"]),
                p_inp := column("inp", layer = "m3", to = ["top", "bottom"]),
                p_mid := column("mid", layer = "m3", to = ["top", "bottom"]),
                p_outn := column("outn", layer = "m3", to = ["top", "bottom"]),
                p_outp := column("outp", layer = "m3", to = ["top", "bottom"]),
                p_vdd := column("vdd", layer = "m3", to = ["top", "bottom"]),
            ],
            rows = [
                n := row("M0", sd = "down"),
                g := rail("vss", contacts(n, "vss"), v),
            ],
        ),
    ],
    straps = [span := strap("vss", u, g, layer = "m3")],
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

#[test]
fn transitive_align_lines_through_non_rail_anchor_merges_aligned_rail_station() {
    // Splitting `align_lines(midline(g1), midline(g2), midline(g3, g4))` into
    // two `align_lines` statements connected via the non-rail anchor
    // `midline(g3, g4)` must still recognize `g1` and `g2` as one aligned rail
    // group so a shared column joining both opposing rails merges into one
    // station cleanly.
    let doc = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1, l1),
                right_end(u1, g1, l1),
                vss_c := column("vss"),
            ],
            rows = [
                t_top := track(wire("vss", vss_c, to = "left")),
                u1 := row("ME", sd = "down"),
                g1 := rail("vss", contacts(u1, "vss"), contacts(l1, "vss"), v1 := via(vss_c)),
                l1 := row("MF", sd = "up"),
            ],
        ),
        frame(
            columns = [left_end(u2, g2, l2), right_end(u2, g2, l2)],
            rows = [
                u2 := row("MC", sd = "down"),
                g2 := rail("vss", contacts(u2, "vss"), contacts(l2, "vss"), v2 := via(vss_c)),
                l2 := row("MD", sd = "up"),
                t_bot := track(wire("vss", vss_c, to = "right")),
            ],
        ),
        frame(
            columns = [left_end(g3, n3, g4), right_end(g3, n3, g4)],
            rows = [
                g3 := rail("vdd"),
                n3 := row("M3", sd = "up"),
                g4 := rail("vss"),
            ],
        ),
    ],
    statements = [
        exact_gap(g3, n3, 2000),
        exact_gap(n3, g4, 2000),
        align_lines(midline(g1), midline(g3, g4)),
        align_lines(midline(g2), midline(g4, g3)),
        no_end_pads(at = [v1, v2], why = "merged station test"),
    ],
    interface = interface(
        ports = [
            port("vss", between_joins(vss_c, t_top, g2)),
        ],
    ),
)
"#;
    let found = expanded(doc).unwrap_or_else(|e| {
        panic!("transitive align_lines through midline(g3, g4) must merge g1/g2 station: {e:?}")
    });
    closed(&found);
    let graph = found.graph.as_option().expect("a graph");
    let vias: Vec<&str> = graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(node::Kind::Via(v)) if v.name == "v1" || v.name == "v2" => Some(v.name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        vias,
        ["v1"],
        "transitively aligned rails g1 and g2 must share one station via: {vias:?}"
    );
}

#[test]
fn align_lines_resolves_row_handle_landmark_of_and_refuses_multi_instance_row() {
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();

    let declare =
        |doc: &str| -> Result<placement_rust_proto::ledare::rows::Declarations, Vec<String>> {
            let messages = |found: Vec<stick_frontend::Diagnostic>| {
                found.into_iter().map(|d| d.message).collect()
            };
            let document = read(doc, &schema).map_err(messages)?;
            let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
            let values = evaluate(&document, &parameters, pdk.clone()).map_err(messages)?;
            let sw = switches(&document, &parameters, pdk.clone());
            let variant = resolve(&document, &sw, &values, &facts).map_err(messages)?;
            crate::declarations(&variant, "test.stk", doc).map_err(messages)
        };

    // Row-handle `landmark_of(r_left, "mid")` resolves to singleton instance "XS",
    // matching `landmark_of("XS", "mid")` in transitive `align_lines`.
    let singleton_doc = r#"layout(
    frames = [
        frame(
            columns = [left_end(r_left), right_end(r_left)],
            rows = [r_left := cells("XS")],
        ),
        frame(
            columns = [left_end(r_right), right_end(r_right)],
            rows = [r_right := cells("XU")],
        ),
        frame(
            columns = [left_end(r_mid), right_end(r_mid)],
            rows = [r_mid := rail("vss")],
        ),
    ],
    statements = [
        align_lines(landmark_of(r_left, "mid"), landmark_of(r_right, "mid")),
        align_lines(landmark_of("XS", "mid"), midline(r_mid)),
    ],
)
"#;
    let decls = declare(singleton_doc)
        .unwrap_or_else(|e| panic!("singleton row-handle landmark_of must resolve: {e:?}"));
    assert_eq!(decls.align_links.len(), 2);
    let link_right = decls
        .align_links
        .iter()
        .find(|l| l.frame == 1)
        .expect("link for frame 1");
    assert_eq!(link_right.anchor.as_option().unwrap().instance, "XU");
    assert_eq!(link_right.ref_anchor.as_option().unwrap().instance, "XS");

    // Multi-instance row handle in `align_lines` is refused clearly.
    let multi_doc = r#"layout(
    frames = [
        frame(
            columns = [left_end(pair), right_end(pair)],
            rows = [pair := cells("XS | XU")],
        ),
        frame(
            columns = [left_end(r_mid), right_end(r_mid)],
            rows = [r_mid := rail("vss")],
        ),
    ],
    statements = [
        align_lines(landmark_of(pair, "mid"), midline(r_mid)),
    ],
)
"#;
    let errs = declare(multi_doc).expect_err("multi-instance row handle must be refused");
    assert!(
        errs.iter().any(|e| e.contains("places multiple instances")),
        "expected multi-instance refusal, got: {errs:?}"
    );
}

#[test]
fn symmetry_merges_unfiltered_default_and_filtered_optional_site_joins_in_either_order() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect as ProtoRect;
    use physical_interface_rust_proto::ledare::{CanonicalRegion, RegionSlab, YInterval};

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let run_order = |straps: &str| {
        let doc = format!(
            r#"layout(
    frames = [
        frame(
            columns = [
                left_end(pair),
                right_end(pair),
            ],
            rows = [
                pair := cells("XS | XU", mirrored = ["XU"]),
            ],
            straps = [
                {straps}
            ],
            symmetry = [
                mirror_x(),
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
        let sw = switches(&document, &parameters, pdk);
        let variant = resolve(&document, &sw, &values, &facts).map_err(messages)?;
        let declarations = crate::declarations(&variant, "test.stk", &doc).map_err(messages)?;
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
        for (device, specs) in [
            (
                "XS",
                [
                    ("left", -2200i64, -2000i64, false),
                    ("right", -600i64, -400i64, false),
                    ("bus", -1400i64, -1000i64, true),
                ],
            ),
            (
                "XU",
                [
                    ("left", 2000i64, 2200i64, false),
                    ("right", 400i64, 600i64, false),
                    ("bus", 1000i64, 1400i64, true),
                ],
            ),
        ] {
            let base = row
                .contacts
                .iter()
                .find(|c| c.device == device && c.terminal == "s")
                .cloned()
                .expect("base s contact");
            let y0 = base.shape.as_option().unwrap().rect.as_option().unwrap().y0;
            let y1 = base.shape.as_option().unwrap().rect.as_option().unwrap().y1;
            row.contacts
                .retain(|c| !(c.device == device && c.terminal == "s"));
            for (site_key, x0, x1, optional_site) in specs {
                let mut c = base.clone();
                c.name = format!("pair.{device}.s.{site_key}");
                c.site_key = site_key.to_string();
                c.optional_site = optional_site;
                c.checked_site = true;
                if let Some(s) = c.shape.as_option_mut() {
                    s.layer = "m3".to_string();
                    s.rect = MessageField::some(ProtoRect {
                        x0,
                        y0,
                        x1,
                        y1,
                        ..Default::default()
                    });
                }
                c.site_region = MessageField::some(CanonicalRegion {
                    slabs: vec![RegionSlab {
                        x0,
                        x1,
                        y_intervals: vec![YInterval {
                            y0,
                            y1,
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                });
                row.contacts.push(c);
            }
        }
        crate::expand(&variant, &rows, &facts).map_err(messages)
    };

    let default_first = r#"strap("vss", contacts(pair, "vss"), layer = "m4"),
                strap("vss", contacts(pair, "vss", only_sites = ["bus"]), layer = "m5"),"#;
    let optional_first = r#"strap("vss", contacts(pair, "vss", only_sites = ["bus"]), layer = "m5"),
                strap("vss", contacts(pair, "vss"), layer = "m4"),"#;

    for (label, straps) in [
        ("default_first", default_first),
        ("optional_first", optional_first),
    ] {
        let found = run_order(straps).unwrap_or_else(|e| {
            panic!("{label}: disjoint default + optional straps must expand: {e:?}")
        });
        let pairs: Vec<(String, String)> = found
            .graph
            .as_option()
            .unwrap()
            .correspondences
            .iter()
            .flat_map(|c| {
                c.pairs
                    .iter()
                    .map(|p| (p.first.clone(), p.second.clone()))
                    .collect::<Vec<_>>()
            })
            .collect();
        let has_pair = |k: &str| {
            let needle_a = format!("XS.s.{k}");
            let needle_b = format!("XU.s.{k}");
            pairs.iter().any(|(a, b)| {
                (a.contains(&needle_a) && b.contains(&needle_b))
                    || (a.contains(&needle_b) && b.contains(&needle_a))
            })
        };
        assert!(
            has_pair("left") && has_pair("right") && has_pair("bus"),
            "{label}: mirror_x must retain all three site pairs (left, right, bus), got: {pairs:?}"
        );
    }
}

#[test]
fn local_line_at_refuses_row_handle_on_mixed_checked_and_legacy_row() {
    use buffa::EnumValue;
    use physical_interface_rust_proto::ledare::Axis;
    use placed_rust_proto::ledare::rows::{PlacedInstance, PlacedLandmark};

    let doc = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(stages),
                right_end(stages),
            ],
            rows = [
                stages := cells("XS XU"),
            ],
        ),
    ],
    statements = [
        line_at(landmark_of(stages, "mid"), y = 340),
    ],
)
"#;
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
    let document = read(doc, &schema).unwrap();
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let sw = switches(&document, &parameters, pdk);
    let variant = resolve(&document, &sw, &values, &facts).unwrap();
    let declarations = crate::declarations(&variant, "test.stk", doc).unwrap();
    let mut rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .unwrap();

    // Populate checked interface info for XS only (XU stays legacy, so
    // `row.placed_instances` has length 1 while the row places 2 instances).
    let row = rows
        .rows
        .iter_mut()
        .find(|r| r.name == "stages")
        .expect("stages row");
    row.placed_instances = vec![PlacedInstance {
        instance: "XS".into(),
        checked: true,
        landmarks: vec![PlacedLandmark {
            name: "mid".into(),
            axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
            coordinate_quarter_nm: 340 * 4,
            ..Default::default()
        }],
        ..Default::default()
    }];

    let errs = crate::expand(&variant, &rows, &facts)
        .expect_err("mixed checked+legacy two-instance row must refuse row-handle landmark_of");
    assert!(
        errs.iter()
            .any(|d| d.message.contains("places more than one instance")),
        "expected multi-instance refusal, got: {errs:?}"
    );
}

#[test]
fn unfiltered_over_accepts_full_site_filtered_brackets_and_refuses_incomplete_site_brackets() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect as ProtoRect;
    use physical_interface_rust_proto::ledare::{CanonicalRegion, RegionSlab, YInterval};

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let run_case = |strap_items: &str| {
        let doc = format!(
            r#"layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                vss_col := column(
                    "vss",
                    layer = "m5",
                    over = contact_set(stage, "vss"),
                    to = "top",
                ),
                right_end(stage),
            ],
            rows = [
                stage := cells("XS"),
            ],
            straps = [
                strap("vss", {strap_items}, layer = "m4"),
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
        let document = read(&doc, &schema).map_err(messages)?;
        let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
        let values = evaluate(&document, &parameters, pdk.clone()).map_err(messages)?;
        let sw = switches(&document, &parameters, pdk);
        let variant = resolve(&document, &sw, &values, &facts).map_err(messages)?;
        let declarations = crate::declarations(&variant, "test.stk", &doc).map_err(messages)?;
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
            .find(|r| r.name == "stage")
            .expect("stage row");
        let base = row
            .contacts
            .iter()
            .find(|c| c.device == "XS" && c.terminal == "s")
            .cloned()
            .expect("base s contact");
        let y0 = base.shape.as_option().unwrap().rect.as_option().unwrap().y0;
        let y1 = base.shape.as_option().unwrap().rect.as_option().unwrap().y1;
        row.contacts
            .retain(|c| !(c.device == "XS" && c.terminal == "s"));
        for (site_key, x0, x1, optional_site) in [
            ("left", -1200i64, -800i64, false),
            ("right", 800i64, 1200i64, false),
            ("bus", 1600i64, 2000i64, true),
        ] {
            let mut c = base.clone();
            c.name = format!("stage.XS.s.{site_key}");
            c.site_key = site_key.to_string();
            c.optional_site = optional_site;
            c.checked_site = true;
            if let Some(s) = c.shape.as_option_mut() {
                s.layer = "m3".to_string();
                s.rect = MessageField::some(ProtoRect {
                    x0,
                    y0,
                    x1,
                    y1,
                    ..Default::default()
                });
            }
            c.site_region = MessageField::some(CanonicalRegion {
                slabs: vec![RegionSlab {
                    x0,
                    x1,
                    y_intervals: vec![YInterval {
                        y0,
                        y1,
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            });
            row.contacts.push(c);
        }
        crate::expand(&variant, &rows, &facts).map_err(messages)
    };

    // Selecting both default sites via `only_sites` satisfies unfiltered `over`.
    run_case(r#"[contacts(stage, "vss", only_sites = ["left", "right"]), vss_col]"#)
        .unwrap_or_else(|e| panic!("only_sites covering all default sites must pass: {e:?}"));

    // Dropping one default site via keyed `without` must be refused by unfiltered `over`.
    let errs = run_case(r#"[contacts(stage, "vss", without = [site("XS.s", "right")]), vss_col]"#)
        .expect_err("dropping a default site from brackets under unfiltered over must fail");
    assert!(
        errs.iter()
            .any(|e| e.contains("stage.XS.s.right") && e.contains("don't take")),
        "expected refusal naming missing stage.XS.s.right, got: {errs:?}"
    );

    // An optional-site join outside the brackets on the same run must not cause
    // frontend checks to reject an unfiltered `over` whose default sites are all
    // inside the brackets.
    run_case(r#"[contacts(stage, "vss"), vss_col], contacts(stage, "vss", only_sites = ["bus"])"#)
        .unwrap_or_else(|e| {
            panic!(
                "unfiltered default contacts inside brackets + optional site outside must pass: \
                 {e:?}"
            )
        });
}

#[test]
fn stacked_checked_sites_reuse_one_to_one_cell_pin_matches_in_routing_correspondences() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect as ProtoRect;
    use physical_interface_rust_proto::ledare::{CanonicalRegion, RegionSlab, YInterval};

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let run_sym = |sym_stmt: &str| {
        let doc = format!(
            r#"layout(
    frames = [
        frame(
            columns = [
                left_end(r_top, r_bot),
                right_end(r_top, r_bot),
            ],
            rows = [
                r_top := cells("XS"),
                r_bot := cells("XV"),
            ],
            straps = [
                strap(
                    "vss",
                    contacts(r_top, "vss"),
                    contacts(r_bot, "vss"),
                    layer = "m4",
                ),
                strap(
                    "vss",
                    contacts(r_top, "vss", only_sites = ["bus"]),
                    contacts(r_bot, "vss", only_sites = ["bus"]),
                    layer = "m5",
                ),
            ],
            symmetry = [
                {sym_stmt},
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
        let sw = switches(&document, &parameters, pdk);
        let variant = resolve(&document, &sw, &values, &facts).map_err(messages)?;
        let declarations = crate::declarations(&variant, "test.stk", &doc).map_err(messages)?;
        let mut rows = stick_expansion_testing::placed(
            declarations,
            &Package::decode_from_slice(&circuit).unwrap(),
            &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
            &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
        )
        .unwrap();

        for (row_name, device, normal_y, bus_y) in [
            ("r_top", "XS", (4000i64, 4400i64), (4800i64, 5200i64)),
            ("r_bot", "XV", (1000i64, 1400i64), (200i64, 600i64)),
        ] {
            let row = rows
                .rows
                .iter_mut()
                .find(|r| r.name == row_name)
                .expect("row");
            let base = row
                .contacts
                .iter()
                .find(|c| c.device == device && c.terminal == "s")
                .expect("s contact")
                .clone();
            row.contacts
                .retain(|c| !(c.device == device && c.terminal == "s"));
            for (site_key, (y0, y1), optional) in
                [("normal", normal_y, false), ("bus", bus_y, true)]
            {
                let mut c = base.clone();
                c.name = format!("{row_name}.{device}.s.{site_key}");
                c.site_key = site_key.into();
                c.checked_site = true;
                c.optional_site = optional;
                c.site_region = MessageField::some(CanonicalRegion {
                    slabs: vec![RegionSlab {
                        x0: 200,
                        x1: 1000,
                        y_intervals: vec![YInterval {
                            y0,
                            y1,
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                });
                if let Some(s) = c.shape.as_option_mut() {
                    s.layer = "m3".into();
                    s.rect = MessageField::some(ProtoRect {
                        x0: 200,
                        y0,
                        x1: 1000,
                        y1,
                        ..Default::default()
                    });
                }
                row.contacts.push(c);
            }
        }
        crate::expand(&variant, &rows, &facts).map_err(messages)
    };

    // 1. `half_turn(about = ...)` with vertically stacked `normal` and `bus` sites
    //    must pair `normal <-> normal` and `bus <-> bus` in the routing graph, never
    //    `bus <-> normal`.
    let ht = run_sym(
        r#"half_turn(about = [
            contact_set(r_top, "vss", only_sites = ["normal"]),
            contact_set(r_bot, "vss", only_sites = ["normal"]),
        ])"#,
    )
    .unwrap_or_else(|e| panic!("stacked half_turn with about must expand: {e:?}"));
    let ht_pairs: Vec<(String, String)> = ht
        .graph
        .as_option()
        .unwrap()
        .correspondences
        .iter()
        .flat_map(|c| {
            c.pairs
                .iter()
                .map(|p| (p.first.clone(), p.second.clone()))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(
        ht_pairs
            .iter()
            .any(|(a, b)| a.contains("XS.s.normal") && b.contains("XV.s.normal")),
        "expected normal <-> normal routing pair, got: {ht_pairs:?}"
    );
    assert!(
        ht_pairs
            .iter()
            .any(|(a, b)| a.contains("XS.s.bus") && b.contains("XV.s.bus")),
        "expected bus <-> bus routing pair, got: {ht_pairs:?}"
    );
    assert!(
        !ht_pairs.iter().any(|(a, b)| {
            (a.contains("bus") && b.contains("normal"))
                || (a.contains("normal") && b.contains("bus"))
        }),
        "must never emit contradictory bus <-> normal routing pair, got: {ht_pairs:?}"
    );

    // 2. `mirror_y()` without known vertical centre must emit zero contradictory
    //    routing pairs for the stacked sites and list all four in `unpaired`.
    let my =
        run_sym("mirror_y()").unwrap_or_else(|e| panic!("stacked mirror_y must expand: {e:?}"));
    let my_pairs: Vec<(String, String)> = my
        .graph
        .as_option()
        .unwrap()
        .correspondences
        .iter()
        .flat_map(|c| {
            c.pairs
                .iter()
                .map(|p| (p.first.clone(), p.second.clone()))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(
        my_pairs.is_empty(),
        "stacked mirror_y without vertical centre must emit no contradictory routing pairs, got: \
         {my_pairs:?}"
    );
    let unpaired_contacts: Vec<&str> = my.unpaired.iter().map(|u| u.contact.as_str()).collect();
    for expected in [
        "r_top.XS.s.normal",
        "r_top.XS.s.bus",
        "r_bot.XV.s.normal",
        "r_bot.XV.s.bus",
    ] {
        assert!(
            unpaired_contacts.contains(&expected),
            "expected {expected} in unpaired, got: {unpaired_contacts:?}"
        );
    }

    // 3. Mixed case: stacked `normal`/`bus` at x = 200..1000 PLUS unstacked
    //    `solo` at x = 1600..2400 under `mirror_y()`. Only `solo` pairs, all
    //    four stacked sites are listed unpaired, and automatic centre discovery
    //    must select `(solo, solo)` rather than the unpaired `(normal, normal)`.
    let mixed_doc = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(r_top, r_bot),
                right_end(r_top, r_bot),
            ],
            rows = [
                r_top := cells("XS"),
                r_bot := cells("XV"),
            ],
            straps = [
                strap(
                    "vss",
                    contacts(r_top, "vss"),
                    contacts(r_bot, "vss"),
                    layer = "m4",
                ),
                strap(
                    "vss",
                    contacts(r_top, "vss", only_sites = ["bus"]),
                    contacts(r_bot, "vss", only_sites = ["bus"]),
                    layer = "m5",
                ),
            ],
            symmetry = [
                mirror_y(),
            ],
        ),
    ],
)
"#;
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
    let document = read(mixed_doc, &schema).unwrap();
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let sw = switches(&document, &parameters, pdk);
    let variant = resolve(&document, &sw, &values, &facts).unwrap();
    let declarations = crate::declarations(&variant, "test.stk", mixed_doc).unwrap();
    let mut mixed_rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .unwrap();
    for (row_name, device, specs) in [
        (
            "r_top",
            "XS",
            [
                ("normal", 200i64, 1000i64, 4000i64, 4400i64, false),
                ("bus", 200i64, 1000i64, 4800i64, 5200i64, true),
                ("solo", 1600i64, 2400i64, 4400i64, 4800i64, false),
            ],
        ),
        (
            "r_bot",
            "XV",
            [
                ("normal", 200i64, 1000i64, 200i64, 600i64, false),
                ("bus", 200i64, 1000i64, 1000i64, 1400i64, true),
                ("solo", 1600i64, 2400i64, 600i64, 1000i64, false),
            ],
        ),
    ] {
        let row = mixed_rows
            .rows
            .iter_mut()
            .find(|r| r.name == row_name)
            .expect("row");
        let base = row
            .contacts
            .iter()
            .find(|c| c.device == device && c.terminal == "s")
            .expect("s contact")
            .clone();
        row.contacts
            .retain(|c| !(c.device == device && c.terminal == "s"));
        for (site_key, x0, x1, y0, y1, optional) in specs {
            let mut c = base.clone();
            c.name = format!("{row_name}.{device}.s.{site_key}");
            c.site_key = site_key.into();
            c.checked_site = true;
            c.optional_site = optional;
            c.site_region = MessageField::some(CanonicalRegion {
                slabs: vec![RegionSlab {
                    x0,
                    x1,
                    y_intervals: vec![YInterval {
                        y0,
                        y1,
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            });
            if let Some(s) = c.shape.as_option_mut() {
                s.layer = "m3".into();
                s.rect = MessageField::some(ProtoRect {
                    x0,
                    y0,
                    x1,
                    y1,
                    ..Default::default()
                });
            }
            row.contacts.push(c);
        }
    }
    let mixed = crate::expand(&variant, &mixed_rows, &facts)
        .map_err(messages)
        .unwrap_or_else(|e| panic!("mixed stacked + solo mirror_y must expand: {e:?}"));
    let corr = mixed
        .graph
        .as_option()
        .unwrap()
        .correspondences
        .first()
        .expect("mirror_y correspondence");
    let about = corr.about.as_option().expect("automatic about");
    assert_eq!(about.first, "r_top.XS.s.solo");
    assert_eq!(about.second, "r_bot.XV.s.solo");
    assert_eq!(corr.pairs.len(), 1);
    assert!(corr.pairs[0].first.contains("XS.s.solo"));
    assert!(corr.pairs[0].second.contains("XV.s.solo"));
}

#[test]
fn filtered_track_wires_reconcile_whole_row_and_cross_track_cell_pin_matches() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect as ProtoRect;
    use physical_interface_rust_proto::ledare::{CanonicalRegion, RegionSlab, YInterval};
    use std::collections::BTreeSet;

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let circuit_pkg = Package::decode_from_slice(&circuit).unwrap();
    let pdk_desc = PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap();
    let fixture_cells = Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap();

    let run_case_result =
        |doc: &str,
         top_sites: &[(&str, i64, i64, i64, i64, bool)],
         bot_sites: &[(&str, i64, i64, i64, i64, bool)]| {
            let document = read(doc, &schema).unwrap();
            let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
            let sw = switches(&document, &parameters, pdk.clone());
            let variant = resolve(&document, &sw, &values, &facts).unwrap();
            let declarations = crate::declarations(&variant, "test.stk", doc).unwrap();
            let mut placed_rows = stick_expansion_testing::placed(
                declarations,
                &circuit_pkg,
                &pdk_desc,
                &fixture_cells,
            )
            .unwrap();
            for (row_name, device, specs) in
                [("r_top", "XS", top_sites), ("r_bot", "XV", bot_sites)]
            {
                let row = placed_rows
                    .rows
                    .iter_mut()
                    .find(|r| r.name == row_name)
                    .expect("row");
                let base = row
                    .contacts
                    .iter()
                    .find(|c| c.device == device && c.terminal == "s")
                    .expect("s contact")
                    .clone();
                row.contacts
                    .retain(|c| !(c.device == device && c.terminal == "s"));
                for &(site_key, x0, x1, y0, y1, optional) in specs {
                    let mut c = base.clone();
                    c.name = format!("{row_name}.{device}.s.{site_key}");
                    c.site_key = site_key.into();
                    c.checked_site = true;
                    c.optional_site = optional;
                    c.site_region = MessageField::some(CanonicalRegion {
                        slabs: vec![RegionSlab {
                            x0,
                            x1,
                            y_intervals: vec![YInterval {
                                y0,
                                y1,
                                ..Default::default()
                            }],
                            ..Default::default()
                        }],
                        ..Default::default()
                    });
                    if let Some(s) = c.shape.as_option_mut() {
                        s.layer = "m3".into();
                        s.rect = MessageField::some(ProtoRect {
                            x0,
                            y0,
                            x1,
                            y1,
                            ..Default::default()
                        });
                    }
                    row.contacts.push(c);
                }
            }
            crate::expand(&variant, &placed_rows, &facts).map_err(messages)
        };
    let run_case = |doc: &str,
                    top_sites: &[(&str, i64, i64, i64, i64, bool)],
                    bot_sites: &[(&str, i64, i64, i64, i64, bool)]| {
        run_case_result(doc, top_sites, bot_sites)
            .unwrap_or_else(|e| panic!("expansion failed: {e:?}"))
    };

    // 1. Two stacked default sites (`normal`, `bus`) on each row, mirrored m4
    //    track wires selecting `only_sites = ["normal"]`. Unrouted whole-row
    //    defaults must not mark `normal` unpaired or erase the automatic centre.
    let single_filtered_doc = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(r_top, r_bot),
                right_end(r_top, r_bot),
            ],
            rows = [
                t_top := track(
                    wire("vss", end(), contacts(r_top, "vss", only_sites = ["normal"]), end(), layer = "m4"),
                ),
                r_top := cells("XS"),
                r_bot := cells("XV"),
                t_bot := track(
                    wire("vss", end(), contacts(r_bot, "vss", only_sites = ["normal"]), end(), layer = "m4"),
                ),
            ],
            symmetry = [
                mirror_y(),
            ],
        ),
    ],
)
"#;
    let out1 = run_case(
        single_filtered_doc,
        &[
            ("normal", 200, 1000, 4000, 4400, false),
            ("bus", 200, 1000, 4800, 5200, false),
        ],
        &[
            ("normal", 200, 1000, 200, 600, false),
            ("bus", 200, 1000, 1000, 1400, false),
        ],
    );
    let corr1 = out1
        .graph
        .as_option()
        .unwrap()
        .correspondences
        .first()
        .expect("mirror_y correspondence");
    let about1 = corr1.about.as_option().expect("automatic about");
    assert_eq!(about1.first, "r_top.XS.s.normal");
    assert_eq!(about1.second, "r_bot.XV.s.normal");
    assert!(
        out1.unpaired.is_empty(),
        "expected zero unpaired contacts, got: {:?}",
        out1.unpaired
    );
    let s_pairs1: Vec<(&str, &str)> = out1
        .cell_pin_pairs
        .iter()
        .flat_map(|c| c.pins.iter())
        .map(|p| (p.first.as_str(), p.second.as_str()))
        .filter(|(a, b)| a.contains(".s.") || b.contains(".s."))
        .collect();
    assert_eq!(s_pairs1, vec![("r_top.XS.s.normal", "r_bot.XV.s.normal")]);

    // 2. `normal` default + `bus` optional; upper track selects `normal` and
    //    lower track selects `bus`. Expansion must record ONLY the single
    //    one-to-one pair `XS.s.normal <-> XV.s.bus` and never assign two
    //    partners to `XS.s.normal`.
    let asymmetric_filtered_doc = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(r_top, r_bot),
                right_end(r_top, r_bot),
            ],
            rows = [
                t_top := track(
                    wire("vss", end(), contacts(r_top, "vss", only_sites = ["normal"]), end(), layer = "m4"),
                ),
                r_top := cells("XS"),
                r_bot := cells("XV"),
                t_bot := track(
                    wire("vss", end(), contacts(r_bot, "vss", only_sites = ["bus"]), end(), layer = "m4"),
                ),
            ],
            symmetry = [
                mirror_y(),
            ],
        ),
    ],
)
"#;
    let out2 = run_case(
        asymmetric_filtered_doc,
        &[
            ("normal", 200, 1000, 4000, 4400, false),
            ("bus", 200, 1000, 4800, 5200, true),
        ],
        &[
            ("normal", 200, 1000, 200, 600, false),
            ("bus", 200, 1000, 1000, 1400, true),
        ],
    );
    let corr2 = out2
        .graph
        .as_option()
        .unwrap()
        .correspondences
        .first()
        .expect("mirror_y correspondence");
    let about2 = corr2.about.as_option().expect("automatic about");
    assert_eq!(about2.first, "r_top.XS.s.normal");
    assert_eq!(about2.second, "r_bot.XV.s.bus");
    assert!(
        out2.unpaired.is_empty(),
        "expected zero unpaired contacts, got: {:?}",
        out2.unpaired
    );
    let s_pairs2: Vec<(&str, &str)> = out2
        .cell_pin_pairs
        .iter()
        .flat_map(|c| c.pins.iter())
        .map(|p| (p.first.as_str(), p.second.as_str()))
        .filter(|(a, b)| a.contains(".s.") || b.contains(".s."))
        .collect();
    assert_eq!(s_pairs2, vec![("r_top.XS.s.normal", "r_bot.XV.s.bus")]);

    // 3. Cross-track conflict: track pair 1 maps `normal <-> bus` while track
    //    pair 2 maps `normal <-> normal`, alongside an unambiguous `solo` pair.
    //    Reconciliation must drop both conflicting `normal` pairs, list all
    //    three conflicting contacts unpaired, and keep `solo` as the centre.
    let conflicting_tracks_doc = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(r_top, r_bot),
                right_end(r_top, r_bot),
            ],
            rows = [
                t1_top := track(
                    wire("vss", end(), contacts(r_top, "vss", only_sites = ["normal"]), end(), layer = "m4"),
                ),
                t2_top := track(
                    wire("vss", end(), contacts(r_top, "vss", only_sites = ["normal"]), end(), layer = "m5"),
                ),
                t3_top := track(
                    wire("vss", end(), contacts(r_top, "vss", only_sites = ["solo"]), end(), layer = "m4"),
                ),
                r_top := cells("XS"),
                r_bot := cells("XV"),
                t3_bot := track(
                    wire("vss", end(), contacts(r_bot, "vss", only_sites = ["solo"]), end(), layer = "m4"),
                ),
                t2_bot := track(
                    wire("vss", end(), contacts(r_bot, "vss", only_sites = ["normal"]), end(), layer = "m5"),
                ),
                t1_bot := track(
                    wire("vss", end(), contacts(r_bot, "vss", only_sites = ["bus"]), end(), layer = "m4"),
                ),
            ],
            symmetry = [
                mirror_y(),
            ],
        ),
    ],
)
"#;
    let out3 = run_case(
        conflicting_tracks_doc,
        &[
            ("normal", 200, 1000, 4000, 4400, false),
            ("bus", 200, 1000, 4800, 5200, true),
            ("solo", 1600, 2400, 4400, 4800, false),
        ],
        &[
            ("normal", 200, 1000, 200, 600, false),
            ("bus", 200, 1000, 1000, 1400, true),
            ("solo", 1600, 2400, 600, 1000, false),
        ],
    );
    let corr3 = out3
        .graph
        .as_option()
        .unwrap()
        .correspondences
        .first()
        .expect("mirror_y correspondence");
    let about3 = corr3.about.as_option().expect("automatic about");
    assert_eq!(about3.first, "r_top.XS.s.solo");
    assert_eq!(about3.second, "r_bot.XV.s.solo");
    let s_pairs3: Vec<(&str, &str)> = out3
        .cell_pin_pairs
        .iter()
        .flat_map(|c| c.pins.iter())
        .map(|p| (p.first.as_str(), p.second.as_str()))
        .filter(|(a, b)| a.contains(".s.") || b.contains(".s."))
        .collect();
    assert_eq!(s_pairs3, vec![("r_top.XS.s.solo", "r_bot.XV.s.solo")]);
    let unpaired3: BTreeSet<&str> = out3.unpaired.iter().map(|u| u.contact.as_str()).collect();
    for expected in ["r_top.XS.s.normal", "r_bot.XV.s.normal", "r_bot.XV.s.bus"] {
        assert!(
            unpaired3.contains(expected),
            "expected {expected} in unpaired, got: {unpaired3:?}"
        );
    }

    // 4. Missing mirror bucket on track pair 1 (`bus` at x = 2800..3600) must
    //    feed unmatched `XS.s.normal` and `XV.s.bus` into statement-wide
    //    reconciliation so `XS.s.normal` never appears simultaneously in
    //    `cell_pin_pairs` (or track 2's routing pairs) and `unpaired`.
    let out4 = run_case(
        conflicting_tracks_doc,
        &[
            ("normal", 200, 1000, 4000, 4400, false),
            ("bus", 2800, 3600, 4800, 5200, true),
            ("solo", 1600, 2400, 4400, 4800, false),
        ],
        &[
            ("normal", 200, 1000, 200, 600, false),
            ("bus", 2800, 3600, 1000, 1400, true),
            ("solo", 1600, 2400, 600, 1000, false),
        ],
    );
    let corr4 = out4
        .graph
        .as_option()
        .unwrap()
        .correspondences
        .first()
        .expect("mirror_y correspondence");
    let about4 = corr4.about.as_option().expect("automatic about");
    assert_eq!(about4.first, "r_top.XS.s.solo");
    assert_eq!(about4.second, "r_bot.XV.s.solo");
    let s_pairs4: Vec<(&str, &str)> = out4
        .cell_pin_pairs
        .iter()
        .flat_map(|c| c.pins.iter())
        .map(|p| (p.first.as_str(), p.second.as_str()))
        .filter(|(a, b)| a.contains(".s.") || b.contains(".s."))
        .collect();
    assert_eq!(s_pairs4, vec![("r_top.XS.s.solo", "r_bot.XV.s.solo")]);
    assert!(
        corr4
            .pairs
            .iter()
            .all(|p| !p.first.contains(".normal") && !p.second.contains(".normal")),
        "track 2 vias for unmatched normal pin must not be paired: {:?}",
        corr4.pairs
    );
    assert!(
        corr4
            .pairs
            .iter()
            .any(|p| p.first.contains("XS.s.solo.via") && p.second.contains("XV.s.solo.via")),
        "expected solo via pair in correspondence: {:?}",
        corr4.pairs
    );
    let unpaired4: BTreeSet<&str> = out4.unpaired.iter().map(|u| u.contact.as_str()).collect();
    for expected in ["r_top.XS.s.normal", "r_bot.XV.s.normal", "r_bot.XV.s.bus"] {
        assert!(
            unpaired4.contains(expected),
            "expected {expected} in unpaired, got: {unpaired4:?}"
        );
    }

    // 5. Mixed routed and unrouted exports: mirrored track wires route only
    //    `normal` while `interface` exports both `normal` and `bus` on both
    //    rows. Already-routed `normal` must be excluded from the unrouted
    //    export matching pass so both `normal` and `bus` pair cleanly and
    //    automatic centre discovery keeps `normal`.
    let mixed_routed_exported_doc = r#"layout(
    interface = interface(
        ports = [
            port("bias", p_bias),
            port("inn", p_inn),
            port("inp", p_inp),
            port("mid", p_mid),
            port("outn", p_outn),
            port("outp", p_outp),
            port("vdd", p_vdd),
            port(
                "vss",
                sites = {
                    "top_normal": site("XS.s", "normal"),
                    "top_bus": site("XS.s", "bus"),
                    "bot_normal": site("XV.s", "normal"),
                    "bot_bus": site("XV.s", "bus"),
                },
            ),
        ],
        requires_from_parent = [
            connect("vss", all_sites = True),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(r_top, r_bot),
                right_end(r_top, r_bot),
                p_bias := column("bias", to = ["top", "bottom"]),
                p_inn := column("inn", to = ["top", "bottom"]),
                p_inp := column("inp", to = ["top", "bottom"]),
                p_mid := column("mid", to = ["top", "bottom"]),
                p_outn := column("outn", to = ["top", "bottom"]),
                p_outp := column("outp", to = ["top", "bottom"]),
                p_vdd := column("vdd", to = ["top", "bottom"]),
            ],
            rows = [
                t_top := track(
                    wire("vss", end(), contacts(r_top, "vss", only_sites = ["normal"]), end(), layer = "m4"),
                ),
                r_top := cells("XS"),
                r_bot := cells("XV"),
                t_bot := track(
                    wire("vss", end(), contacts(r_bot, "vss", only_sites = ["normal"]), end(), layer = "m4"),
                ),
            ],
            symmetry = [
                mirror_y(),
            ],
        ),
    ],
)
"#;
    let out5 = run_case(
        mixed_routed_exported_doc,
        &[
            ("normal", 200, 1000, 4000, 4400, false),
            ("bus", 200, 1000, 4800, 5200, false),
        ],
        &[
            ("normal", 200, 1000, 1000, 1400, false),
            ("bus", 200, 1000, 200, 600, false),
        ],
    );
    let corr5 = out5
        .graph
        .as_option()
        .unwrap()
        .correspondences
        .first()
        .expect("mirror_y correspondence");
    let about5 = corr5.about.as_option().expect("automatic about");
    assert_eq!(about5.first, "r_top.XS.s.normal");
    assert_eq!(about5.second, "r_bot.XV.s.normal");
    assert!(
        out5.unpaired.is_empty(),
        "expected zero unpaired contacts, got: {:?}",
        out5.unpaired
    );
    let s_pairs5: BTreeSet<(&str, &str)> = out5
        .cell_pin_pairs
        .iter()
        .flat_map(|c| c.pins.iter())
        .map(|p| (p.first.as_str(), p.second.as_str()))
        .filter(|(a, b)| a.contains(".s.") || b.contains(".s."))
        .collect();
    assert_eq!(
        s_pairs5,
        BTreeSet::from([
            ("r_top.XS.s.normal", "r_bot.XV.s.normal"),
            ("r_top.XS.s.bus", "r_bot.XV.s.bus"),
        ])
    );

    // 6. Filtered `over` symmetry must require a one-to-one bijection between
    //    the two columns' contact sets regardless of `columns = {a: b}` vs
    //    `{b: a}` direction.
    let over_doc = |cols: &str| {
        format!(
            r#"layout(
    frames = [
        frame(
            columns = [
                left_end(r_top, r_bot),
                a := column("vss", layer = "m5", over = contact_set(r_top, "vss", only_sites = ["normal", "bus"])),
                b := column("vss", layer = "m5", over = contact_set(r_bot, "vss", only_sites = ["normal", "bus"])),
                right_end(r_top, r_bot),
            ],
            rows = [
                t_top := track(
                    wire("vss", end(), [contacts(r_top, "vss", only_sites = ["normal", "bus"]), via(a)], contacts(r_top, "vss", only_sites = ["solo"]), end(), layer = "m4"),
                ),
                r_top := cells("XS"),
                r_bot := cells("XV"),
                t_bot := track(
                    wire("vss", end(), [contacts(r_bot, "vss", only_sites = ["normal", "bus"]), via(b)], contacts(r_bot, "vss", only_sites = ["solo"]), end(), layer = "m4"),
                ),
            ],
            symmetry = [
                mirror_y(columns = {cols}),
            ],
        ),
    ],
)
"#
        )
    };
    let top_over = &[
        ("normal", 200, 1000, 4000, 4400, false),
        ("bus", 200, 1000, 4800, 5200, true),
        ("solo", 1600, 2400, 4400, 4800, false),
    ];
    let bot_over_mismatched = &[
        ("normal", 200, 1000, 1000, 1400, false),
        ("bus", 400, 1200, 200, 600, true),
        ("solo", 1600, 2400, 600, 1000, false),
    ];
    for cols in ["{a: b}", "{b: a}"] {
        let errs = run_case_result(&over_doc(cols), top_over, bot_over_mismatched).expect_err(
            &format!("non-bijective over with columns = {cols} must fail"),
        );
        assert!(
            errs.iter()
                .any(|m| m.contains("don't stand at each other's mirror places")),
            "expected mirror-place refusal for columns = {cols}, got: {errs:?}"
        );
    }
    let bot_over_matched = &[
        ("normal", 200, 1000, 1000, 1400, false),
        ("bus", 200, 1000, 200, 600, true),
        ("solo", 1600, 2400, 600, 1000, false),
    ];
    for cols in ["{a: b}", "{b: a}"] {
        run_case(&over_doc(cols), top_over, bot_over_matched);
    }
}

#[test]
fn stick_expansion_whole_forwards_through_private_subcell_and_rejects_broken_chain() {
    use buffa::{EnumValue, MessageField};
    use expansion_rust_proto::ledare::stick::authored_access_leaf;
    use physical_interface_rust_proto::ledare::{Axis, WholeForwardRequirement};
    use placed_rust_proto::ledare::rows::{
        Anchor, Contact, Object, PlacedInstance, PlacedLandmark, PlacedPort, Row,
        contact::Kind as ContactKind,
    };

    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let mut package = Package::decode_from_slice(&runfile("FIXTURE_CIRCUIT")).unwrap();
    for module in &mut package.modules {
        if module.name == package.top
            && let Some(circuit_rust_proto::ledare::module::Body::Netlist(netlist)) =
                &mut module.body
        {
            netlist.devices.clear();
            netlist
                .instances
                .retain(|i| matches!(i.name.as_str(), "X1" | "X2"));
            netlist.intents.clear();
        }
    }
    let circuit = package.encode_to_vec();
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();

    // Parent layout places private subcell `wrap_sub()` (which owns schematic instance `X1`)
    // alongside direct instance `X2`, forwarding `X1.a` across `wrap_sub` and wiring `vdd`
    // locally without breaking the whole-forward chain, plus using `landmark_of(w_row, "sig")`
    // in `align_lines` and `contact_set(w_row, "vss", only_sites = ["main"])` in `port(...)`.
    let diagram = r#"def wrap_sub():
    return layout(
        interface = interface(
            ports = [
                forward("X1.a"),
                forward("X1.vdd"),
                port("mid", site("X1.y")),
                port("vss", sites = {"main": site("X1.vss"), "aux": vss_aux}, optional_sites = ["aux"]),
            ],
            landmarks = {"sig": landmark_of("X1", "sig")},
        ),
        frames = [
            frame(
                columns = [
                    left_end(s1),
                    vss_aux := column("vss", layer = "m3", to = "bottom"),
                    right_end(s1),
                ],
                rows = [
                    s1 := cells(
                        "X1",
                        above = [
                            t_vss := track(wire("vss", contacts(s1, "vss"), vss_aux, layer = "m3")),
                        ],
                    ),
                ],
            ),
        ],
    )

layout(
    interface = interface(
        ports = [
            forward("X1.a"),
            forward("X1.vdd"),
            port("mid", contact_set(w_row, "mid")),
            port("vss", contact_set(w_row, "vss", only_sites = ["main"])),
            port("inn", p_inn),
            port("inp", p_inp),
            port("outn", p_outn),
            port("outp", p_outp),
        ],
        landmarks = {"outer_sig": landmark_of(w_row, "sig")},
    ),
    frames = [
        frame(
            columns = [
                left_end(w_row),
                right_end(w_row),
            ],
            rows = [
                w_row := cells(
                    wrap_sub(),
                    above = [
                        t_vdd := track(wire("vdd", contacts(w_row, "vdd"), layer = "m4", to = "left")),
                    ],
                ),
            ],
        ),
        frame(
            columns = [
                left_end(r2),
                right_end(r2),
                p_inn := column("inn", layer = "m3", to = ["top", "bottom"]),
                p_inp := column("inp", layer = "m3", to = ["top", "bottom"]),
                p_outn := column("outn", layer = "m3", to = ["top", "bottom"]),
                p_outp := column("outp", layer = "m3", to = ["top", "bottom"]),
            ],
            rows = [
                r2 := cells("X2"),
            ],
        ),
    ],
    statements = [
        align_lines(landmark_of(w_row, "sig"), landmark_of("X2", "sig")),
    ],
)
"#;

    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
    let doc = read(diagram, &schema).expect("diagram parses");
    let params = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let values = evaluate(&doc, &params, pdk.clone()).expect("evaluates");
    let sw = switches(&doc, &params, pdk);
    let variant = resolve(&doc, &sw, &values, &facts).expect("resolves");

    // 1. Verify declarations resolve `landmark_of(w_row, "sig")` to instance `wrap_sub`.
    let decls =
        crate::declarations::declarations(&variant, "test.stk", diagram).expect("declarations");
    assert_eq!(decls.align_links.len(), 1);
    let a = decls.align_links[0].anchor.as_option().unwrap();
    let b = decls.align_links[0].ref_anchor.as_option().unwrap();
    assert!(
        (a.instance == "wrap_sub" && b.instance == "X2")
            || (a.instance == "X2" && b.instance == "wrap_sub"),
        "expected align_lines between wrap_sub and X2: a={a:?}, b={b:?}"
    );

    // 2. Synthesize placed rows for `w_row` (checked private subcell `wrap_sub`) and `r2` (`X2`),
    //    and verify expansion emits `AuthoredWholeForward` for `bias` (`X1.a`) and `vdd` (`X1.vdd`)
    //    targeting placed contact on `wrap_sub`, plus exact-1-site `contact_set` for `vss`.
    let mk_shape = |layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64| {
        MessageField::some(cell_rust_proto::ledare::Shape {
            layer: layer.into(),
            net: net.into(),
            rect: MessageField::some(cell_rust_proto::ledare::Rect {
                x0,
                y0,
                x1,
                y1,
                ..Default::default()
            }),
            ..Default::default()
        })
    };
    let build_rows = |vdd_whole_forward: bool| -> Rows {
        let mut rows = Rows::default();
        rows.rows.push(Row {
            name: "w_row".into(),
            frame: "frame_0".into(),
            offset: 0,
            placed_instances: vec![PlacedInstance {
                instance: "wrap_sub".into(),
                checked: true,
                is_subcell: true,
                landmarks: vec![PlacedLandmark {
                    name: "sig".into(),
                    axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
                    coordinate_quarter_nm: 4000,
                    ..Default::default()
                }],
                ports: vec![
                    PlacedPort {
                        name: "bias".into(),
                        parent_net: "bias".into(),
                        single_unnamed_site: true,
                        contacts: vec!["w_row.wrap_sub.bias".into()],
                        whole_forward: MessageField::some(WholeForwardRequirement {
                            instance: "X1".into(),
                            child_port: "a".into(),
                            site_keys: vec![String::new()],
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    PlacedPort {
                        name: "vdd".into(),
                        parent_net: "vdd".into(),
                        single_unnamed_site: true,
                        contacts: vec!["w_row.wrap_sub.vdd".into()],
                        whole_forward: if vdd_whole_forward {
                            MessageField::some(WholeForwardRequirement {
                                instance: "X1".into(),
                                child_port: "vdd".into(),
                                site_keys: vec![String::new()],
                                ..Default::default()
                            })
                        } else {
                            MessageField::none()
                        },
                        ..Default::default()
                    },
                    PlacedPort {
                        name: "mid".into(),
                        parent_net: "mid".into(),
                        single_unnamed_site: true,
                        contacts: vec!["w_row.wrap_sub.mid".into()],
                        ..Default::default()
                    },
                    PlacedPort {
                        name: "vss".into(),
                        parent_net: "vss".into(),
                        single_unnamed_site: false,
                        contacts: vec![
                            "w_row.wrap_sub.vss.main".into(),
                            "w_row.wrap_sub.vss.aux".into(),
                        ],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            contacts: vec![
                Contact {
                    name: "w_row.wrap_sub.bias".into(),
                    kind: EnumValue::from(ContactKind::TERMINAL),
                    device: "wrap_sub".into(),
                    terminal: "bias".into(),
                    checked_site: true,
                    site_region: MessageField::some(
                        physical_interface_rust_proto::ledare::CanonicalRegion {
                            slabs: vec![physical_interface_rust_proto::ledare::RegionSlab {
                                x0: 0,
                                x1: 200,
                                y_intervals: vec![
                                    physical_interface_rust_proto::ledare::YInterval {
                                        y0: 100,
                                        y1: 300,
                                        ..Default::default()
                                    },
                                ],
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                    ),
                    shape: mk_shape("m3", "bias", 0, 100, 200, 300),
                    ..Default::default()
                },
                Contact {
                    name: "w_row.wrap_sub.vdd".into(),
                    kind: EnumValue::from(ContactKind::TERMINAL),
                    device: "wrap_sub".into(),
                    terminal: "vdd".into(),
                    checked_site: true,
                    site_region: MessageField::some(
                        physical_interface_rust_proto::ledare::CanonicalRegion {
                            slabs: vec![physical_interface_rust_proto::ledare::RegionSlab {
                                x0: 300,
                                x1: 500,
                                y_intervals: vec![
                                    physical_interface_rust_proto::ledare::YInterval {
                                        y0: 100,
                                        y1: 300,
                                        ..Default::default()
                                    },
                                ],
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                    ),
                    shape: mk_shape("m3", "vdd", 300, 100, 500, 300),
                    ..Default::default()
                },
                Contact {
                    name: "w_row.wrap_sub.mid".into(),
                    kind: EnumValue::from(ContactKind::TERMINAL),
                    device: "wrap_sub".into(),
                    terminal: "mid".into(),
                    checked_site: true,
                    site_region: MessageField::some(
                        physical_interface_rust_proto::ledare::CanonicalRegion {
                            slabs: vec![physical_interface_rust_proto::ledare::RegionSlab {
                                x0: 600,
                                x1: 800,
                                y_intervals: vec![
                                    physical_interface_rust_proto::ledare::YInterval {
                                        y0: 100,
                                        y1: 300,
                                        ..Default::default()
                                    },
                                ],
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                    ),
                    shape: mk_shape("m3", "mid", 600, 100, 800, 300),
                    ..Default::default()
                },
                Contact {
                    name: "w_row.wrap_sub.vss.main".into(),
                    kind: EnumValue::from(ContactKind::TERMINAL),
                    device: "wrap_sub".into(),
                    terminal: "vss".into(),
                    site_key: "main".into(),
                    checked_site: true,
                    site_region: MessageField::some(
                        physical_interface_rust_proto::ledare::CanonicalRegion {
                            slabs: vec![physical_interface_rust_proto::ledare::RegionSlab {
                                x0: 900,
                                x1: 1100,
                                y_intervals: vec![
                                    physical_interface_rust_proto::ledare::YInterval {
                                        y0: 100,
                                        y1: 300,
                                        ..Default::default()
                                    },
                                ],
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                    ),
                    shape: mk_shape("m3", "vss", 900, 100, 1100, 300),
                    ..Default::default()
                },
                Contact {
                    name: "w_row.wrap_sub.vss.aux".into(),
                    kind: EnumValue::from(ContactKind::TERMINAL),
                    device: "wrap_sub".into(),
                    terminal: "vss".into(),
                    site_key: "aux".into(),
                    optional_site: true,
                    checked_site: true,
                    site_region: MessageField::some(
                        physical_interface_rust_proto::ledare::CanonicalRegion {
                            slabs: vec![physical_interface_rust_proto::ledare::RegionSlab {
                                x0: 1200,
                                x1: 1400,
                                y_intervals: vec![
                                    physical_interface_rust_proto::ledare::YInterval {
                                        y0: 100,
                                        y1: 300,
                                        ..Default::default()
                                    },
                                ],
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                    ),
                    shape: mk_shape("m3", "vss", 1200, 100, 1400, 300),
                    ..Default::default()
                },
            ],
            ..Default::default()
        });
        rows.rows.push(Row {
            name: "r2".into(),
            frame: "frame_1".into(),
            offset: 0,
            placed_instances: vec![PlacedInstance {
                instance: "X2".into(),
                checked: true,
                is_subcell: false,
                landmarks: vec![PlacedLandmark {
                    name: "sig".into(),
                    axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
                    coordinate_quarter_nm: 4000,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        });
        for row_name in ["w_row", "r2"] {
            rows.objects.push(Object {
                name: format!("row.{row_name}"),
                row: row_name.into(),
                role: EnumValue::from(Role::BOUND),
                rect: MessageField::some(cell_rust_proto::ledare::Rect {
                    x0: 0,
                    y0: 0,
                    x1: 2000,
                    y1: 2000,
                    ..Default::default()
                }),
                ..Default::default()
            });
            rows.anchors.push(Anchor {
                name: format!("row.{row_name}"),
                row: row_name.into(),
                ..Default::default()
            });
        }
        rows
    };

    let messages = |ds: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        ds.into_iter().map(|d| d.message).collect()
    };
    let ok_rows = build_rows(true);
    let exp = super::expand_freeing(&variant, &ok_rows, &facts, &super::Free::Nothing)
        .map_err(messages)
        .expect("whole-forward through private subcell must expand cleanly");
    let authored = exp
        .authored_interface
        .as_option()
        .expect("authored_interface");
    let bias_port = authored
        .ports
        .iter()
        .find(|p| p.name == "bias")
        .expect("bias");
    let wf = bias_port.whole_forward.as_option().expect("whole_forward");
    assert_eq!((wf.instance.as_str(), wf.child_port.as_str()), ("X1", "a"));
    let Some(authored_access_leaf::Kind::ChildSite(cs)) = &bias_port.sites[0].leaves[0].kind else {
        panic!("expected ChildSite leaf");
    };
    assert_eq!(cs.instance, "wrap_sub");
    assert_eq!(cs.child_port, "bias");
    assert_eq!(cs.contact, "w_row.wrap_sub.bias");

    let vss_port = authored
        .ports
        .iter()
        .find(|p| p.name == "vss")
        .expect("vss");
    assert_eq!(vss_port.sites.len(), 1);
    let Some(authored_access_leaf::Kind::ChildSite(vss_cs)) = &vss_port.sites[0].leaves[0].kind
    else {
        panic!("expected ChildSite leaf for vss");
    };
    assert_eq!(vss_cs.contact, "w_row.wrap_sub.vss.main");

    // 3. If the placed private subcell drops `whole_forward` on `vdd`, expansion rejects it
    //    naming `wrap_sub` and `w_row`.
    let broken_rows = build_rows(false);
    let errs = super::expand_freeing(&variant, &broken_rows, &facts, &super::Free::Nothing)
        .map_err(messages)
        .expect_err("missing whole_forward on placed private subcell must fail expansion");
    let joined = errs.join("\n");
    assert!(
        joined.contains("wrap_sub") && joined.contains("breaks the whole-forward chain"),
        "{joined}"
    );
}

#[test]
fn stick_align_lines_private_contact_set_lowers_structured_filter_and_disjoint_meets_resolve() {
    use buffa::{EnumValue, MessageField};
    use placed_rust_proto::ledare::rows::{
        Anchor, Contact, Object, PlacedInstance, PlacedPort, Row, contact::Kind as ContactKind,
    };
    use placement_rust_proto::ledare::rows::{align_anchor, pin_set};

    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let mut package = Package::decode_from_slice(&runfile("FIXTURE_CIRCUIT")).unwrap();
    for module in &mut package.modules {
        if module.name == package.top
            && let Some(circuit_rust_proto::ledare::module::Body::Netlist(netlist)) =
                &mut module.body
        {
            netlist.devices.clear();
            netlist
                .instances
                .retain(|i| matches!(i.name.as_str(), "X1" | "X2"));
            netlist.intents.clear();
        }
    }
    let circuit = package.encode_to_vec();
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();

    // 1. Verify `align_lines(midline(contact_set(r_mid, ...)), ...)` lowers BOTH
    //    unfiltered default and `without_sites` to structured `AlignAnchor::CONTACT_SET`
    //    carrying the `PinSet` filter rather than a lossy empty string site key.
    let align_doc = |cs_expr: &str| {
        format!(
            r#"def mid_sub():
    return layout(
        interface = interface(
            ports = [
                forward("X1.a"),
                port("mid", site("X1.y")),
                port(
                    "vdd",
                    sites = {{"bus": vdd_bus, "left": vdd_l, "right": vdd_r}},
                    optional_sites = ["left", "right"],
                ),
                port("vss", site("X1.vss")),
            ],
        ),
        frames = [
            frame(
                columns = [
                    left_end(s1),
                    vdd_l := column("vdd", layer = "m3", to = "top"),
                    vdd_r := column("vdd", layer = "m3", to = "top"),
                    right_end(s1),
                ],
                rows = [
                    s1 := cells(
                        "X1",
                        above = [
                            t_vdd := track(vdd_bus := wire("vdd", contacts(s1, "vdd"), vdd_l, vdd_r, layer = "m4")),
                        ],
                    ),
                ],
            ),
        ],
    )

layout(
    interface = interface(
        ports = [
            forward("X1.a"),
            port("mid", contact_set(r_mid, "mid")),
            port("vdd", contact_set(r_mid, "vdd")),
            port("vss", contact_set(r_mid, "vss")),
            port("inn", p_inn),
            port("inp", p_inp),
            port("outn", p_outn),
            port("outp", p_outp),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(r_mid),
                right_end(r_mid),
            ],
            rows = [
                r_mid := cells(mid_sub()),
            ],
        ),
        frame(
            columns = [
                left_end(r2),
                right_end(r2),
                p_inn := column("inn", layer = "m3", to = ["top", "bottom"]),
                p_inp := column("inp", layer = "m3", to = ["top", "bottom"]),
                p_outn := column("outn", layer = "m3", to = ["top", "bottom"]),
                p_outp := column("outp", layer = "m3", to = ["top", "bottom"]),
            ],
            rows = [
                r2 := cells("X2"),
            ],
        ),
    ],
    statements = [
        align_lines(midline({cs_expr}), landmark_of("X2", "sig")),
    ],
)
"#
        )
    };

    let parse_variant = |src: &str| {
        let pdk = Pdk::new("gf180mcuD");
        let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
        let doc = read(src, &schema).unwrap_or_else(|e| panic!("read failed: {e:?}"));
        let params = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
        let values = evaluate(&doc, &params, pdk.clone()).expect("evaluates");
        let sw = switches(&doc, &params, pdk);
        resolve(&doc, &sw, &values, &facts).unwrap_or_else(|e| panic!("resolve failed: {e:?}"))
    };

    let v_default = parse_variant(&align_doc(r#"contact_set(r_mid, "vdd")"#));
    let decl_default = crate::declarations::declarations(&v_default, "align_default.stk", "")
        .unwrap_or_else(|e| panic!("default contact_set align_lines must lower cleanly: {e:?}"));
    assert_eq!(decl_default.align_links.len(), 1);
    let ref_anchor = decl_default.align_links[0]
        .ref_anchor
        .as_option()
        .expect("ref_anchor");
    assert_eq!(
        ref_anchor.kind.as_known(),
        Some(align_anchor::Kind::CONTACT_SET)
    );
    let ps_default = ref_anchor
        .contact_set
        .as_option()
        .expect("structured PinSet on CONTACT_SET anchor");
    assert_eq!(ps_default.row, "r_mid");
    assert_eq!(ps_default.net, "vdd");
    assert!(ps_default.filter.is_none());

    let v_without = parse_variant(&align_doc(
        r#"contact_set(r_mid, "vdd", without_sites = ["left"])"#,
    ));
    let decl_without = crate::declarations::declarations(&v_without, "align_without.stk", "")
        .unwrap_or_else(|e| {
            panic!("without_sites contact_set align_lines must lower cleanly: {e:?}")
        });
    let ref_anchor_w = decl_without.align_links[0]
        .ref_anchor
        .as_option()
        .expect("ref_anchor");
    assert_eq!(
        ref_anchor_w.kind.as_known(),
        Some(align_anchor::Kind::CONTACT_SET)
    );
    let ps_without = ref_anchor_w
        .contact_set
        .as_option()
        .expect("structured PinSet on without_sites anchor");
    assert_eq!(ps_without.row, "r_mid");
    assert_eq!(ps_without.net, "vdd");
    assert!(matches!(
        &ps_without.filter,
        Some(pin_set::Filter::WithoutSites(list)) if list.sites == vec!["left"]
    ));

    // 2. Verify Stick expansion accepts disjoint private-site meets (`only_sites = ["pos"]` and
    //    `only_sites = ["neg"]`) and rejects overlapping private-site meets on resolved sites.
    let meet_doc = |meets_block: &str| {
        format!(
            r#"def cut_a():
    return layout(
        interface = interface(
            ports = [
                forward("X1.a"),
                port("mid", site("X1.y")),
                port("vdd", sites = {{"pos": v_pos, "mid": v_mid, "neg": v_neg}}),
                port("vss", site("X1.vss")),
            ],
        ),
        frames = [
            frame(
                columns = [
                    left_end(s1),
                    v_pos := column("vdd", layer = "m3", to = "bottom"),
                    v_mid := column("vdd", layer = "m3", to = "bottom"),
                    v_neg := column("vdd", layer = "m3", to = "bottom"),
                    right_end(s1),
                ],
                rows = [
                    s1 := cells(
                        "X1",
                        above = [
                            t1 := track(wire("vdd", contacts(s1, "vdd"), v_pos, v_mid, v_neg, layer = "m4")),
                        ],
                    ),
                ],
            ),
        ],
    )

def cut_b():
    return layout(
        interface = interface(
            ports = [
                port("mid", site("X2.a")),
                port("vdd", sites = {{"pos": v_pos, "mid": v_mid, "neg": v_neg}}),
                port("vss", site("X2.vss")),
            ],
        ),
        frames = [
            frame(
                columns = [
                    left_end(s2),
                    v_pos := column("vdd", layer = "m3", to = "top"),
                    v_mid := column("vdd", layer = "m3", to = "top"),
                    v_neg := column("vdd", layer = "m3", to = "top"),
                    right_end(s2),
                ],
                rows = [
                    s2 := cells(
                        "X2",
                        above = [
                            t2 := track(wire("vdd", contacts(s2, "vdd"), v_pos, v_mid, v_neg, layer = "m4")),
                        ],
                    ),
                ],
            ),
        ],
    )

layout(
    interface = interface(
        ports = [
            forward("X1.a"),
            port("mid", contact_set(r_a, "mid")),
            port("vdd", contact_set(r_a, "vdd", only_sites = ["pos"])),
            port("vss", contact_set(r_a, "vss")),
            port("inn", p_inn),
            port("inp", p_inp),
            port("outn", p_outn),
            port("outp", p_outp),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(r_a, r_b),
                right_end(r_a, r_b),
                p_inn := column("inn", layer = "m3", to = ["top", "bottom"]),
                p_inp := column("inp", layer = "m3", to = ["top", "bottom"]),
                p_outn := column("outn", layer = "m3", to = ["top", "bottom"]),
                p_outp := column("outp", layer = "m3", to = ["top", "bottom"]),
            ],
            rows = [
                r_a := cells(cut_a()),
                r_b := cells(cut_b()),
            ],
        ),
    ],
    statements = [
        exact_gap(r_a, r_b, 0),
{meets_block}    ],
)
"#
        )
    };

    let make_meet_rows = || -> placed_rust_proto::ledare::rows::Rows {
        use cell_rust_proto::ledare::Shape;
        use physical_interface_rust_proto::ledare::WholeForwardRequirement;
        use placed_rust_proto::ledare::rows::object::Role;

        let shape_of = |net: &str, x0: i64, y0: i64, x1: i64, y1: i64| Shape {
            layer: "m3".into(),
            net: net.into(),
            rect: MessageField::some(cell_rust_proto::ledare::Rect {
                x0,
                y0,
                x1,
                y1,
                ..Default::default()
            }),
            ..Default::default()
        };
        let make_site_contact =
            |row: &str, dev: &str, net: &str, key: &str, x0: i64, y0: i64, x1: i64, y1: i64| {
                let name = if key.is_empty() {
                    format!("{row}.{dev}.{net}")
                } else {
                    format!("{row}.{dev}.{net}.{key}")
                };
                Contact {
                    name,
                    kind: EnumValue::from(ContactKind::TERMINAL),
                    device: dev.into(),
                    terminal: net.into(),
                    site_key: key.into(),
                    checked_site: true,
                    site_region: MessageField::some(
                        physical_interface_rust_proto::ledare::CanonicalRegion {
                            slabs: vec![physical_interface_rust_proto::ledare::RegionSlab {
                                x0,
                                x1,
                                y_intervals: vec![
                                    physical_interface_rust_proto::ledare::YInterval {
                                        y0,
                                        y1,
                                        ..Default::default()
                                    },
                                ],
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                    ),
                    shape: MessageField::some(shape_of(net, x0, y0, x1, y1)),
                    ..Default::default()
                }
            };
        let mut rows = placed_rust_proto::ledare::rows::Rows::default();
        rows.rows.push(Row {
            name: "r_a".into(),
            placed_instances: vec![PlacedInstance {
                instance: "cut_a".into(),
                checked: true,
                is_subcell: true,
                ports: vec![
                    PlacedPort {
                        name: "bias".into(),
                        parent_net: "bias".into(),
                        single_unnamed_site: true,
                        contacts: vec!["r_a.cut_a.bias".into()],
                        whole_forward: MessageField::some(WholeForwardRequirement {
                            instance: "X1".into(),
                            child_port: "a".into(),
                            site_keys: vec![String::new()],
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    PlacedPort {
                        name: "mid".into(),
                        parent_net: "mid".into(),
                        single_unnamed_site: true,
                        contacts: vec!["r_a.cut_a.mid".into()],
                        ..Default::default()
                    },
                    PlacedPort {
                        name: "vdd".into(),
                        parent_net: "vdd".into(),
                        single_unnamed_site: false,
                        contacts: vec![
                            "r_a.cut_a.vdd.pos".into(),
                            "r_a.cut_a.vdd.mid".into(),
                            "r_a.cut_a.vdd.neg".into(),
                        ],
                        ..Default::default()
                    },
                    PlacedPort {
                        name: "vss".into(),
                        parent_net: "vss".into(),
                        single_unnamed_site: true,
                        contacts: vec!["r_a.cut_a.vss".into()],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            contacts: vec![
                make_site_contact("r_a", "cut_a", "bias", "", 100, 1000, 300, 1200),
                make_site_contact("r_a", "cut_a", "mid", "", 400, 1000, 600, 1200),
                make_site_contact("r_a", "cut_a", "vdd", "pos", 700, 1000, 900, 1200),
                make_site_contact("r_a", "cut_a", "vdd", "mid", 1000, 1000, 1200, 1200),
                make_site_contact("r_a", "cut_a", "vdd", "neg", 1300, 1000, 1500, 1200),
                make_site_contact("r_a", "cut_a", "vss", "", 1600, 1000, 1800, 1200),
            ],
            ..Default::default()
        });
        rows.rows.push(Row {
            name: "r_b".into(),
            placed_instances: vec![PlacedInstance {
                instance: "cut_b".into(),
                checked: true,
                is_subcell: true,
                ports: vec![
                    PlacedPort {
                        name: "vdd".into(),
                        parent_net: "vdd".into(),
                        single_unnamed_site: false,
                        contacts: vec![
                            "r_b.cut_b.vdd.pos".into(),
                            "r_b.cut_b.vdd.mid".into(),
                            "r_b.cut_b.vdd.neg".into(),
                        ],
                        ..Default::default()
                    },
                    PlacedPort {
                        name: "vss".into(),
                        parent_net: "vss".into(),
                        single_unnamed_site: true,
                        contacts: vec!["r_b.cut_b.vss".into()],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            contacts: vec![
                make_site_contact("r_b", "cut_b", "vdd", "pos", 700, 800, 900, 1000),
                make_site_contact("r_b", "cut_b", "vdd", "mid", 1000, 800, 1200, 1000),
                make_site_contact("r_b", "cut_b", "vdd", "neg", 1300, 800, 1500, 1000),
                make_site_contact("r_b", "cut_b", "vss", "", 1600, 800, 1800, 1000),
            ],
            ..Default::default()
        });
        for row_name in ["r_a", "r_b"] {
            rows.objects.push(Object {
                name: format!("row.{row_name}"),
                row: row_name.into(),
                role: EnumValue::from(Role::BOUND),
                rect: MessageField::some(cell_rust_proto::ledare::Rect {
                    x0: 0,
                    y0: 0,
                    x1: 2000,
                    y1: 2000,
                    ..Default::default()
                }),
                ..Default::default()
            });
            rows.anchors.push(Anchor {
                name: format!("row.{row_name}"),
                row: row_name.into(),
                ..Default::default()
            });
        }
        rows
    };

    let messages = |ds: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        ds.into_iter().map(|d| d.message).collect()
    };

    let disjoint_variant = parse_variant(&meet_doc(
        r#"        meet(contact_set(r_a, "vdd", only_sites = ["pos"]), contact_set(r_b, "vdd", only_sites = ["pos"])),
        meet(contact_set(r_a, "vdd", only_sites = ["neg"]), contact_set(r_b, "vdd", only_sites = ["neg"])),
"#,
    ));
    let expanded_ok = super::expand_freeing(
        &disjoint_variant,
        &make_meet_rows(),
        &facts,
        &super::Free::Nothing,
    )
    .map_err(messages)
    .expect("disjoint private-site meets must expand cleanly");
    assert_eq!(expanded_ok.meets.len(), 2);
    assert_eq!(expanded_ok.meets[0].a, vec!["r_a.cut_a.vdd.pos"]);
    assert_eq!(expanded_ok.meets[1].a, vec!["r_a.cut_a.vdd.neg"]);

    let overlap_variant = parse_variant(&meet_doc(
        r#"        meet(contact_set(r_a, "vdd", only_sites = ["pos", "mid"]), contact_set(r_b, "vdd", only_sites = ["pos", "mid"])),
        meet(contact_set(r_a, "vdd", only_sites = ["mid", "neg"]), contact_set(r_b, "vdd", only_sites = ["mid", "neg"])),
"#,
    ));
    let overlap_errs = super::expand_freeing(
        &overlap_variant,
        &make_meet_rows(),
        &facts,
        &super::Free::Nothing,
    )
    .map_err(messages)
    .expect_err("overlapping private-site meets must fail on resolved site");
    let joined = overlap_errs.join("\n");
    assert!(
        joined.contains("r_a.cut_a.vdd.mid") && joined.contains("already participates in"),
        "{joined}"
    );
}

#[test]
fn stick_align_lines_contact_set_lowers_inner_and_outer_parts() {
    use placement_rust_proto::ledare::rows::{align_anchor, contact_part};

    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();

    let parse_and_declare = |doc: &str| {
        let document = read(doc, &schema).unwrap();
        let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
        let sw = switches(&document, &parameters, pdk.clone());
        let variant = resolve(&document, &sw, &values, &facts).unwrap();
        let decls = crate::declarations(&variant, "test.stk", doc).unwrap();
        (variant, decls)
    };

    let doc = r#"
layout(
    frames = [
        frame(
            columns = [left_end(r_l), right_end(r_l)],
            rows = [
                r_l := cells("XS | XV", mirrored = ["XV"]),
            ],
        ),
        frame(
            columns = [left_end(m1, r_tap), right_end(m1, r_tap)],
            rows = [
                m1 := row("M0", sd = "down"),
                r_tap := rail("vss", contacts(m1, "vss")),
            ],
        ),
    ],
    statements = [
        align_lines(midline(inner(contact_set(left(r_l), "vss"), 99)), midline(r_tap)),
    ],
)
"#;
    let (_variant, decls) = parse_and_declare(doc);
    assert_eq!(decls.align_links.len(), 1);
    let ref_anchor = decls.align_links[0]
        .ref_anchor
        .as_option()
        .expect("ref_anchor");
    assert_eq!(
        ref_anchor.kind.as_known(),
        Some(align_anchor::Kind::CONTACT_SET)
    );
    assert_eq!(ref_anchor.contact_parts.len(), 1);
    assert_eq!(
        ref_anchor.contact_parts[0].end.as_known(),
        Some(contact_part::End::INNER)
    );
    assert_eq!(ref_anchor.contact_parts[0].count, 99);

    // Distinct `inner` vs `outer` anchors on the same row/half/net must NOT merge
    // unrelated rails in `aligned_rail_groups()`.
    let distinct_doc = r#"
layout(
    frames = [
        frame(
            columns = [left_end(r_l), right_end(r_l)],
            rows = [
                r_l := cells("XS | XV", mirrored = ["XV"]),
            ],
        ),
        frame(
            columns = [left_end(m1, r_tap1), right_end(m1, r_tap1)],
            rows = [
                m1 := row("M0", sd = "down"),
                r_tap1 := rail("vss", contacts(m1, "vss")),
            ],
        ),
        frame(
            columns = [left_end(m2, r_tap2), right_end(m2, r_tap2)],
            rows = [
                m2 := row("M0", sd = "down"),
                r_tap2 := rail("vss", contacts(m2, "vss")),
            ],
        ),
    ],
    statements = [
        align_lines(midline(inner(contact_set(left(r_l), "vss"))), midline(r_tap1)),
        align_lines(midline(outer(contact_set(left(r_l), "vss"))), midline(r_tap2)),
    ],
)
"#;
    let distinct_document = read(distinct_doc, &schema).unwrap();
    let distinct_values = evaluate(&distinct_document, &parameters, pdk.clone()).unwrap();
    let distinct_sw = switches(&distinct_document, &parameters, pdk);
    let distinct_variant =
        resolve(&distinct_document, &distinct_sw, &distinct_values, &facts).unwrap();
    assert!(
        distinct_variant.aligned_rail_groups().is_empty(),
        "inner(...) and outer(...) on the same contact_set must stay distinct in \
         aligned_rail_groups"
    );
    let distinct_errs = crate::declarations(&distinct_variant, "test.stk", distinct_doc)
        .expect_err("aligning one frame on both inner(...) and outer(...) must be refused");
    assert!(
        distinct_errs
            .iter()
            .any(|d| d.message.contains("aligns frame `r_l` on a different line")),
        "{distinct_errs:?}"
    );
}

#[test]
fn checked_upright_continuable_strap_emits_both_end_pins_and_refuses_perpendicular_obstruction() {
    use std::collections::BTreeSet;

    use buffa::{EnumValue, MessageField};
    use circuit_rust_proto::ledare::port;
    use physical_interface_rust_proto::ledare::{Axis, MatingEnd};
    use placed_rust_proto::ledare::rows::contact::Kind as ContactKind;

    let make_checked_rows = |rows: &mut placed_rust_proto::ledare::rows::Rows| {
        for r in &mut rows.rows {
            for c in &mut r.contacts {
                if c.terminal == "vss" {
                    let rect = c
                        .shape
                        .as_option()
                        .and_then(|s| s.rect.as_option())
                        .cloned()
                        .unwrap_or_default();
                    c.kind = EnumValue::from(ContactKind::TERMINAL);
                    c.upright = false;
                    c.checked_site = true;
                    c.site_region = MessageField::some(
                        physical_interface_rust_proto::ledare::CanonicalRegion {
                            slabs: vec![physical_interface_rust_proto::ledare::RegionSlab {
                                x0: rect.x0,
                                x1: rect.x1,
                                y_intervals: vec![
                                    physical_interface_rust_proto::ledare::YInterval {
                                        y0: rect.y0,
                                        y1: rect.y1,
                                        ..Default::default()
                                    },
                                ],
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                    );
                    c.site_designated_rect = MessageField::some(rect);
                    c.site_designated_orientation = EnumValue::from(Axis::AXIS_VERTICAL);
                    c.site_mating_ends = vec![
                        MatingEnd {
                            side: EnumValue::from(port::Edge::BOTTOM),
                            continuable: true,
                            ..Default::default()
                        },
                        MatingEnd {
                            side: EnumValue::from(port::Edge::TOP),
                            continuable: true,
                            ..Default::default()
                        },
                    ];
                }
            }
        }
    };

    let expand_checked = |text: &str| -> Result<Expanded, Vec<String>> {
        let messages = |ds: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
            ds.into_iter().map(|d| d.message).collect()
        };
        let pool =
            Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
        let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
        let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
        let circuit = runfile("FIXTURE_CIRCUIT");
        let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
            .unwrap()
            .without_port_pin_check();
        let pdk = Pdk::new("gf180mcuD");
        let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).map_err(messages)?;
        let document = read(text, &schema).map_err(messages)?;
        let parameters = DynamicMessage::new_by_name(pool, MESSAGE).unwrap();
        let values = evaluate(&document, &parameters, pdk.clone()).map_err(messages)?;
        let switches = switches(&document, &parameters, pdk);
        let variant = resolve(&document, &switches, &values, &facts).map_err(messages)?;
        let declarations = crate::declarations(&variant, "test.stk", text).map_err(messages)?;
        let mut rows = stick_expansion_testing::placed(
            declarations,
            &Package::decode_from_slice(&circuit).unwrap(),
            &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
            &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
        )
        .map_err(|p| vec![p])?;
        make_checked_rows(&mut rows);
        super::expand_freeing(&variant, &rows, &facts, &super::Free::Nothing).map_err(messages)
    };

    // 1. Flush turned m1 rail continued above and below via `strap("vss", [contacts(stages, "vss", continues = True), up], layer = "m1")`
    //    emits BOTH `.top_end` and `.bottom_end` with `Pin.continues = true` and `Segment.continues = false`!
    let flush_two_way = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower),
                up := column(\"vss\", layer = \"m1\", to = [\"top\", \"bottom\"]),
                c := column(\"mid\", layer = \"m1\", to = [\"top\", \"bottom\"]),
                right_end(upper, lower),
            ],
            rows = [
                upper := cells(\"X1\", turned = {\"X1\": 90}),
                lower := cells(\"X2\", turned = {\"X2\": 90}),
                t := track(wire(\"mid\", c, layer = \"m1\", to = [\"right\"])),
            ],
            straps = [
                strap(\"vss\", [contacts(upper, \"vss\", continues = True), up], layer = \"m1\"),
                strap(\"vss\", [contacts(lower, \"vss\", continues = True), up], layer = \"m1\"),
            ],
        ),
    ],
)
";
    let exp = expand_checked(flush_two_way)
        .unwrap_or_else(|e| panic!("explicit upright checked continuations must expand: {e:?}"));
    closed(&exp);
    let graph = exp.graph.as_option().unwrap();
    let cont_pins: BTreeSet<&str> = graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(graph_rust_proto::ledare::routing::node::Kind::Pin(p)) if p.continues => {
                Some(p.name.as_str())
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        cont_pins,
        BTreeSet::from([
            "up/upper.X1.vss.top_end",
            "up/upper.X1.vss.bottom_end",
            "up/lower.X2.vss.top_end",
            "up/lower.X2.vss.bottom_end",
        ])
    );
    assert!(
        graph.segments.iter().all(|s| !s.continues),
        "explicit Pin.continues must keep Segment.continues = false"
    );
    // `orders.rs` inspects BOTH endpoints of the explicit upright bridge between upper and lower!
    let up_orders: Vec<String> = graph
        .orders
        .iter()
        .filter(|o| o.label == "left_of(up, c)")
        .map(|o| o.items[0].clone())
        .collect();
    assert_eq!(
        up_orders,
        [
            "up/upper.X1.vss.top_end-top",
            "up/lower.X2.vss.top_end-upper.X1.vss.bottom_end",
            "up/lower.X2.vss.bottom_end-bottom",
        ]
    );

    // 2. Without `continues = True`, a checked continuable site MUST NOT auto-continue!
    let plain_checked = flush_two_way.replace(", continues = True", "");
    let exp_plain = expand_checked(&plain_checked).expect("plain landing on checked site expands");
    closed(&exp_plain);
    let g_plain = exp_plain.graph.as_option().unwrap();
    assert!(
        g_plain.nodes.iter().all(|n| !matches!(
            &n.kind,
            Some(graph_rust_proto::ledare::routing::node::Kind::Pin(p)) if p.continues
        )),
        "checked site without continues = True must not emit Pin.continues"
    );
    assert!(
        g_plain.segments.iter().all(|s| !s.continues),
        "checked site without continues = True must not emit Segment.continues"
    );

    // 3. A perpendicular track at the same station obstructs upright departure and is refused!
    let obstructed = "layout(
    frames = [
        frame(
            columns = [
                left_end(stages),
                up := column(\"vss\", layer = \"m1\", to = [\"top\", \"bottom\"]),
                right_end(stages),
            ],
            rows = [
                stages := cells(
                    \"X2\",
                    turned = {\"X2\": 90},
                    above = [
                        t := track(
                            wire(\"vss\", [contacts(stages, \"vss\", continues = True), up], layer = \"m1\", to = [\"left\"]),
                        ),
                    ],
                ),
            ],
        ),
    ],
)
";
    let err = expand_checked(obstructed)
        .expect_err("perpendicular track at same station must fail explicit upright continuation")
        .join("\n");
    assert!(
        err.contains("obstructs upright departure") && err.contains("perpendicular"),
        "{err}"
    );
}

#[test]
fn mirrored_axis_contacts_reject_conflicting_continues_in_either_join_order() {
    use std::collections::BTreeSet;

    use buffa::{EnumValue, MessageField};
    use circuit_rust_proto::ledare::port;
    use physical_interface_rust_proto::ledare::{Axis, MatingEnd};
    use placed_rust_proto::ledare::rows::contact::Kind as ContactKind;

    let expand_abutting_mirrored = |text: &str| -> Result<Expanded, Vec<String>> {
        let messages = |ds: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
            ds.into_iter().map(|d| d.message).collect()
        };
        let pool =
            Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
        let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
        let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
        let circuit = runfile("FIXTURE_CIRCUIT");
        let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
            .unwrap()
            .without_port_pin_check();
        let pdk = Pdk::new("gf180mcuD");
        let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).map_err(messages)?;
        let document = read(text, &schema).map_err(messages)?;
        let parameters = DynamicMessage::new_by_name(pool, MESSAGE).unwrap();
        let values = evaluate(&document, &parameters, pdk.clone()).map_err(messages)?;
        let switches = switches(&document, &parameters, pdk);
        let variant = resolve(&document, &switches, &values, &facts).map_err(messages)?;
        let declarations = crate::declarations(&variant, "test.stk", text).map_err(messages)?;
        let mut rows = stick_expansion_testing::placed(
            declarations,
            &Package::decode_from_slice(&circuit).unwrap(),
            &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
            &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
        )
        .map_err(|p| vec![p])?;
        // Make both abutting mirrored cells' m1 `vss` rails touch x = 0 so both
        // `left(stages)` and `right(stages)` select them across the mirror axis.
        for r in &mut rows.rows {
            for c in &mut r.contacts {
                if c.terminal == "vss" {
                    let mut rect = c
                        .shape
                        .as_option()
                        .and_then(|s| s.rect.as_option())
                        .cloned()
                        .unwrap_or_default();
                    if c.device == "X1" {
                        rect.x1 = 0;
                    } else if c.device == "X2" {
                        rect.x0 = 0;
                    }
                    c.shape.get_or_insert_default().rect = MessageField::some(rect.clone());
                    c.region = MessageField::some(rect.clone());
                    c.kind = EnumValue::from(ContactKind::TERMINAL);
                    c.checked_site = true;
                    c.site_region = MessageField::some(
                        physical_interface_rust_proto::ledare::CanonicalRegion {
                            slabs: vec![physical_interface_rust_proto::ledare::RegionSlab {
                                x0: rect.x0,
                                x1: rect.x1,
                                y_intervals: vec![
                                    physical_interface_rust_proto::ledare::YInterval {
                                        y0: rect.y0,
                                        y1: rect.y1,
                                        ..Default::default()
                                    },
                                ],
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                    );
                    c.site_designated_rect = MessageField::some(rect);
                    c.site_designated_orientation = EnumValue::from(Axis::AXIS_HORIZONTAL);
                    c.site_mating_ends = vec![
                        MatingEnd {
                            side: EnumValue::from(port::Edge::LEFT),
                            continuable: true,
                            ..Default::default()
                        },
                        MatingEnd {
                            side: EnumValue::from(port::Edge::RIGHT),
                            continuable: true,
                            ..Default::default()
                        },
                    ];
                }
            }
        }
        super::expand_freeing(&variant, &rows, &facts, &super::Free::Nothing).map_err(messages)
    };

    let make_doc = |layer: &str, left_cont: bool, right_cont: bool, to_edges: &str| {
        let left_join = if left_cont {
            "contacts(left(stages), \"vss\", continues = True)"
        } else {
            "contacts(left(stages), \"vss\")"
        };
        let right_join = if right_cont {
            "contacts(right(stages), \"vss\", continues = True)"
        } else {
            "contacts(right(stages), \"vss\")"
        };
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(stages),
                right_end(stages),
            ],
            rows = [
                stages := cells(
                    \"X1 | X2\",
                    mirrored = [\"X1\"],
                    above = [
                        t := track(
                            wire(\"vss\", [{left_join}, {right_join}], layer = \"{layer}\"{to_edges}),
                        ),
                    ],
                ),
            ],
        ),
    ],
)
"
        )
    };

    // Conflicting `continues` across mirrored opposite halves must be refused in
    // BOTH join orders, on both m4 and m1.
    for (layer, left_cont, right_cont) in [
        ("m4", false, true),
        ("m4", true, false),
        ("m1", false, true),
        ("m1", true, false),
    ] {
        let doc = make_doc(layer, left_cont, right_cont, "");
        let err = expand_abutting_mirrored(&doc)
            .expect_err(&format!(
                "layer={layer} left={left_cont} right={right_cont} must reject conflicting continues"
            ))
            .join("\n");
        assert!(
            err.contains("continues = True") && err.contains("conflict"),
            "layer={layer} left={left_cont} right={right_cont}: {err}"
        );
    }

    // Both halves requesting `continues = True` on m4 (against m1 strips) must
    // still be rejected for layer mismatch.
    let m4_both = make_doc("m4", true, true, "");
    let err_m4 = expand_abutting_mirrored(&m4_both)
        .expect_err("both halves continues = True on m4 against m1 strips must fail")
        .join("\n");
    assert!(err_m4.contains("m1") && err_m4.contains("m4"), "{err_m4}");

    // Both halves agreeing on `continues = True` on m1 succeeds and emits
    // explicit `Pin.continues = true` end pins without duplicating axis contacts.
    let m1_both = make_doc("m1", true, true, ", to = [\"left\", \"right\"]");
    let exp = expand_abutting_mirrored(&m1_both)
        .unwrap_or_else(|e| panic!("matching continues = True on both halves must succeed: {e:?}"));
    closed(&exp);
    let graph = exp.graph.as_option().unwrap();
    let cont_sources: BTreeSet<&str> = graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(graph_rust_proto::ledare::routing::node::Kind::Pin(p)) if p.continues => {
                Some(p.source.as_str())
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        cont_sources,
        BTreeSet::from(["stages.X1.vss", "stages.X2.vss"])
    );
}

#[test]
fn continued_vertical_strap_exports_individual_pieces_for_whole_and_between_joins() {
    use buffa::{EnumValue, MessageField};
    use cell_rust_proto::ledare::Rect as ProtoRect;
    use circuit_rust_proto::ledare::port;
    use physical_interface_rust_proto::ledare::{Axis, MatingEnd};
    use placed_rust_proto::ledare::rows::contact::Kind as ContactKind;
    use std::collections::BTreeSet;

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let circuit_pkg = Package::decode_from_slice(&circuit).unwrap();
    let pdk_desc = PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap();
    let fixture_cells = Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap();

    for (label, port_expr, outer_continues) in [
        ("whole_continued", "s", true),
        (
            "between_joins_continued",
            "between_joins(s, contact_set(r_top, \"vss\"), contact_set(r_bot, \"vss\"))",
            true,
        ),
        ("whole_ordinary", "s", false),
    ] {
        let outer_flag = if outer_continues {
            ", continues = True"
        } else {
            ""
        };
        let doc = format!(
            "layout(
    interface = interface(
        ports = [
            port(\"bias\", p_bias),
            port(\"inn\", p_inn),
            port(\"inp\", p_inp),
            port(\"mid\", p_mid),
            port(\"outn\", p_outn),
            port(\"outp\", p_outp),
            port(\"vdd\", p_vdd),
            port(\"vss\", {port_expr}),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(r_top, r_mid, r_bot),
                right_end(r_top, r_mid, r_bot),
                p_bias := column(\"bias\", to = [\"top\", \"bottom\"]),
                p_inn := column(\"inn\", to = [\"top\", \"bottom\"]),
                p_inp := column(\"inp\", to = [\"top\", \"bottom\"]),
                p_mid := column(\"mid\", to = [\"top\", \"bottom\"]),
                p_outn := column(\"outn\", to = [\"top\", \"bottom\"]),
                p_outp := column(\"outp\", to = [\"top\", \"bottom\"]),
                p_vdd := column(\"vdd\", to = [\"top\", \"bottom\"]),
            ],
            rows = [
                r_top := cells(\"XS\"),
                r_mid := cells(\"XV\"),
                r_bot := cells(\"XW\"),
            ],
            straps = [
                s := strap(
                    \"vss\",
                    contacts(r_top, \"vss\"{outer_flag}),
                    contacts(r_mid, \"vss\"),
                    contacts(r_bot, \"vss\"{outer_flag}),
                    layer = \"m1\",
                ),
            ],
        ),
    ],
)
"
        );
        let document = read(&doc, &schema).unwrap();
        let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
        let sw = switches(&document, &parameters, pdk.clone());
        let variant = resolve(&document, &sw, &values, &facts).unwrap();
        let declarations = crate::declarations(&variant, "test.stk", &doc).unwrap();
        let mut rows =
            stick_expansion_testing::placed(declarations, &circuit_pkg, &pdk_desc, &fixture_cells)
                .unwrap();

        // Give each stacked row an aligned vertical m1 `vss` strip offering
        // top and bottom continuations at the outer rows (and ordinary m1 at mid).
        let row_y = [
            ("r_top", 4000, 5000),
            ("r_mid", 2000, 3000),
            ("r_bot", 0, 1000),
        ];
        for (row_name, y0, y1) in row_y {
            let row = rows
                .rows
                .iter_mut()
                .find(|r| r.name == row_name)
                .expect("row");
            for c in &mut row.contacts {
                if c.shape.as_option().is_some_and(|s| s.net == "vss") {
                    let rect = ProtoRect {
                        x0: 200,
                        y0,
                        x1: 700,
                        y1,
                        ..Default::default()
                    };
                    if let Some(s) = c.shape.as_option_mut() {
                        s.layer = "m1".into();
                        s.rect = MessageField::some(rect.clone());
                    }
                    c.region = MessageField::some(rect.clone());
                    c.kind = EnumValue::from(ContactKind::TERMINAL);
                    c.checked_site = true;
                    c.site_region = MessageField::some(
                        physical_interface_rust_proto::ledare::CanonicalRegion {
                            slabs: vec![physical_interface_rust_proto::ledare::RegionSlab {
                                x0: rect.x0,
                                x1: rect.x1,
                                y_intervals: vec![
                                    physical_interface_rust_proto::ledare::YInterval {
                                        y0: rect.y0,
                                        y1: rect.y1,
                                        ..Default::default()
                                    },
                                ],
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                    );
                    c.site_designated_rect = MessageField::some(rect);
                    c.site_designated_orientation = EnumValue::from(Axis::AXIS_VERTICAL);
                    c.site_mating_ends = vec![
                        MatingEnd {
                            side: EnumValue::from(port::Edge::TOP),
                            continuable: true,
                            ..Default::default()
                        },
                        MatingEnd {
                            side: EnumValue::from(port::Edge::BOTTOM),
                            continuable: true,
                            ..Default::default()
                        },
                    ];
                }
            }
        }

        let exp = super::expand_freeing(&variant, &rows, &facts, &super::Free::Nothing)
            .map_err(messages)
            .unwrap_or_else(|e| panic!("{label}: expansion failed: {e:?}"));
        let graph = exp.graph.as_option().unwrap();
        let vss_exports: Vec<_> = graph.exports.iter().filter(|e| e.net == "vss").collect();
        if outer_continues {
            assert_eq!(
                vss_exports.len(),
                2,
                "{label}: continued multi-piece strap must export individual pieces, got: \
                 {vss_exports:?}"
            );
            assert!(
                vss_exports.iter().all(|e| e.parts.is_empty()),
                "{label}: continued multi-piece strap must not emit Export.parts: {vss_exports:?}"
            );
        } else {
            assert_eq!(
                vss_exports.len(),
                1,
                "{label}: ordinary multi-piece strap should combine into one Export.parts: \
                 {vss_exports:?}"
            );
            assert_eq!(vss_exports[0].parts.len(), 1);
        }
        let exported_segs: BTreeSet<&str> = vss_exports
            .iter()
            .flat_map(|e| {
                std::iter::once(e.segment.as_str()).chain(e.parts.iter().map(String::as_str))
            })
            .collect();
        assert_eq!(
            exported_segs.len(),
            2,
            "{label}: both vertical pieces exported"
        );
    }
}

#[test]
fn single_join_multi_contact_continued_strap_expands_while_lone_contact_refuses() {
    use buffa::{EnumValue, MessageField};
    use circuit_rust_proto::ledare::port;
    use physical_interface_rust_proto::ledare::{
        Axis, CanonicalRegion, MatingEnd, RegionSlab, YInterval,
    };
    use placed_rust_proto::ledare::rows::contact::Kind as ContactKind;
    use std::collections::BTreeSet;

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let circuit_pkg = Package::decode_from_slice(&circuit).unwrap();
    let pdk_desc = PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap();
    let fixture_cells = Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap();

    let run_strap_case = |cells_spec: &str, vss_expr: &str| {
        let doc = format!(
            "layout(
    interface = interface(
        ports = [
            port(\"bias\", p_bias),
            port(\"inn\", p_inn),
            port(\"inp\", p_inp),
            port(\"mid\", p_mid),
            port(\"outn\", p_outn),
            port(\"outp\", p_outp),
            port(\"vdd\", p_vdd),
            port(\"vss\", {vss_expr}),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(stages),
                right_end(stages),
                p_bias := column(\"bias\", to = [\"top\", \"bottom\"]),
                p_inn := column(\"inn\", to = [\"top\", \"bottom\"]),
                p_inp := column(\"inp\", to = [\"top\", \"bottom\"]),
                p_mid := column(\"mid\", to = [\"top\", \"bottom\"]),
                p_outn := column(\"outn\", to = [\"top\", \"bottom\"]),
                p_outp := column(\"outp\", to = [\"top\", \"bottom\"]),
                p_vdd := column(\"vdd\", to = [\"top\", \"bottom\"]),
            ],
            rows = [
                stages := cells({cells_spec:?}),
            ],
            straps = [
                s := strap(\"vss\", contacts(stages, \"vss\", continues = True), layer = \"m1\"),
            ],
        ),
    ],
)
"
        );
        let document = read(&doc, &schema).unwrap();
        let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
        let sw = switches(&document, &parameters, pdk.clone());
        let variant = resolve(&document, &sw, &values, &facts).unwrap();
        let declarations = crate::declarations(&variant, "test.stk", &doc).unwrap();
        let mut rows =
            stick_expansion_testing::placed(declarations, &circuit_pkg, &pdk_desc, &fixture_cells)
                .unwrap();
        for row in &mut rows.rows {
            if row.name != "stages" {
                continue;
            }
            for c in &mut row.contacts {
                if c.shape.as_option().is_some_and(|s| s.net == "vss") {
                    let rect = c
                        .shape
                        .as_option()
                        .and_then(|s| s.rect.as_option())
                        .cloned()
                        .unwrap_or_default();
                    c.shape.get_or_insert_default().layer = "m1".into();
                    c.region = MessageField::some(rect.clone());
                    c.kind = EnumValue::from(ContactKind::TERMINAL);
                    c.checked_site = true;
                    // Give each site an L-shaped nonrectangular region with the horizontal
                    // strip as its checked designated strip, verifying `lone_pin` passes
                    // `continues = true` through `self.take`.
                    let mid_x = rect.x0 + (rect.x1 - rect.x0) / 2;
                    c.site_region = MessageField::some(CanonicalRegion {
                        slabs: vec![
                            RegionSlab {
                                x0: rect.x0,
                                x1: mid_x,
                                y_intervals: vec![YInterval {
                                    y0: rect.y0,
                                    y1: rect.y1 + 200,
                                    ..Default::default()
                                }],
                                ..Default::default()
                            },
                            RegionSlab {
                                x0: mid_x,
                                x1: rect.x1,
                                y_intervals: vec![YInterval {
                                    y0: rect.y0,
                                    y1: rect.y1,
                                    ..Default::default()
                                }],
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    });
                    c.site_designated_rect = MessageField::some(rect);
                    c.site_designated_orientation = EnumValue::from(Axis::AXIS_HORIZONTAL);
                    c.site_mating_ends = vec![
                        MatingEnd {
                            side: EnumValue::from(port::Edge::LEFT),
                            continuable: true,
                            ..Default::default()
                        },
                        MatingEnd {
                            side: EnumValue::from(port::Edge::RIGHT),
                            continuable: true,
                            ..Default::default()
                        },
                    ];
                }
            }
        }
        super::expand_freeing(&variant, &rows, &facts, &super::Free::Nothing).map_err(messages)
    };

    // Two side-by-side instances selected by one `contacts(stages, "vss", continues = True)`
    // form a valid multi-contact continued horizontal strap, not a lone-terminal strap.
    let exp = run_strap_case("XS XV", "union(site(\"XS.s\"), s, site(\"XV.s\"))")
        .unwrap_or_else(|e| panic!("multi-contact continued strap must expand: {e:?}"));
    let graph = exp.graph.as_option().unwrap();
    let cont_sources: BTreeSet<&str> = graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(graph_rust_proto::ledare::routing::node::Kind::Pin(p)) if p.continues => {
                Some(p.source.as_str())
            }
            _ => None,
        })
        .collect();
    assert_eq!(cont_sources, BTreeSet::from(["stages.XS.s", "stages.XV.s"]));
    assert!(
        graph
            .segments
            .iter()
            .any(|seg| seg.name.starts_with("strap.vss.stages/") && seg.layer == "m1"),
        "expected m1 bridge segment for strap `s`, got: {:?}",
        graph.segments
    );

    // A single contact selected by `contacts(stages, "vss", continues = True)` is a genuine
    // lone-terminal strap and must still be refused.
    let err = run_strap_case("XS", "s")
        .expect_err("lone-terminal strap with continues = True must fail")
        .join("\n");
    assert!(
        err.contains("lone-terminal strap"),
        "expected lone-terminal refusal, got: {err}"
    );
}

#[test]
fn vertical_continued_strap_pairs_branched_sites_by_designated_strip() {
    use buffa::{EnumValue, MessageField};
    use cell_rust_proto::ledare::Rect as ProtoRect;
    use circuit_rust_proto::ledare::port;
    use physical_interface_rust_proto::ledare::{
        Axis, CanonicalRegion, MatingEnd, RegionSlab, YInterval,
    };
    use placed_rust_proto::ledare::rows::contact::Kind as ContactKind;
    use std::collections::BTreeSet;

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let circuit_pkg = Package::decode_from_slice(&circuit).unwrap();
    let pdk_desc = PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap();
    let fixture_cells = Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap();

    let doc = r#"layout(
    interface = interface(
        ports = [
            port("bias", p_bias),
            port("inn", p_inn),
            port("inp", p_inp),
            port("mid", p_mid),
            port("outn", p_outn),
            port("outp", p_outp),
            port("vdd", p_vdd),
            port("vss", s),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(r_top, r_bot),
                right_end(r_top, r_bot),
                p_bias := column("bias", to = ["top", "bottom"]),
                p_inn := column("inn", to = ["top", "bottom"]),
                p_inp := column("inp", to = ["top", "bottom"]),
                p_mid := column("mid", to = ["top", "bottom"]),
                p_outn := column("outn", to = ["top", "bottom"]),
                p_outp := column("outp", to = ["top", "bottom"]),
                p_vdd := column("vdd", to = ["top", "bottom"]),
            ],
            rows = [
                r_top := cells("XS"),
                r_bot := cells("XV"),
            ],
            straps = [
                s := strap(
                    "vss",
                    contacts(r_top, "vss", continues = True),
                    contacts(r_bot, "vss", continues = True),
                    layer = "m3",
                ),
            ],
        ),
    ],
)
"#;
    let document = read(doc, &schema).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let sw = switches(&document, &parameters, pdk.clone());
    let variant = resolve(&document, &sw, &values, &facts).unwrap();
    let declarations = crate::declarations(&variant, "test.stk", doc).unwrap();
    let mut rows =
        stick_expansion_testing::placed(declarations, &circuit_pkg, &pdk_desc, &fixture_cells)
            .unwrap();

    // Give each row two aligned, disjoint vertical m3 continuation strips (`left` at x=200..600,
    // `right` at x=1400..1800), with `r_bot`'s `left` site carrying an L-shaped horizontal branch
    // extending underneath `right` (x=200..1600), so its whole-site bounding box overlaps `right`.
    for (row_name, device, y0, y1, branched_left) in [
        ("r_top", "XS", 2000, 3000, false),
        ("r_bot", "XV", 0, 1000, true),
    ] {
        let row = rows
            .rows
            .iter_mut()
            .find(|r| r.name == row_name)
            .expect("row");
        let base = row
            .contacts
            .iter()
            .find(|c| c.device == device && c.terminal == "s")
            .expect("vss contact")
            .clone();
        row.contacts
            .retain(|c| !(c.device == device && c.terminal == "s"));

        for (site_key, strip_x0, strip_x1, has_branch) in [
            ("left", 200, 600, branched_left),
            ("right", 1400, 1800, false),
        ] {
            let mut c = base.clone();
            c.name = format!("{row_name}.{device}.s.{site_key}");
            c.site_key = site_key.into();
            c.kind = EnumValue::from(ContactKind::TERMINAL);
            c.checked_site = true;
            let strip = ProtoRect {
                x0: strip_x0,
                y0,
                x1: strip_x1,
                y1,
                ..Default::default()
            };
            let bbox = if has_branch {
                ProtoRect {
                    x0: strip_x0,
                    y0,
                    x1: 1600,
                    y1,
                    ..Default::default()
                }
            } else {
                strip.clone()
            };
            if let Some(s) = c.shape.as_option_mut() {
                s.layer = "m3".into();
                s.rect = MessageField::some(bbox.clone());
            }
            c.region = MessageField::some(bbox);
            c.site_region = MessageField::some(if has_branch {
                CanonicalRegion {
                    slabs: vec![
                        RegionSlab {
                            x0: strip_x0,
                            x1: strip_x1,
                            y_intervals: vec![YInterval {
                                y0,
                                y1,
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                        RegionSlab {
                            x0: strip_x1,
                            x1: 1600,
                            y_intervals: vec![YInterval {
                                y0,
                                y1: y0 + 200,
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }
            } else {
                CanonicalRegion {
                    slabs: vec![RegionSlab {
                        x0: strip_x0,
                        x1: strip_x1,
                        y_intervals: vec![YInterval {
                            y0,
                            y1,
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                }
            });
            c.site_designated_rect = MessageField::some(strip);
            c.site_designated_orientation = EnumValue::from(Axis::AXIS_VERTICAL);
            c.site_mating_ends = vec![
                MatingEnd {
                    side: EnumValue::from(port::Edge::TOP),
                    continuable: true,
                    ..Default::default()
                },
                MatingEnd {
                    side: EnumValue::from(port::Edge::BOTTOM),
                    continuable: true,
                    ..Default::default()
                },
            ];
            row.contacts.push(c);
        }
    }

    let exp = super::expand_freeing(&variant, &rows, &facts, &super::Free::Nothing)
        .map_err(messages)
        .unwrap_or_else(|e| panic!("branched vertical continued strap must expand: {e:?}"));
    let graph = exp.graph.as_option().unwrap();
    let strap_segs: BTreeSet<&str> = graph
        .segments
        .iter()
        .filter(|s| s.layer == "m3" && s.name.starts_with("strap."))
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(
        strap_segs.len(),
        2,
        "expected exactly two disjoint vertical continuation pieces (left and right), got: \
         {strap_segs:?}"
    );
    assert!(
        strap_segs
            .iter()
            .any(|n| n.contains(".s.left") && !n.contains(".s.right")),
        "expected left-to-left vertical continuation: {strap_segs:?}"
    );
    assert!(
        strap_segs
            .iter()
            .any(|n| n.contains(".s.right") && !n.contains(".s.left")),
        "expected right-to-right vertical continuation: {strap_segs:?}"
    );
}

#[test]
fn stick_expansion_reaches_segment_alias_canonicalization_and_designated_u_site_midline() {
    use buffa::{EnumValue, MessageField};
    use circuit_rust_proto::ledare::port;
    use lowering_rust_proto::ledare::lowering::{bound_line, line_term};
    use physical_interface_rust_proto::ledare::{
        Axis, CanonicalRegion, MatingEnd, RegionSlab, YInterval,
    };

    let expand_with_u_site = |text: &str| -> Result<Expanded, Vec<String>> {
        let messages = |ds: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
            ds.into_iter().map(|d| d.message).collect()
        };
        let pool =
            Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
        let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
        let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
        let circuit = runfile("FIXTURE_CIRCUIT");
        let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
            .unwrap()
            .without_port_pin_check();
        let pdk = Pdk::new("gf180mcuD");
        let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).map_err(messages)?;
        let document = read(text, &schema).map_err(messages)?;
        let parameters = DynamicMessage::new_by_name(pool, MESSAGE).unwrap();
        let values = evaluate(&document, &parameters, pdk.clone()).map_err(messages)?;
        let switches = switches(&document, &parameters, pdk);
        let variant = resolve(&document, &switches, &values, &facts).map_err(messages)?;
        let declarations = crate::declarations(&variant, "test.stk", text).map_err(messages)?;
        let mut rows = stick_expansion_testing::placed(
            declarations,
            &Package::decode_from_slice(&circuit).unwrap(),
            &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
            &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
        )
        .map_err(|p| vec![p])?;
        // Turn `X1.a` into a checked nonrectangular U-shaped site whose designated strip
        // is the left arm `[x0, x0 + 200] x [y0, y1]` (while its full U bbox is wider).
        for r in &mut rows.rows {
            for c in &mut r.contacts {
                if c.device == "X1" && c.terminal == "a" {
                    let base = c
                        .shape
                        .as_option()
                        .and_then(|s| s.rect.as_option())
                        .cloned()
                        .unwrap_or_default();
                    let arm_x0 = base.x0;
                    let arm_x1 = base.x0 + 200;
                    let right_x0 = base.x0 + 600;
                    let right_x1 = base.x0 + 800;
                    let u_region = CanonicalRegion {
                        slabs: vec![
                            RegionSlab {
                                x0: arm_x0,
                                x1: arm_x1,
                                y_intervals: vec![YInterval {
                                    y0: base.y0,
                                    y1: base.y1,
                                    ..Default::default()
                                }],
                                ..Default::default()
                            },
                            RegionSlab {
                                x0: arm_x1,
                                x1: right_x0,
                                y_intervals: vec![YInterval {
                                    y0: base.y0,
                                    y1: base.y0 + 200,
                                    ..Default::default()
                                }],
                                ..Default::default()
                            },
                            RegionSlab {
                                x0: right_x0,
                                x1: right_x1,
                                y_intervals: vec![YInterval {
                                    y0: base.y0,
                                    y1: base.y1,
                                    ..Default::default()
                                }],
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    };
                    c.checked_site = true;
                    c.site_orientation = EnumValue::from(Axis::AXIS_UNSPECIFIED);
                    c.site_region = MessageField::some(u_region);
                    c.site_designated_orientation = EnumValue::from(Axis::AXIS_VERTICAL);
                    c.site_designated_rect = MessageField::some(cell_rust_proto::ledare::Rect {
                        x0: arm_x0,
                        y0: base.y0,
                        x1: arm_x1,
                        y1: base.y1,
                        ..Default::default()
                    });
                    c.site_mating_ends = vec![MatingEnd {
                        side: EnumValue::from(port::Edge::TOP),
                        continuable: false,
                        ..Default::default()
                    }];
                }
            }
        }
        super::expand_freeing(&variant, &rows, &facts, &super::Free::Nothing).map_err(messages)
    };

    // 1. `midline(site("X1.a"))` on the nonrectangular U-shaped site resolves to the
    //    designated left arm's centre x (NOT the U's bounding box), and moving
    //    `line_at(landmark("u_arm"), ...)` vs `statements` emits identical `BoundLine`s.
    let u_text = r#"layout(
    interface = interface(
        ports = [
            port("bias", site("X1.a")),
            port("inn", col_inn),
            port("inp", col_inp),
            port("outn", col_outn),
            port("outp", col_outp),
            port("mid", col_mid),
            port("vdd", w_vdd),
            port("vss", w_vss),
        ],
        landmarks = {
            "u_arm": midline(site("X1.a")),
            "vdd_line": midline(w_vdd),
        },
        guarantees = [
            reaches("mid", to = "top"),
            reaches("vdd", to = ["left", "right"]),
            line_at(landmark("u_arm"), x = 0),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(stages),
                col_inn := column("inn", to = ["top", "bottom"]),
                col_inp := column("inp", to = ["top", "bottom"]),
                col_outn := column("outn", to = ["top", "bottom"]),
                col_outp := column("outp", to = ["top", "bottom"]),
                col_mid := column("mid", to = "top"),
                right_end(stages),
            ],
            rows = [
                stages := cells(
                    "X1 X2",
                    above = [
                        t_vdd := track(w_vdd := wire("vdd", contacts(stages, "vdd"), layer = "m1", to = ["left", "right"])),
                        t_mid := track(wire("mid", contacts(stages, "mid"), col_mid, layer = "m4")),
                    ],
                    below = [
                        t_vss := track(w_vss := wire("vss", contacts(stages, "vss"), layer = "m1", to = ["left", "right"])),
                    ],
                ),
            ],
        ),
    ],
)
"#;
    let exp_g = expand_with_u_site(u_text)
        .unwrap_or_else(|e| panic!("U-site midline + reaches expansion must succeed: {e:?}"));
    closed(&exp_g);
    let authored_g = exp_g.authored_interface.as_option().expect("authored");
    assert_eq!(authored_g.reaches.len(), 2);
    assert_eq!(authored_g.reaches[0].port, "mid");
    assert_eq!(authored_g.reaches[0].to_edges, vec!["top"]);
    assert_eq!(authored_g.reaches[1].port, "vdd");
    assert_eq!(authored_g.reaches[1].to_edges, vec!["left", "right"]);
    assert_eq!(exp_g.bound_lines.len(), 1);

    let u_stmt = u_text
        .replace("line_at(landmark(\"u_arm\"), x = 0),", "")
        .replace(
            "    ],\n)",
            "    ],\n    statements = [line_at(landmark(\"u_arm\"), x = 0)],\n)",
        );
    let exp_s = expand_with_u_site(&u_stmt)
        .unwrap_or_else(|e| panic!("statement(line_at(landmark)) must succeed: {e:?}"));
    assert_eq!(
        exp_g.bound_lines, exp_s.bound_lines,
        "moving line_at(landmark) between guarantees and statements must emit identical BoundLine"
    );

    // 2. Straight-run segment alias canonicalization: `w_vdd` has multiple chained segments;
    //    its BoundLine must canonicalize to the deterministic minimum segment name in its run.
    let vdd_line_text = u_text.replace(
        "line_at(landmark(\"u_arm\"), x = 0),",
        "line_at(landmark(\"vdd_line\"), y = 0),",
    );
    let exp_vdd = expand_with_u_site(&vdd_line_text).expect("vdd line_at expands");
    let graph = exp_vdd.graph.as_option().expect("graph");
    let vdd_segs: Vec<&str> = graph
        .segments
        .iter()
        .filter(|s| s.name.starts_with("w_vdd"))
        .map(|s| s.name.as_str())
        .collect();
    assert!(
        vdd_segs.len() >= 2,
        "expected multi-segment vdd run: {vdd_segs:?}"
    );
    let expected_min = *vdd_segs.iter().min().unwrap();
    match &exp_vdd.bound_lines[0].source {
        Some(bound_line::Source::Single(term)) => match &term.kind {
            Some(line_term::Kind::Segment(seg)) => {
                assert_eq!(
                    seg, expected_min,
                    "BoundLine segment must canonicalize to min member of straight run"
                );
            }
            other => panic!("expected Segment LineTerm, got {other:?}"),
        },
        other => panic!("expected Single bound_line source, got {other:?}"),
    }
}

#[test]
fn checked_site_without_valid_site_region_refused_in_symmetry_expansion() {
    use buffa::MessageField;
    use physical_interface_rust_proto::ledare::{CanonicalRegion, RegionSlab, YInterval};

    let messages = |ds: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        ds.into_iter().map(|d| d.message).collect()
    };
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
    let parameters = DynamicMessage::new_by_name(pool, MESSAGE).unwrap();
    let doc = "layout(
    frames = [
        frame(
            columns = [
                left_end(stages),
                right_end(stages),
            ],
            rows = [
                stages := cells(\"X1 | X2\", mirrored = [\"X1\"]),
            ],
        ),
    ],
)
";
    let document = read(doc, &schema).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let sw = switches(&document, &parameters, pdk);
    let variant = resolve(&document, &sw, &values, &facts).unwrap();
    let declarations = crate::declarations(&variant, "test.stk", doc).unwrap();
    let base_rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .unwrap();

    for (label, bad_region, expected) in [
        (
            "missing",
            MessageField::none(),
            "missing its canonical site_region",
        ),
        (
            "empty",
            MessageField::some(CanonicalRegion::default()),
            "empty canonical site_region",
        ),
        (
            "malformed",
            MessageField::some(CanonicalRegion {
                slabs: vec![RegionSlab {
                    x0: 400,
                    x1: 200,
                    y_intervals: vec![YInterval {
                        y0: 0,
                        y1: 500,
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            "malformed canonical site_region",
        ),
    ] {
        let mut rows = base_rows.clone();
        for row in &mut rows.rows {
            for c in &mut row.contacts {
                if c.terminal == "vss" {
                    c.checked_site = true;
                    c.site_region = bad_region.clone();
                }
            }
        }
        let errs = super::expand_freeing(&variant, &rows, &facts, &super::Free::Nothing)
            .map_err(messages)
            .expect_err(&format!(
                "{label}: checked site must refuse invalid site_region"
            ));
        assert!(
            errs.iter().any(|e| e.contains(expected)),
            "{label}: expected `{expected}`, got {errs:?}"
        );
    }
}
