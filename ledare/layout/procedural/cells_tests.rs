// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the rows of cells' words, on the rows' fixtures' DAC and its
//! children's cells (testing.rs, `dac_inputs`): the words refused at the
//! top level, a cell's pins in the placed rows, a route point at one that the
//! graph holds once something meets it, and what `export` of one, a meet
//! and an `exclude_fill` write, as Stick's expansion writes a diagram's.

use crate::run;
use crate::testing::{dac_inputs, dac_outcome, program, top_level};

/// The DAC's rows: its comparator above its arrays, abutting, and the
/// arrays' top plates meeting the comparator's inputs.
const DAC: &str = "comparator = cell(\"comparator\", part(\"XC\"))\n\
     arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
     meet(contact_set(comparator, net(\"topp\")), contact_set(left(arrays), net(\"topp\")))\n\
     meet(contact_set(comparator, net(\"topn\")), contact_set(right(arrays), net(\"topn\")))\n\
     rows = place_rows([comparator, arrays], gaps = [exact_gap(comparator, arrays, 0)])\n";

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
        ("cell", "cell(\"comparator\", part(\"XC\"))"),
        ("cells", "cells(\"arrays\", \"XP | XN\")"),
        ("left", "left(1)"),
        ("right", "right(1)"),
        ("contact_set", "contact_set(1, net(\"topp\"))"),
        ("meet", "meet(1, 2)"),
        ("line_up", "line_up(1, 2)"),
        ("exclude_fill", "exclude_fill(1, why = \"w\")"),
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
        "{DAC}fail(\" \".join(sorted([n for n in rows.contacts if n.startswith(\"arrays.\")])))"
    ));
    assert!(
        dac_error(&text).ends_with(": arrays.XN.top arrays.XN.vss arrays.XP.top arrays.XP.vss"),
        "{}",
        dac_error(&text)
    );
}

