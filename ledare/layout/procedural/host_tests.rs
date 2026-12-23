// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::testing::{
    BOUND, NAME, ROWS, error, inputs, package, parameters, pdk, program, top_level,
};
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
    let outputs =
        run(&inputs(&program(&format!("{BOUND}; place_rows({ROWS})")))).expect("the rows place");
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
        program("spare = row(\"spare\", \"M0\", sd = \"up\")\ngap = least_gap(spare, spare, 1)");
    let failures = run(&inputs(&text)).expect_err("nothing is placed");
    let messages: Vec<&str> = failures.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(messages.len(), 3);
    assert!(
        messages[0].starts_with("the row `spare` is in no "),
        "{messages:?}"
    );
    assert!(
        messages[1].starts_with("the gap between `spare` and `spare` is in no "),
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

#[test]
fn block_ports_without_exports_are_refused_in_the_host() {
    // Omitting `return interface(...)` entirely reports all missing ports in schematic order.
    let missing_all = program(&format!("{BOUND}; place_rows({ROWS})\n"));
    let full =
        Inputs::new(NAME, missing_all.clone(), parameters(), package(), pdk()).expect("inputs");
    let failures = run(&full).expect_err("missing ports are refused");
    assert_eq!(
        failures
            .iter()
            .map(|d| d.message.as_str())
            .collect::<Vec<_>>(),
        vec![
            "the ports \"inp\", \"inn\", \"outp\", \"outn\", \"bias\", \"vdd\", \"vss\" have no \
             pin: declare each in a returned `interface(exports = [...])`"
        ]
    );
    assert_eq!(
        failures[0].range,
        Some(missing_all.len()..missing_all.len())
    );

    // Partial `interface(...)` refuses each missing port; declaring every port passes.
    let missing_one = program(&format!(
        "{BOUND}; place_rows({ROWS})\n\
         return interface(exports = [\n\
             expose(port(\"inp\"), gate(pair, net(\"inp\"))[0]),\n\
             expose(port(\"inn\"), gate(pair, net(\"inn\"))[0]),\n\
             expose(port(\"outp\"), contacts(loads, net(\"outp\"))[0]),\n\
             expose(port(\"outn\"), contacts(loads, net(\"outn\"))[0]),\n\
             expose(port(\"bias\"), gate(tail, net(\"bias\"))[0]),\n\
             expose(port(\"vdd\"), route_point(\"top_pin\", source = \"top.rail\")),\n\
         ])\n"
    ));
    let one_inputs =
        Inputs::new(NAME, missing_one, parameters(), package(), pdk()).expect("inputs");
    let one_failures = run(&one_inputs).expect_err("vss is unexported");
    assert!(
        one_failures
            .iter()
            .any(|d| d.message.contains("port \"vss\"")),
        "{one_failures:?}"
    );

    let all_exported = program(&format!(
        "{BOUND}; place_rows({ROWS})\n\
         return interface(exports = [\n\
             expose(port(\"inp\"), gate(pair, net(\"inp\"))[0]),\n\
             expose(port(\"inn\"), gate(pair, net(\"inn\"))[0]),\n\
             expose(port(\"outp\"), contacts(loads, net(\"outp\"))[0]),\n\
             expose(port(\"outn\"), contacts(loads, net(\"outn\"))[0]),\n\
             expose(port(\"bias\"), gate(tail, net(\"bias\"))[0]),\n\
             expose(port(\"vdd\"), route_point(\"top_pin\", source = \"top.rail\")),\n\
             expose(port(\"vss\"), route_point(\"ground_pin\", source = \"ground.rail\")),\n\
         ])\n"
    ));
    let ok_inputs =
        Inputs::new(NAME, all_exported, parameters(), package(), pdk()).expect("inputs");
    assert!(run(&ok_inputs).is_ok());
}
