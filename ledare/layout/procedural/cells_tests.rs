// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the rows of cells' words, on the rows' fixtures' DAC and its
//! children's cells (testing.rs, `dac_inputs`): the words refused at the
//! top level, a cell's pins in the placed rows, a terminal at one that the
//! graph holds once something meets it, and what `export` of one, a meet
//! and an `exclude_fill` write, as Stick's expansion writes a diagram's.

use crate::run;
use crate::testing::{dac_inputs, dac_outcome, program, top_level};

/// The DAC's rows: its comparator above its arrays, abutting, and the
/// arrays' top plates meeting the comparator's inputs.
const DAC: &str = "comparator = cells(\"comparator\", \"XC\")\n\
     arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
     meet(contact_set(\"comparator\", \"topp\"), contact_set(left(\"arrays\"), \"topp\"))\n\
     meet(contact_set(\"comparator\", \"topn\"), contact_set(right(\"arrays\"), \"topn\"))\n\
     rows = place_rows([comparator, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n";

/// The first line of what `text` gives with the DAC's inputs.
fn dac_error(text: &str) -> String {
    dac_outcome(text)
        .lines()
        .next()
        .unwrap_or_default()
        .to_string()
}

#[test]
fn the_rows_of_cells_words_are_refused_at_the_top_level() {
    for (word, call) in [
        ("cells", "cells(\"comparator\", \"XC\")"),
        ("left", "left(\"arrays\")"),
        ("right", "right(\"arrays\")"),
        ("contact_set", "contact_set(\"comparator\", \"topp\")"),
        ("meet", "meet(1, 2)"),
        ("line_up", "line_up(1, 2)"),
        ("exclude_fill", "exclude_fill(\"arrays\", why = \"w\")"),
    ] {
        let shown = dac_error(&top_level(&format!("x = {call}")));
        assert!(
            shown.contains(&format!("`{word}` is called at the script's top level")),
            "{word}: {shown}"
        );
    }
}

#[test]
fn a_cells_pins_are_among_the_placed_rows_pins_by_row_instance_and_port() {
    let text = program(&format!(
        "{DAC}fail(\" \".join(sorted([n for n in rows.pins if n.startswith(\"arrays.\")])))"
    ));
    assert!(
        dac_error(&text).ends_with(": arrays.XN.top arrays.XN.vss arrays.XP.top arrays.XP.vss"),
        "{}",
        dac_error(&text)
    );
}

#[test]
fn a_cells_pin_enters_the_graph_with_what_meets_it() {
    // The pin that `export` alone names passes through, and is no node; the
    // one that a landing stands at is a node, after the landing.
    let text = program(&format!(
        "{DAC}[vdd] = contacts(\"comparator\", \"vdd\")\n\
         export(\"vdd\", vdd)\n\
         [vss] = contacts(\"comparator\", \"vss\")\n\
         rise = land(\"vss_rise\", vss, top = \"m2\")\n\
         segment(\"vss_up\", rise, boundary(\"vss_top\", layer = \"m2\", side = \"top\"), \
         layer = \"m2\", direction = \"up\")\n"
    ));
    let outputs = run(&dac_inputs(&text)).unwrap_or_else(|e| panic!("{e:?}"));
    let graph = outputs
        .expanded
        .graph
        .as_option()
        .cloned()
        .unwrap_or_default();
    let names: Vec<String> = graph
        .nodes
        .iter()
        .map(|n| match &n.kind {
            Some(graph_rust_proto::ledare::routing::node::Kind::Pin(p)) => p.name.clone(),
            Some(graph_rust_proto::ledare::routing::node::Kind::Via(v)) => v.name.clone(),
            Some(graph_rust_proto::ledare::routing::node::Kind::Boundary(b)) => b.name.clone(),
            _ => String::new(),
        })
        .collect();
    assert_eq!(names, ["vss_rise", "comparator.XC.vss", "vss_top"]);
    assert!(graph.exports.is_empty(), "{:?}", graph.exports);
    let passed = &outputs.expanded.passed;
    assert_eq!(passed.len(), 1);
    assert_eq!(passed[0].port, "vdd");
    assert_eq!(passed[0].contacts, ["comparator.XC.vdd"]);
}

#[test]
fn exports_of_one_port_are_one_entry_in_their_order() {
    // As a diagram's `pass_through` writes each port that it passes once,
    // with its pins row by row.
    let text = program(&format!(
        "{DAC}export(\"vss\", terminal(\"a\", source = \"comparator.XC.vss\"))\n\
         export(\"vdd\", terminal(\"b\", source = \"comparator.XC.vdd\"))\n\
         for pin in contacts(\"arrays\", \"vss\"):\n    export(\"vss\", pin)\n"
    ));
    let outputs = run(&dac_inputs(&text)).unwrap_or_else(|e| panic!("{e:?}"));
    let passed: Vec<(String, Vec<String>)> = outputs
        .expanded
        .passed
        .iter()
        .map(|p| (p.port.clone(), p.contacts.clone()))
        .collect();
    assert_eq!(
        passed,
        [
            (
                "vss".to_string(),
                vec![
                    "comparator.XC.vss".to_string(),
                    "arrays.XP.vss".to_string(),
                    "arrays.XN.vss".to_string()
                ]
            ),
            ("vdd".to_string(), vec!["comparator.XC.vdd".to_string()]),
        ]
    );
}

#[test]
fn a_meet_and_an_exclude_fill_write_the_declarations_and_the_expanded() {
    let text = program(&format!(
        "{}exclude_fill(\"comparator\", \"arrays\", why = \"merged\")\n{}",
        &DAC[..DAC.find("rows = ").unwrap_or(0)],
        &DAC[DAC.find("rows = ").unwrap_or(0)..]
    ));
    let outputs = run(&dac_inputs(&text)).unwrap_or_else(|e| panic!("{e:?}"));
    let meets = &outputs.declarations.meets;
    assert_eq!(meets.len(), 2);
    assert_eq!(meets[0].source.as_deref(), Some("test.stk.star:4"));
    let groups = &outputs.declarations.fill_groups;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].instances, ["XC", "XP", "XN"]);
    assert_eq!(groups[0].source.as_deref(), Some("test.stk.star:6"));
    let exclusions = &outputs.expanded.fill_exclusions;
    assert_eq!(exclusions[0].members, ["XC", "XP", "XN"]);
    assert_eq!(exclusions[0].why, "merged");
    let meetings = &outputs.expanded.meets;
    assert_eq!(meetings[0].a, ["comparator.XC.inp"]);
    assert_eq!(meetings[0].b, ["arrays.XP.top"]);
    assert_eq!(meetings[1].a, ["comparator.XC.inn"]);
    assert_eq!(meetings[1].b, ["arrays.XN.top"]);
    assert_eq!(meetings[0].net, "topp");
}