#[test]
fn a_cells_pin_enters_the_graph_with_what_meets_it() {
    // The pin that `interface(...)` alone names forwards through, and is no node; the
    // one that a landing stands at is a node, after the landing.
    let text = program(&format!(
        "{DAC}[vdd] = contacts(comparator, net(\"vdd\"))\n\
         [vss] = contacts(comparator, net(\"vss\"))\n\
         rise = land(\"vss_rise\", vss, top = \"m2\")\n\
         segment(\"vss_up\", rise, boundary(\"vss_top\", layer = \"m2\", side = \"top\"), \
         layer = \"m2\", direction = \"up\")\n\
         return interface(exports = [expose(port(\"vdd\"), vdd)])\n"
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
    let authored = outputs
        .expanded
        .authored_interface
        .as_option()
        .expect("authored_interface");
    assert_eq!(authored.ports.len(), 1);
    assert_eq!(authored.ports[0].name, "vdd");
    let contacts: Vec<&str> = authored.ports[0]
        .pins
        .iter()
        .flat_map(|s| s.leaves.iter())
        .filter_map(|l| match &l.kind {
            Some(expansion_rust_proto::ledare::stick::authored_access_leaf::Kind::ChildPin(cs)) => {
                Some(cs.contact.as_str())
            }
            _ => None,
        })
        .collect();
    assert_eq!(contacts, ["comparator.XC.vdd"]);
}

#[test]
fn exports_of_one_port_are_one_entry_in_their_order() {
    let text = program(&format!(
        "{DAC}arr = contacts(arrays, net(\"vss\"))\n\
         return interface(\n\
             exports = [\n\
                 expose(port(\"vss\"), pins = {{\"cmp\": route_point(\"a\", source = \"comparator.XC.vss\"), \
         \"xp\": arr[0], \"xn\": arr[1]}}),\n\
                 expose(port(\"vdd\"), route_point(\"b\", source = \"comparator.XC.vdd\")),\n\
             ],\n\
             requires_from_parent = [connect(port(\"vss\"), any_of = [\"cmp\", \"xp\", \"xn\"])],\n\
         )\n"
    ));
    let outputs = run(&dac_inputs(&text)).unwrap_or_else(|e| panic!("{e:?}"));
    let authored = outputs
        .expanded
        .authored_interface
        .as_option()
        .expect("authored_interface");
    let exported: Vec<(String, Vec<String>)> = authored
        .ports
        .iter()
        .map(|p| {
            let cs = p
                .pins
                .iter()
                .flat_map(|s| s.leaves.iter())
                .filter_map(|l| match &l.kind {
                    Some(
                        expansion_rust_proto::ledare::stick::authored_access_leaf::Kind::ChildPin(
                            cs,
                        ),
                    ) => Some(cs.contact.clone()),
                    _ => None,
                })
                .collect();
            (p.name.clone(), cs)
        })
        .collect();
    assert_eq!(
        exported,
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
        "{}exclude_fill(comparator, arrays, why = \"merged\")\n{}",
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
        "comparator = cell(\"comparator\", part(\"XC\"))\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         line_up(contact_set(comparator, net(\"topp\")), contact_set(left(arrays), net(\"topp\")))\n\
         line_up(contact_set(comparator, net(\"topn\")), contact_set(right(arrays), net(\"topn\")))\n\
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
            "line_up(contact_set(comparator, net(\"topp\")), contact_set(arrays, net(\"topp\")))",
            "`line_up`'s `b` is a whole row with an axis, `arrays`",
        ),
        (
            "line_up(contact_set(comparator, net(\"topp\")), contact_set(left(arrays), net(\"vss\")))",
            "this `line_up` lines up pins of \"topp\" with pins of \"vss\"",
        ),
        (
            "line_up(contact_set(left(arrays), net(\"vss\")), contact_set(right(arrays), net(\"vss\")))",
            "this `line_up` lines up `arrays` with itself",
        ),
        (
            "line_up(contact_set(comparator, net(\"topp\")), \"arrays\")",
            "`b` is",
        ),
        (
            "line_up(contact_set(comparator, net(\"topp\")), contact_set(left(arrays), net(\"topp\")), \
             at = 1)",
            "at",
        ),
    ] {
        let text = program(&format!(
            "comparator = cell(\"comparator\", part(\"XC\"))\n\
             arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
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
    // row of cells `r1` with `exclude_fill(r1, ...)`: `place_rows` refuses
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
         exclude_fill(r1, why = \"merge tile seams\")\n\
         place_rows([r1])\n",
    );
    let inputs = Inputs::new(NAME, text.clone(), cells_parameters(), package, gf)
        .expect("inputs")
        .with_cells(vec![tile_cell])
        .without_port_pin_check();
    let shown = rendered(&text, &inputs);
    assert!(
        shown.contains(r#"test.stk.star:3: exclude_fill(r1) (cells T0, T1): ndmy at "#)
            && shown.contains("past the 15000 um^2 that DE.3 allows")
            && shown.contains("leave the row ungrouped or split its cells across separate rows"),
        "{shown}"
    );
}

#[test]
fn contact_set_only_and_without_filter_meet_and_line_up_and_canonicalize() {
    use placement_rust_proto::ledare::rows::pin_set::Filter;

    // On the DAC: `comparator` has `XC.inp` (topp) and `XC.inn` (topn);
    // `arrays` has `XP.top` (topp), `XN.top` (topn), `XP.vss`, and `XN.vss`.
    let text = program(
        "comparator = cell(\"comparator\", part(\"XC\"))\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         meet(contact_set(comparator, net(\"topp\"), only = [port(\"XC.inp\")]), \
              contact_set(left(arrays), net(\"topp\"), only = [port(\"XP.top\")]))\n\
         meet(contact_set(comparator, net(\"topn\"), only = None), \
              contact_set(right(arrays), net(\"topn\"), without = None))\n\
         place_rows([comparator, arrays], gaps = [exact_gap(comparator, arrays, 0)])\n",
    );
    let outputs = run(&dac_inputs(&text)).unwrap_or_else(|e| panic!("{e:?}"));
    let meet0 = &outputs.declarations.meets[0];
    let Some(Filter::Only(a_only)) = &meet0.a.as_option().expect("a").filter else {
        panic!("expected Filter::Only on meet0.a");
    };
    assert_eq!(a_only.pins.len(), 1);
    assert_eq!(
        (
            a_only.pins[0].device.as_str(),
            a_only.pins[0].terminal.as_str()
        ),
        ("XC", "inp")
    );
    assert!(
        outputs.declarations.meets[1]
            .a
            .as_option()
            .expect("a")
            .filter
            .is_none(),
        "only = None should leave filter unset"
    );
    assert_eq!(
        outputs.expanded.meets[0].name,
        "meet(contact_set(comparator, net(\"topp\"), only = [port(\"XC.inp\")]), \
         contact_set(left(arrays), net(\"topp\"), only = [port(\"XP.top\")]))"
    );
    assert_eq!(outputs.expanded.meets[0].a, ["comparator.XC.inp"]);
    assert_eq!(outputs.expanded.meets[0].b, ["arrays.XP.top"]);

    let described = crate::describe::describe(&outputs, "test.stk.star", &text);
    assert!(
        described.contains(
            "meet contact_set(comparator, net(\"topp\"), only = [port(\"XC.inp\")]) above \
             contact_set(left(arrays), net(\"topp\"), only = [port(\"XP.top\")])"
        ),
        "{described}"
    );

    // Line-up with `only` and `without`, plus canonical lexicographic sorting
    // of the pin list.
    let line_up_text = program(
        "comparator = cell(\"comparator\", part(\"XC\"))\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         line_up(contact_set(comparator, net(\"topp\"), only = [port(\"XC.inp\")]), \
                 contact_set(left(arrays), net(\"topp\"), only = [port(\"XP.top\")]))\n\
         place_rows([comparator, arrays])\n",
    );
    let lined = run(&dac_inputs(&line_up_text)).unwrap_or_else(|e| panic!("{e:?}"));
    let described_line_up = crate::describe::describe(&lined, "test.stk.star", &line_up_text);
    assert!(
        described_line_up.contains(
            "line_up contact_set(left(arrays), net(\"topp\"), only = [port(\"XP.top\")]) by \
             contact_set(comparator, net(\"topp\"), only = [port(\"XC.inp\")])"
        ),
        "{described_line_up}"
    );

    let without_text = program(
        "comparator = cell(\"comparator\", part(\"XC\"))\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         s = contact_set(arrays, net(\"vss\"), only = [port(\"XP.vss\"), port(\"XN.vss\")])\n\
         w = contact_set(arrays, net(\"vss\"), without = [port(\"XN.vss\")])\n\
         fail(str(s) + \" | \" + str(w))\n",
    );
    let shown = dac_error(&without_text);
    assert!(
        shown.ends_with(
            ": contact_set(arrays, net(\"vss\"), only = [port(\"XN.vss\"), port(\"XP.vss\")]) | \
             contact_set(arrays, net(\"vss\"), without = [port(\"XN.vss\")])"
        ),
        "{shown}"
    );
}

#[test]
fn contact_set_filters_refuse_invalid_forms_and_overlapping_meets() {
    for (body, expected) in [
        (
            "contact_set(arrays, net(\"vss\"), only = [port(\"XP.vss\")], without = [port(\"XN.vss\")])",
            "`contact_set` takes at most one of `only`, `without` and `key`",
        ),
        (
            "contact_set(arrays, net(\"vss\"), only = [])",
            "`only` is empty",
        ),
        (
            "contact_set(arrays, net(\"vss\"), without = [])",
            "`without` is empty",
        ),
        (
            "contact_set(arrays, net(\"vss\"), only = [port(\"XP\")])",
            "a member of `only` takes a port of a part or a terminal, and `port(\"XP\")` is a port of the block",
        ),
        (
            "contact_set(arrays, net(\"vss\"), only = [port(\"XP.vss.0\")])",
            "`port(\"XP.vss.0\")` names no port of a part",
        ),
        (
            "contact_set(arrays, net(\"vss\"), only = [port(\"XP.vss\"), port(\"XP.vss\")])",
            "`only` names port(\"XP.vss\") twice",
        ),
        (
            "contact_set(left(arrays), net(\"vss\"), only = [port(\"XN.vss\")])",
            "`XN` is not in the left half of `arrays` (it stands in the other half)",
        ),
        (
            "contact_set(arrays, net(\"vss\"), only = [port(\"XC.vss\")])",
            "`XC` is not in `arrays`",
        ),
        (
            "contact_set(arrays, net(\"vss\"), only = [port(\"XP.nope\")])",
            "`port(\"XP.nope\")`: XP has no port \"nope\", of top, vss",
        ),
        (
            "contact_set(arrays, net(\"vss\"), only = [port(\"XP.top\")])",
            "whose net is \"topp\", not \"vss\"",
        ),
        (
            "contact_set(arrays, net(\"vss\"), without = [port(\"XP.vss\"), port(\"XN.vss\")])",
            "`without` leaves no pin of \"vss\" in `arrays`",
        ),
        (
            "contact_set(left(arrays), net(\"vss\"), without = [port(\"XP.vss\")])",
            "`without` leaves no pin of \"vss\" in the left half of `arrays`",
        ),
        (
            "contact_set(arrays, net(\"vss\"), bogus = 1)",
            "`contact_set` takes no `bogus`",
        ),
        // Overlapping filtered meets on the same row and net are refused, naming
        // the shared pin.
        (
            "meet(contact_set(comparator, net(\"topp\")), contact_set(left(arrays), net(\"topp\")))\n\
             meet(contact_set(comparator, net(\"topp\"), only = [port(\"XC.inp\")]), \
                  contact_set(left(arrays), net(\"topp\"), only = [port(\"XP.top\")]))",
            "meets others already (pin \"XC.inp\")",
        ),
        // Whole-row set vs one of its halves on the same mirrored row and net
        // shares that half's pins and is refused, naming the shared pin.
        (
            "meet(contact_set(arrays, net(\"vss\")), contact_set(comparator, net(\"vss\")))\n\
             meet(contact_set(left(arrays), net(\"vss\")), contact_set(comparator, net(\"vss\")))",
            "meets others already (pin \"XP.vss\")",
        ),
    ] {
        let text = program(&format!(
            "comparator = cell(\"comparator\", part(\"XC\"))\n\
             arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
             {body}\n"
        ));
        let shown = dac_error(&text);
        assert!(shown.contains(expected), "{body}: {shown}");
    }

    // Disjoint filtered meets on the same row and net succeed end to end through
    // `place_rows`, each producing its own `Expanded.meets` entry with only its
    // selected pin: row `middle` (`U2 U3`) meets `upper` (`U1`) on `U2.vss` and
    // `lower` (`U4`) on `U3.vss`.
    {
        use crate::Inputs;
        use crate::testing::{NAME, cells_parameters, pdk};
        use buffa::MessageField;
        use cell_rust_proto::ledare::{Cell, Geometry, Library, Pin, Rect, Shape, cell};
        use circuit_rust_proto::ledare::{
            Connection, Instance, Module, Netlist, Package, Port, module, port,
        };

        let gf = pdk();
        let unit_lib = Library {
            pdk: gf.name.clone(),
            top: "unit".into(),
            cells: vec![Cell {
                name: "unit".into(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: vec![Shape {
                        layer: "m2".into(),
                        net: "vss".into(),
                        rect: MessageField::some(Rect {
                            x0: 0,
                            y0: 0,
                            x1: 500,
                            y1: 2000,
                            ..Default::default()
                        }),
                        ..Default::default()
                    }],
                    pins: vec![Pin {
                        layer: "m2".into(),
                        net: "vss".into(),
                        rect: MessageField::some(Rect {
                            x0: 0,
                            y0: 0,
                            x1: 500,
                            y1: 2000,
                            ..Default::default()
                        }),
                        ..Default::default()
                    }],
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
                    name: "unit".into(),
                    kind: module::Kind::MANUFACTURABLE.into(),
                    ports: vec![Port {
                        name: "vss".into(),
                        direction: port::Direction::INOUT.into(),
                        role: port::Role::GROUND.into(),
                        ..Default::default()
                    }],
                    body: Some(module::Body::Netlist(Box::new(Netlist {
                        nets: vec!["vss".into()],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Module {
                    name: "top".into(),
                    kind: module::Kind::MANUFACTURABLE.into(),
                    ports: vec![Port {
                        name: "vss".into(),
                        direction: port::Direction::INOUT.into(),
                        role: port::Role::GROUND.into(),
                        ..Default::default()
                    }],
                    body: Some(module::Body::Netlist(Box::new(Netlist {
                        nets: vec!["vss".into()],
                        instances: ["U1", "U2", "U3", "U4"]
                            .into_iter()
                            .map(|name| Instance {
                                name: name.into(),
                                module: "unit".into(),
                                connections: vec![Connection {
                                    port: "vss".into(),
                                    net: "vss".into(),
                                    ..Default::default()
                                }],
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
            "upper = cell(\"upper\", part(\"U1\"))\n\
             middle = cells(\"middle\", \"U2 U3\")\n\
             lower = cell(\"lower\", part(\"U4\"))\n\
             meet(contact_set(upper, net(\"vss\")), \
                  contact_set(middle, net(\"vss\"), only = [port(\"U2.vss\")]))\n\
             meet(contact_set(middle, net(\"vss\"), without = [port(\"U2.vss\")]), \
                  contact_set(lower, net(\"vss\")))\n\
             place_rows([upper, middle, lower], \
                        gaps = [exact_gap(upper, middle, 0), \
                                exact_gap(middle, lower, 0)])\n",
        );
        let inputs = Inputs::new(NAME, text, cells_parameters(), package, gf)
            .expect("inputs")
            .with_cells(vec![unit_lib])
            .without_port_pin_check();
        let outputs = run(&inputs).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(outputs.expanded.meets.len(), 2);
        assert_eq!(outputs.expanded.meets[0].a, ["upper.U1.vss"]);
        assert_eq!(outputs.expanded.meets[0].b, ["middle.U2.vss"]);
        assert_eq!(outputs.expanded.meets[1].a, ["middle.U3.vss"]);
        assert_eq!(outputs.expanded.meets[1].b, ["lower.U4.vss"]);
        assert_eq!(
            twice_middle(&outputs, "upper.U1.vss"),
            twice_middle(&outputs, "middle.U2.vss")
        );
        assert_eq!(
            twice_middle(&outputs, "middle.U3.vss"),
            twice_middle(&outputs, "lower.U4.vss")
        );
    }
}

#[test]
fn contact_set_filter_is_refused_on_a_row_of_subcells() {
    let text = "def sub():\n    place_rows([rail(\"ground\", net(\"vss\"))])\n\n\
                def layout():\n    r = cell(\"r\", subcell(sub))\n    \
                contact_set(r, net(\"vss\"), only = [term(\"M0.s\")])\n";
    let Err(diagnostics) = crate::plan(&crate::testing::inputs(text).with_depth(1)) else {
        panic!("expected refusal on subcell row");
    };
    let shown: String = diagnostics
        .iter()
        .map(|d| d.render(crate::testing::NAME, text))
        .collect();
    assert!(
        shown.contains("`r` places subcells: `only` selects schematic instances' ports"),
        "{shown}"
    );
}

#[test]
fn schematic_bindings_resolve_identical_geometry_by_field_and_reject_wrong_field() {
    use buffa::{Message, MessageField};
    use cell_rust_proto::ledare::{Library, Rect};
    use cell_tree::Tree;
    use child_cells::{Child, ChildBinding, Children};
    use declarations_rust_proto::ledare::procedural::{InstanceBinding, SchematicBindings};
    use physical_interface_rust_proto::ledare::{
        Axis, CanonicalRegion, DesignatedConductor, InterfaceIdentity, InterfacePin, InterfacePort,
        MatingEnd, PhysicalInterface, RegionSlab, YInterval,
    };

    let text = program(DAC);
    let base = dac_inputs(&text);
    let libs: Vec<Library> = base.cells().to_vec();
    let latch_lib = libs
        .iter()
        .find(|l| l.top == "latch")
        .expect("latch")
        .clone();
    let half_lib = libs.iter().find(|l| l.top == "half").expect("half").clone();

    let pdk_digest = physical_interface::sha256_hex(&base.tech().pdk().encode_to_vec());
    let checked_child = |field: &str,
                         target: &str,
                         lib: &Library,
                         can_leave_open: bool,
                         rules_digest: &str|
     -> Child {
        let bytes = lib.encode_to_vec();
        let tree = Tree::read(bytes.clone()).expect("tree");
        let fp = physical_interface::top_cell_fingerprint(&tree).expect("fp");
        let geom = lib
            .cells
            .iter()
            .find_map(|c| match &c.body {
                Some(cell_rust_proto::ledare::cell::Body::Geometry(g)) if c.name == lib.top => {
                    Some(g)
                }
                _ => None,
            })
            .expect("top geometry");
        let mut x0 = i64::MAX;
        let mut y0 = i64::MAX;
        let mut x1 = i64::MIN;
        let mut y1 = i64::MIN;
        for rect in geom
            .shapes
            .iter()
            .filter_map(|s| s.rect.as_option())
            .chain(geom.pins.iter().filter_map(|p| p.rect.as_option()))
        {
            x0 = x0.min(rect.x0);
            y0 = y0.min(rect.y0);
            x1 = x1.max(rect.x1);
            y1 = y1.max(rect.y1);
        }
        let outline = if x0 < x1 && y0 < y1 {
            Rect {
                x0,
                y0,
                x1,
                y1,
                ..Default::default()
            }
        } else {
            Rect {
                x0: 0,
                y0: 0,
                x1: 100,
                y1: 100,
                ..Default::default()
            }
        };
        let mut ports_by_net: std::collections::BTreeMap<String, Vec<InterfacePin>> =
            std::collections::BTreeMap::new();
        for pin in &geom.pins {
            let Some(rect) = pin.rect.as_option() else {
                continue;
            };
            let mut mating_ends = Vec::new();
            let mut orientation = Axis::AXIS_UNSPECIFIED;
            if rect.y0 == outline.y0 || rect.y1 == outline.y1 {
                orientation = Axis::AXIS_VERTICAL;
                if rect.y0 == outline.y0 {
                    mating_ends.push(MatingEnd {
                        side: buffa::EnumValue::from(
                            circuit_rust_proto::ledare::port::Edge::BOTTOM,
                        ),
                        continuable: false,
                        ..Default::default()
                    });
                }
                if rect.y1 == outline.y1 {
                    mating_ends.push(MatingEnd {
                        side: buffa::EnumValue::from(circuit_rust_proto::ledare::port::Edge::TOP),
                        continuable: false,
                        ..Default::default()
                    });
                }
            }
            let designated = if !mating_ends.is_empty() {
                MessageField::some(DesignatedConductor {
                    orientation: buffa::EnumValue::from(orientation),
                    x0: rect.x0,
                    y0: rect.y0,
                    x1: rect.x1,
                    y1: rect.y1,
                    mating_ends,
                    ..Default::default()
                })
            } else {
                MessageField::none()
            };
            let pins = ports_by_net.entry(pin.net.clone()).or_default();
            let idx = pins.len();
            pins.push(InterfacePin {
                key: format!("{}:{idx}", pin.net),
                layer: pin.layer.clone(),
                region: MessageField::some(CanonicalRegion {
                    slabs: vec![RegionSlab {
                        x0: rect.x0,
                        x1: rect.x1,
                        y_intervals: vec![YInterval {
                            y0: rect.y0,
                            y1: rect.y1,
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
                designated,
                ..Default::default()
            });
        }
        let ports: Vec<InterfacePort> = ports_by_net
            .into_iter()
            .map(|(net, pins)| InterfacePort {
                can_leave_open: can_leave_open && net == "vss",
                name: net,
                pins,
                ..Default::default()
            })
            .collect();
        let iface = PhysicalInterface {
            format_version: physical_interface::FORMAT_VERSION,
            semantics_version: physical_interface::SEMANTICS_VERSION,
            identity: MessageField::some(InterfaceIdentity {
                target_label: target.to_string(),
                top_cell: lib.top.clone(),
                pdk: lib.pdk.clone(),
                pdk_rules_digest: rules_digest.to_string(),
                cell_fingerprint: fp,
                declarations_digest: format!("decl-{field}"),
                unchecked: false,
                ..Default::default()
            }),
            outline: MessageField::some(outline),
            ports,
            ..Default::default()
        };
        let expected = physical_interface::expected_identity_of(&iface).expect("expected");
        Child::with_binding(
            lib.clone(),
            bytes,
            format!("{target}'s layout"),
            ChildBinding {
                field: field.to_string(),
                target_label: target.to_string(),
                interface: Some(iface),
                expected: Some(expected),
            },
        )
    };

    // Two identical-geometry `half` bindings with different policies (`half_primary` vs `half_alt`),
    // plus `latch` bound on `comparator`.
    let make_children = || {
        Children::new([
            checked_child("comparator", "//pkg:latch", &latch_lib, false, &pdk_digest),
            checked_child(
                "half_primary",
                "//pkg:half_a",
                &half_lib,
                false,
                &pdk_digest,
            ),
            checked_child("half_alt", "//pkg:half_b", &half_lib, true, &pdk_digest),
        ])
    };
    let ok_bindings = SchematicBindings {
        module: "dac".to_string(),
        instances: vec![
            InstanceBinding {
                name: "XC".to_string(),
                child_field: "comparator".to_string(),
                ..Default::default()
            },
            InstanceBinding {
                name: "XP".to_string(),
                child_field: "half_primary".to_string(),
                ..Default::default()
            },
            InstanceBinding {
                name: "XN".to_string(),
                child_field: "half_primary".to_string(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let ok_inputs = dac_inputs(&text)
        .with_bindings(ok_bindings.clone())
        .with_children(make_children());
    run(&ok_inputs).expect("explicit child fields resolve identical geometry unambiguously");

    // Stale pdk_rules_digest (published under a modified PDK descriptor) is rejected.
    let mut modified_pdk = base.tech().pdk().clone();
    modified_pdk.grid_nm += 5;
    let stale_pdk_digest = physical_interface::sha256_hex(&modified_pdk.encode_to_vec());
    assert_ne!(stale_pdk_digest, pdk_digest);
    let stale_inputs = dac_inputs(&text)
        .with_bindings(ok_bindings)
        .with_children(Children::new([
            checked_child(
                "comparator",
                "//pkg:latch",
                &latch_lib,
                false,
                &stale_pdk_digest,
            ),
            checked_child(
                "half_primary",
                "//pkg:half_a",
                &half_lib,
                false,
                &pdk_digest,
            ),
        ]));
    let Err(diags) = run(&stale_inputs) else {
        panic!("stale pdk_rules_digest must fail in procedural host");
    };
    let rendered: String = diags
        .iter()
        .map(|d| d.render(crate::testing::NAME, &text))
        .collect();
    assert!(rendered.contains("pdk_rules_digest"), "{rendered}");

    // Wrong field name fails loudly instead of falling back to unqualified of_module.
    let wrong_bindings = SchematicBindings {
        module: "dac".to_string(),
        instances: vec![
            InstanceBinding {
                name: "XC".to_string(),
                child_field: "wrong_comparator".to_string(),
                ..Default::default()
            },
            InstanceBinding {
                name: "XP".to_string(),
                child_field: "half_primary".to_string(),
                ..Default::default()
            },
            InstanceBinding {
                name: "XN".to_string(),
                child_field: "half_primary".to_string(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let wrong_inputs = dac_inputs(&text)
        .with_bindings(wrong_bindings)
        .with_children(make_children());
    let Err(diags) = run(&wrong_inputs) else {
        panic!("wrong child_field must fail loudly in procedural host");
    };
    let rendered: String = diags
        .iter()
        .map(|d| d.render(crate::testing::NAME, &text))
        .collect();
    assert!(rendered.contains("wrong_comparator"), "{rendered}");

    // Supplying SchematicBindings with unqualified `--cells` (no field map, `!has_field_bindings()`)
    // resolves the two distinct unambiguous DAC modules (`latch` and `half`) cleanly.
    let unqual_with_bindings = dac_inputs(&text).with_bindings(SchematicBindings {
        module: "dac".to_string(),
        instances: vec![
            InstanceBinding {
                name: "XC".to_string(),
                child_field: "comparator".to_string(),
                ..Default::default()
            },
            InstanceBinding {
                name: "XP".to_string(),
                child_field: "half_primary".to_string(),
                ..Default::default()
            },
            InstanceBinding {
                name: "XN".to_string(),
                child_field: "half_primary".to_string(),
                ..Default::default()
            },
        ],
        ..Default::default()
    });
    run(&unqual_with_bindings)
        .expect("SchematicBindings with unqualified unambiguous cells must succeed");

    // Empty-field checked bindings (`field == ""`) validate cleanly when valid and reject
    // tampered or stale interfaces even without SchematicBindings.
    let empty_field_ok = dac_inputs(&text).with_children(Children::new([
        checked_child("", "//pkg:latch", &latch_lib, false, &pdk_digest),
        checked_child("", "//pkg:half_a", &half_lib, false, &pdk_digest),
    ]));
    run(&empty_field_ok).expect("empty-field checked bindings succeed when valid");

    let empty_field_stale = dac_inputs(&text).with_children(Children::new([
        checked_child("", "//pkg:latch", &latch_lib, false, &stale_pdk_digest),
        checked_child("", "//pkg:half_a", &half_lib, false, &pdk_digest),
    ]));
    let Err(diags) = run(&empty_field_stale) else {
        panic!("empty-field checked binding with stale pdk_rules_digest must fail");
    };
    let rendered: String = diags
        .iter()
        .map(|d| d.render(crate::testing::NAME, &text))
        .collect();
    assert!(rendered.contains("pdk_rules_digest"), "{rendered}");

    // A preconfigured stale PDK digest on Children must be overridden by the
    // host's active PDK descriptor digest so stale child interfaces cannot pass.
    let mut preconfigured_stale = Children::new([
        checked_child("", "//pkg:latch", &latch_lib, false, &stale_pdk_digest),
        checked_child("", "//pkg:half_a", &half_lib, false, &stale_pdk_digest),
    ]);
    preconfigured_stale.set_pdk_rules_digest(stale_pdk_digest);
    let overridden = dac_inputs(&text).with_children(preconfigured_stale);
    let Err(diags) = run(&overridden) else {
        panic!("preconfigured stale pdk_rules_digest on Children must not bypass host PDK digest");
    };
    let rendered: String = diags
        .iter()
        .map(|d| d.render(crate::testing::NAME, &text))
        .collect();
    assert!(rendered.contains("pdk_rules_digest"), "{rendered}");
}
