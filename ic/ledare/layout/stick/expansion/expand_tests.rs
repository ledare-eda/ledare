//! Tests of the expansion on small diagrams of the fixtures' block
//! (fixtures/circuit.txtpb), each read, evaluated and resolved on
//! gf180mcuD against expansion_test.proto's parameters, unset, its rows
//! placed by the rows' crate from step 1's declarations.

use std::sync::Arc;

use buffa::Message;
use circuit_rust_proto::ledare::Package;
use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing::native_access;
use pdk_rust_proto::ledare::Pdk as PdkDescriptor;
use stick_frontend::{
    DescriptorPool, DynamicMessage, Facts, Pdk, PdkLayers, Schema, evaluate, read, resolve,
    switches,
};

use super::expand;

const MESSAGE: &str = "ledare.stick_expansion_test.ExpansionTestParameters";

fn runfile(variable: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).unwrap_or_else(|_| panic!("{variable}"));
    std::fs::read(runfiles.rlocation(&path).expect("the file")).expect("its bytes")
}

/// The diagram `text` expanded, or the messages of its diagnostics, of
/// reading, checking, the declarations or the expansion.
fn expanded(text: &str) -> Result<Expanded, Vec<String>> {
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
    let variant = resolve(&document, &switches, &values, &facts).map_err(messages)?;
    let declarations = crate::declarations(&variant, "test.stk", text).map_err(messages)?;
    let rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
    )
    .map_err(|problems| vec![problems])?;
    expand(&variant, &rows, &facts).map_err(messages)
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
    let found = expanded(&layout(
        "tail, ground",
        "                tail := row(\"M0\", sd = \"down\"),
                ground := rail(\"vss\", contacts(tail, \"vss\")),
",
    ));
    assert_eq!(
        found.unwrap_err(),
        [
            "the expansion doesn't draw a rail's contacts yet, which step 2b of \
          proposals/stick_blocks.md adds"
        ]
    );
}