/// Twice the middle across of the placed pin `name` of `outputs`' rows.
fn twice_middle(outputs: &crate::Outputs, name: &str) -> i64 {
    let pin = (outputs.rows.pins.iter())
        .find(|p| p.name == name)
        .unwrap_or_else(|| panic!("no pin {name}"));
    let rect = (pin.shape.as_option())
        .and_then(|s| s.rect.as_option())
        .cloned()
        .unwrap_or_default();
    rect.x0 + rect.x1
}

#[test]
fn a_line_up_writes_the_declarations_and_moves_the_row_as_a_meet_does() {
    // The DAC's meets as line-ups, of the same sets, with no gap pinned:
    // the arrays' halves move as the meets move them, the rows stacked by
    // the rules, and nothing is written for the drawing to check touching.
    let text = program(
        "comparator = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         line_up(contact_set(\"comparator\", \"topp\"), contact_set(left(\"arrays\"), \"topp\"))\n\
         line_up(contact_set(\"comparator\", \"topn\"), contact_set(right(\"arrays\"), \"topn\"))\n\
         place_rows([comparator, arrays])\n",
    );
    let lined = run(&dac_inputs(&text)).unwrap_or_else(|e| panic!("{e:?}"));
    let met = run(&dac_inputs(&program(DAC))).unwrap_or_else(|e| panic!("{e:?}"));
    let line_ups = &lined.declarations.line_ups;
    assert_eq!(line_ups.len(), 2);
    assert_eq!(line_ups[0].source.as_deref(), Some("test.stk.star:4"));
    let b = line_ups[0].b.as_option().cloned().unwrap_or_default();
    assert_eq!((b.row.as_str(), b.net.as_str()), ("arrays", "topp"));
    assert!(lined.declarations.meets.is_empty());
    assert!(
        lined.expanded.meets.is_empty(),
        "{:?}",
        lined.expanded.meets
    );
    for (moved, stands) in [
        ("arrays.XP.top", "comparator.XC.inp"),
        ("arrays.XN.top", "comparator.XC.inn"),
    ] {
        assert_eq!(
            twice_middle(&lined, moved),
            twice_middle(&lined, stands),
            "{moved} under {stands}"
        );
        assert_eq!(twice_middle(&lined, moved), twice_middle(&met, moved));
    }
}

