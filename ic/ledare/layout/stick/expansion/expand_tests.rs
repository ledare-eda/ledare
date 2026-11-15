//! Tests of the expansion on small diagrams of the fixtures' block
//! (fixtures/circuit.txtpb), each read, evaluated and resolved on
//! gf180mcuD against expansion_test.proto's parameters, unset, its rows
//! placed by the rows' crate from step 1's declarations.

use std::collections::BTreeSet;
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

use super::{NotYet, expand_leaving_out};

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
    expanded_leaving_out(text, edit, &BTreeSet::new())
}

/// The diagram `text` expanded as [`expanded_with`] expands it, with what
/// it holds of the kinds of `leave_out` left out
/// ([`super::expand_leaving_out`]).
fn expanded_leaving_out(
    text: &str,
    edit: impl FnOnce(&mut stick_frontend::Variant),
    leave_out: &BTreeSet<NotYet>,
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
    expand_leaving_out(&variant, &rows, &facts, leave_out).map_err(messages)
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
    assert_eq!(crate::text::problems(expanded), Vec::<String>::new());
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
fn what_later_steps_draw_is_refused_until_they_do() {
    let text = layout(
        "tail, ground",
        "                tail := row(\"M0\", sd = \"down\"),
                ground := rail(\"vss\", contacts(tail, \"vss\")),
",
    )
    .replace(
        "    ],\n)",
        "    ],\n    statements = [cut_choices(\"heuristic\")],\n)",
    );
    let found = expanded(&text);
    assert_eq!(
        found.unwrap_err(),
        [
            "the expansion doesn't draw this statement yet, which step 2f of \
          proposals/stick_blocks.md adds"
        ]
    );
}

#[test]
fn a_test_alone_may_have_what_later_steps_draw_left_out() {
    let text = layout(
        "tail, ground",
        "                tail := row(\"M0\", sd = \"down\"),
                ground := rail(\"vss\", contacts(tail, \"vss\")),
",
    )
    .replace(
        "    ],\n)",
        "    ],\n    statements = [cut_choices(\"heuristic\")],\n)",
    );
    let mut held = BTreeSet::new();
    let found = expanded_leaving_out(
        &text,
        |variant| held = super::not_yet_held(variant),
        &[NotYet::Statements].into(),
    )
    .unwrap();
    assert_eq!(held, [NotYet::Statements].into());
    closed(&found);
    // What it leaves out is no other kind's: the statement is still refused
    // where the symmetry statements and the cuts are left out.
    let refused = expanded_leaving_out(&text, |_| {}, &[NotYet::Symmetry, NotYet::Cuts].into());
    assert_eq!(refused.unwrap_err().len(), 1);
    for kind in NotYet::ALL {
        assert_eq!(NotYet::of_word(kind.word()), Some(kind));
    }
    assert_eq!(NotYet::of_word("gaps"), None);
}

#[test]
fn a_free_end_reaches_toward_its_images_from_its_side_of_the_wire() {
    // A free end needs a symmetry statement, which 2e draws: the test
    // drops it from the variant once `resolve` has checked it.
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
    let found = expanded_with(text, |variant| {
        for thing in &mut variant.things {
            if let stick_frontend::variant::Def::Frame(frame) = &mut thing.def {
                frame.symmetry.clear();
            }
        }
    })
    .unwrap();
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
    );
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
