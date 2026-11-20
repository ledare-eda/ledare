//! Tests of the expansion on small diagrams of the fixtures' block
//! (fixtures/circuit.txtpb), each read, evaluated and resolved on
//! gf180mcuD against expansion_test.proto's parameters, unset, its rows
//! placed by the rows' crate from step 1's declarations.

use std::sync::Arc;

use buffa::Message;
use circuit_rust_proto::ledare::Package;
use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing::{native_access, node};
use pdk_rust_proto::ledare::Pdk as PdkDescriptor;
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
    let messages =
        |found: Vec<stick_frontend::Diagnostic>| found.into_iter().map(|d| d.message).collect();
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers).unwrap();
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
    )
    .map_err(|problems| vec![problems])?;
    super::expand_freeing(&variant, &rows, &facts, free).map_err(messages)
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
fn closed(expanded: &Expanded) {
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
    .replace(
        "    ],\n)",
        "    ],\n    statements = [cut_choices(\"heuristic\")],\n)",
    );
    let found = expanded(&text).unwrap();
    let said: Vec<String> = found
        .statements
        .iter()
        .map(expanded_text::statement_text)
        .collect();
    assert_eq!(said, ["cut choices heuristic"]);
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
                outn_col := column(\"outn\", width = 330, to = \"top\"),
                least_col := column(\"outn\", width = None, to = \"bottom\"),",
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
                outn_col := column(\"outn\", width = 100, to = \"top\"),",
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
                outn_col := column(\"outn\", width = 281, to = \"top\"),",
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
fn a_whole_frames_mirror_y_marks_the_drawing_its_own_image_top_to_bottom() {
    // A `mirror_y` of the whole frame: the cell's fill is mirrored across
    // its middle row too, as a picture's `mirror_y` without `within` sets.
    let whole = expanded(&frames(&mirrored_frame("                mirror_y(),\n"))).unwrap();
    closed(&whole);
    assert!(whole.top_to_bottom);
    // A `mirror_y` within some of the frame's lines speaks of them alone,
    // and a frame with no symmetry statement, or a `mirror_x` alone, says
    // nothing of it.
    for symmetry in [
        "                mirror_y(within = [upper, lower]),\n",
        "",
        "                mirror_x(),\n",
    ] {
        let found = expanded(&frames(&mirrored_frame(symmetry))).unwrap();
        assert!(!found.top_to_bottom, "{symmetry:?}");
    }
    // Nor a `mirror_y` of one of two frames, of which no statement speaks
    // as a whole, as a picture's declaration names its frame there.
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
}

/// Until the expansion takes a row of cells' pins and its own tracks
/// (proposals/stick_hierarchy.md, step 4), it refuses the row at its
/// definition, before it reads the placed rows, rather than expand the rest
/// without them.
#[test]
fn a_row_of_cells_is_refused_at_its_definition_until_its_pins_are_taken() {
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let mut facts = Facts::decode(
        &runfile("FIXTURE_CIRCUIT"),
        &runfile("FIXTURE_IMAGES"),
        layers,
    )
    .unwrap();
    // The fixtures' block has no instance: one of a child block, on its
    // nets.
    facts.devices.insert(
        "X1".to_string(),
        stick_frontend::Device {
            kind: stick_frontend::DeviceKind::Instance,
            terminals: [("a", "inp"), ("y", "outp"), ("vss", "vss")]
                .map(|(port, net)| (port.to_string(), net.to_string()))
                .into(),
        },
    );
    let text = layout(
        "stages",
        "                stages := cells(
                    \"X1\",
                    above = [t := track(wire(\"outp\", contacts(stages, \"outp\"), layer = \"m3\"))],
                ),
",
    );
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
    let document = read(&text, &schema).unwrap();
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let switches = switches(&document, &parameters, pdk);
    let variant = resolve(&document, &switches, &values, &facts).unwrap();
    let rows = placed_rust_proto::ledare::rows::Rows::default();
    let found = super::expand(&variant, &rows, &facts).unwrap_err();
    assert_eq!(found.len(), 1, "{found:?}");
    let range = found[0].range;
    let at = &text[range.start as usize..range.end as usize];
    assert!(at.starts_with("stages := cells("), "{at:?}");
    assert!(at.ends_with(')'), "{at:?}");
    assert!(
        found[0].message.contains("a row of cells"),
        "{}",
        found[0].message
    );
}
