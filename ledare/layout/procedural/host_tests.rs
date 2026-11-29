// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::testing::{NAME, ROWS, error, inputs, package, parameters, pdk, program, top_level};
use statements_rust_proto::ledare::statement;

#[test]
fn inputs_need_the_circuits_top_module_and_the_pdks_rules() {
    let mut lacking = package();
    lacking.top = "elsewhere".to_string();
    assert_eq!(
        Inputs::new(NAME, String::new(), parameters(), lacking, pdk()).err(),
        Some("the circuit has no module \"elsewhere\", its top".to_string())
    );
    let mut bare = pdk();
    bare.layout = Default::default();
    let refused = Inputs::new(NAME, String::new(), parameters(), package(), bare)
        .err()
        .expect("a descriptor of no layout rules is refused");
    assert!(refused.starts_with("the PDK's rules: "), "{refused}");
}

#[test]
fn the_rows_statements_are_the_parameters_stated_first() {
    let outputs = run(&inputs(&program(&format!("place_rows({ROWS})")))).expect("the rows place");
    let kinds: Vec<&str> = outputs
        .statements
        .statements
        .iter()
        .map(|s| match &s.kind {
            Some(statement::Kind::SingleCuts(_)) => "single_cuts",
            Some(statement::Kind::NoMatchedEnclosures(_)) => "no_matched_enclosures",
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, ["single_cuts", "no_matched_enclosures"]);
    // One frame of no name, its rows in the list's order, placed.
    let frame = &outputs.declarations.frames[..];
    assert_eq!(frame.len(), 1);
    assert_eq!(frame[0].name, "");
    assert_eq!(frame[0].rows.len(), 5);
    assert!(frame[0].gaps.is_empty());
    let names: Vec<&str> = outputs.rows.rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["top", "loads", "pair", "tail", "ground"]);
    // An `Expanded` of no routing, its graph set and empty, its provenance
    // the placed rows' objects alone, each with its row, a bound of each
    // row among them, which places each row's offset.
    let graph = outputs.expanded.graph.as_option().expect("a graph");
    assert!(graph.nodes.is_empty() && graph.segments.is_empty());
    let provenance = &outputs.expanded.provenance;
    assert!(provenance.iter().all(|o| !o.row.is_empty()));
    for row in names {
        assert!(
            provenance
                .iter()
                .any(|o| o.name == format!("row.{row}") && o.row == row),
            "{row}"
        );
    }
}

#[test]
fn a_run_that_completes_fails_with_every_check_in_the_order_of_the_text() {
    let text =
        program("spare = row(\"spare\", \"M0\", sd = \"up\")\ngap = least_gap(\"a\", \"b\", 1)");
    let failures = run(&inputs(&text)).expect_err("nothing is placed");
    let messages: Vec<&str> = failures.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(messages.len(), 3);
    assert!(
        messages[0].starts_with("the row `spare` is in no "),
        "{messages:?}"
    );
    assert!(
        messages[1].starts_with("the gap between `a` and `b` is in no "),
        "{messages:?}"
    );
    assert!(
        messages[2].starts_with("the script places no rows"),
        "{messages:?}"
    );
    assert_eq!(failures[2].range, Some(text.len()..text.len()));
}

#[test]
fn a_word_stops_the_run_at_its_call() {
    assert_eq!(
        error(&top_level("pdk(x = 1)")),
        "test.stk.star:1:1: `pdk` takes no `x`: it takes no keywords"
    );
}