#[test]
fn a_line_up_is_refused_at_its_call_in_its_words() {
    for (call, words) in [
        (
            "line_up(contact_set(\"comparator\", \"topp\"), contact_set(\"arrays\", \"topp\"))",
            "`line_up`'s `b` is a whole row with an axis, `arrays`",
        ),
        (
            "line_up(contact_set(\"comparator\", \"topp\"), contact_set(left(\"arrays\"), \"vss\"))",
            "this `line_up` lines up pins of \"topp\" with pins of \"vss\"",
        ),
        (
            "line_up(contact_set(left(\"arrays\"), \"vss\"), contact_set(right(\"arrays\"), \"vss\"))",
            "this `line_up` lines up `arrays` with itself",
        ),
        (
            "line_up(contact_set(\"comparator\", \"topp\"), \"arrays\")",
            "`b` is",
        ),
        (
            "line_up(contact_set(\"comparator\", \"topp\"), contact_set(left(\"arrays\"), \"topp\"), \
             at = 1)",
            "at",
        ),
    ] {
        let text = program(&format!(
            "comparator = cells(\"comparator\", \"XC\")\n\
             arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
             {call}\n"
        ));
        let shown = dac_error(&text);
        assert!(shown.contains(words), "{call}: {shown}");
    }
}

#[test]
fn a_landing_takes_a_cells_pin_and_no_other_terminal() {
    let text = program(&format!(
        "{DAC}land(\"x\", junction(\"j\", layer = \"m1\"), top = \"m2\")"
    ));
    assert!(
        dac_error(&text).contains("`collector` is the junction `j`: a collector"),
        "{}",
        dac_error(&text)
    );
}

#[test]
fn oversized_exclude_fill_over_a_row_of_cells_is_refused_at_place_rows() {
    use crate::Inputs;
    use crate::testing::{NAME, cells_parameters, pdk, rendered};
    use buffa::MessageField;
    use cell_rust_proto::ledare as cell;
    use circuit_rust_proto::ledare::{Instance, Module, Netlist, Package, module};

    // Two 100 x 100 um tiles (10,000 um^2 each) on gf180mcuD, placed in one
    // row of cells `r1` with `exclude_fill("r1", ...)`: `place_rows` refuses
    // early naming `exclude_fill`'s line and DE.3 before lowering runs.
    let gf = pdk();
    let tile_rect = cell::Rect {
        x0: 0,
        y0: 0,
        x1: 100_000,
        y1: 100_000,
        ..Default::default()
    };
    let tile_cell = cell::Library {
        pdk: gf.name.clone(),
        top: "tile".into(),
        cells: vec![cell::Cell {
            name: "tile".into(),
            body: Some(cell::cell::Body::Geometry(Box::new(cell::Geometry {
                shapes: ["ndmy", "pmndmy", "m3"]
                    .into_iter()
                    .map(|layer| cell::Shape {
                        layer: layer.into(),
                        rect: MessageField::some(tile_rect.clone()),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let package = Package {
        top: "top".into(),
        modules: vec![
            Module {
                name: "tile".into(),
                ..Default::default()
            },
            Module {
                name: "top".into(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["bias".into()],
                    instances: ["T0", "T1"]
                        .into_iter()
                        .map(|name| Instance {
                            name: name.into(),
                            module: "tile".into(),
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let text = program(
        "r1 = cells(\"r1\", \"T0 T1\")\n\
         exclude_fill(\"r1\", why = \"merge tile seams\")\n\
         place_rows([r1])\n",
    );
    let inputs = Inputs::new(NAME, text.clone(), cells_parameters(), package, gf)
        .expect("inputs")
        .with_cells(vec![tile_cell])
        .without_port_pin_check();
    let shown = rendered(&text, &inputs);
    assert!(
        shown.contains(r#"test.stk.star:3: exclude_fill("r1") (cells T0, T1): ndmy at "#)
            && shown.contains("past the 15000 um^2 that DE.3 allows")
            && shown.contains("leave the row ungrouped or split its cells across separate rows"),
        "{shown}"
    );
}
