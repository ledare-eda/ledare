// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use circuit_rust_proto::ledare::{Port, intent, module, port};
use declarations_rust_proto::ledare::procedural::{
    DeclaredIntent, DeclaredPort, Device, DummySwitch, Instance, Net, Part, Preset,
    declared_intent, device,
};
use pdk_rust_proto::ledare as descriptors;

const PATH: &str = "x/finished.schi.star";

/// The script whose places the declarations name; they state what each
/// line would.
const TEXT: &str = "\"\"\"A fixture of the finish's tests.\"\"\"
ports([inout(\"a\"), inout(\"b\"), ground(\"vss\")])
resistor(\"R1\", \"poly\", a = net(\"a\"), b = net(\"m\"), body = net(\"vss\"), l = 1000)
def unit(name):
    resistor(name, \"poly\", a = net(\"m\"), b = net(\"b\"), body = net(\"vss\"), l = 1000)
unit(\"R2\")
intents([minimal_match([part(\"R1\"), part(\"R2\")]), sensitive(net(\"m\"))])
";

/// A PDK of a 5 nm grid with the resistor class `poly`.
fn pdk() -> Pdk {
    Pdk::new(descriptors::Pdk {
        name: "test".to_string(),
        grid_nm: 5,
        resistor_classes: vec![descriptors::ResistorClass {
            name: "poly".to_string(),
            cell: "rpoly".to_string(),
            min_width_nm: 400,
            min_length_nm: 1000,
            ..Default::default()
        }],
        ..Default::default()
    })
    .expect("a grid")
}

/// The span of line `line`'s statement, from its first character that
/// isn't a space to its end, as the host gives a call's.
fn span(line: u32) -> Span {
    let text = TEXT.split('\n').nth(line as usize - 1).expect("a line");
    let column = text.len() - text.trim_start_matches(' ').len() + 1;
    Span {
        line,
        column: column as u32,
        end_line: line,
        end_column: text.chars().count() as u32 + 1,
        ..Default::default()
    }
}

fn at(line: u32, callers: &[u32]) -> Place {
    Place {
        call: buffa::MessageField::some(span(line)),
        callers: callers.iter().map(|caller| span(*caller)).collect(),
        ..Default::default()
    }
}

fn resistor(name: &str, class: &str, a: &str, b: &str, place: Place) -> Part {
    let connection = |connection: &str, net: &str| Connection {
        name: connection.to_string(),
        net: net.to_string(),
        ..Default::default()
    };
    Part {
        name: name.to_string(),
        place: buffa::MessageField::some(place),
        part: Some(part::Part::Device(Box::new(Device {
            kind: device::Kind::RESISTOR.into(),
            device_class: class.to_string(),
            connections: vec![
                connection("a", a),
                connection("b", b),
                connection("body", "vss"),
            ],
            length_nm: 1000,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn declared_port(name: &str, role: port::Role) -> DeclaredPort {
    DeclaredPort {
        port: buffa::MessageField::some(Port {
            name: name.to_string(),
            direction: port::Direction::INOUT.into(),
            role: role.into(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// An intent at the place of line 7's.
fn intent_at(intent: declared_intent::Intent) -> DeclaredIntent {
    DeclaredIntent {
        place: buffa::MessageField::some(at(7, &[])),
        intent: Some(intent),
        ..Default::default()
    }
}

fn minimal_match(without: &[&str]) -> DeclaredIntent {
    intent_at(declared_intent::Intent::MinimalMatch(Box::new(Preset {
        members: vec!["R1".to_string(), "R2".to_string()],
        without: without.iter().map(|name| name.to_string()).collect(),
        ..Default::default()
    })))
}

fn sensitive(net: &str) -> DeclaredIntent {
    intent_at(declared_intent::Intent::Sensitive(Box::new(Net {
        net: net.to_string(),
        ..Default::default()
    })))
}

/// The script's declarations, its parts and intents those given.
fn declarations(parts: Vec<Part>, intents: Vec<DeclaredIntent>) -> Declarations {
    Declarations {
        module: "finished".to_string(),
        script: PATH.to_string(),
        ports: vec![
            declared_port("a", port::Role::SIGNAL),
            declared_port("b", port::Role::SIGNAL),
            declared_port("vss", port::Role::GROUND),
        ],
        parts,
        intents,
        ..Default::default()
    }
}

/// The script's own parts.
fn parts() -> Vec<Part> {
    vec![
        resistor("R1", "poly", "a", "m", at(3, &[])),
        resistor("R2", "poly", "m", "b", at(5, &[6])),
    ]
}

fn finished(declarations: &Declarations) -> Result<Finished, Failed> {
    finish(declarations, TEXT, &pdk(), &BTreeMap::new())
}

fn script(declarations: &Declarations) -> String {
    match finished(declarations) {
        Err(Failed::Script(words)) => words,
        other => panic!("not the script's error: {other:?}"),
    }
}

fn caller(declarations: &Declarations) -> String {
    match finished(declarations) {
        Err(Failed::Caller(words)) => words,
        other => panic!("not its caller's error: {other:?}"),
    }
}

#[test]
fn the_module_and_its_sources_in_the_order_expanded() {
    let made = finished(&declarations(
        parts(),
        vec![minimal_match(&[]), sensitive("m"), sensitive("m")],
    ))
    .expect("finished");
    assert!(made.package.top.starts_with("finished_"), "{made:?}");
    let sources: Vec<&str> = made.sources.iter().map(|sourced| sourced.source).collect();
    assert_eq!(
        sources,
        [
            "minimal_match",
            "minimal_match",
            "minimal_match",
            "minimal_match",
            "minimal_match",
            "Sensitive",
            "Sensitive",
        ]
    );
    // The canonical form merges the preset's groups and the intent stated
    // twice.
    let Some(module::Body::Netlist(body)) = &made.package.modules[0].body else {
        panic!("{made:?}");
    };
    assert_eq!(body.intents.len(), 2);
    assert!(matches!(body.intents[0].kind, Some(intent::Kind::Match(_))));
}

#[test]
fn a_class_that_the_pdk_lacks_at_its_part_with_its_callers() {
    let words = script(&declarations(
        vec![
            resistor("R1", "poly", "a", "m", at(3, &[])),
            resistor("R2", "polyy", "m", "b", at(5, &[6])),
        ],
        vec![],
    ));
    let line = "    resistor(name, \"poly\", a = net(\"m\"), b = net(\"b\"), body = net(\"vss\"), l = 1000)";
    assert_eq!(
        words,
        format!(
            "{PATH}:5:5: test has no resistor class 'polyy' (poly)\n{line}\n    {}\n\
             {PATH}:6:1: called here\nunit(\"R2\")\n^^^^^^^^^^\n",
            "^".repeat(line.len() - 4)
        )
    );
}

#[test]
fn an_intent_that_its_words_refuse_at_its_place() {
    let words = script(&declarations(parts(), vec![minimal_match(&["dummies"])]));
    assert!(
        words.starts_with(&format!(
            "{PATH}:7:1: minimal_match: `without` names `dummies`, which is no geometric intent \
             but the matching report's former name for `end_dummies`: write `end_dummies`; they \
             are unit_devices, gate_direction, "
        )),
        "{words}"
    );
    assert!(
        words.ends_with(&format!(
            "\nintents([minimal_match([part(\"R1\"), part(\"R2\")]), sensitive(net(\"m\"))])\n{}\n",
            "^".repeat(
                "intents([minimal_match([part(\"R1\"), part(\"R2\")]), sensitive(net(\"m\"))])"
                    .len()
            )
        )),
        "{words}"
    );
}

#[test]
fn the_nets_and_validation_at_no_place() {
    let mut stated = parts();
    stated.push(resistor("R3", "poly", "a", "lone", at(3, &[])));
    assert_eq!(
        script(&declarations(stated, vec![])),
        format!(
            "{PATH}: connection b of R3 is connected to nothing else: its net, lone, is no port of \
             finished and on no other connection; a connection left open on purpose is on no_connect()\n"
        )
    );
    let words = script(&declarations(parts(), vec![sensitive("vss")]));
    assert!(
        words.starts_with(&format!("{PATH}: invalid circuit:\n  finished_")),
        "{words}"
    );
    assert!(words.ends_with('\n'), "{words}");
}

#[test]
fn a_part_placed_twice_at_its_place() {
    let words = script(&declarations(
        vec![
            resistor("R1", "poly", "a", "m", at(3, &[])),
            resistor("R1", "poly", "m", "b", at(5, &[6])),
        ],
        vec![],
    ));
    assert!(
        words.starts_with(&format!("{PATH}:5:5: part R1 is placed more than once\n")),
        "{words}"
    );
}

#[test]
fn declarations_that_arent_the_hosts() {
    let mut stated = parts();
    stated.push(Part {
        name: "XL".to_string(),
        part: Some(part::Part::Instance(Box::new(Instance {
            child: "leaf".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    assert_eq!(
        caller(&declarations(stated, vec![])),
        "XL places the child `leaf`, which the finish isn't given: it is given no child"
    );
    let mut stated = parts();
    stated.push(Part {
        name: "X".to_string(),
        ..Default::default()
    });
    assert_eq!(
        caller(&declarations(stated, vec![])),
        "X is no device or instance; the declarations aren't the host's"
    );
    let mut stated = parts();
    if let Some(part::Part::Device(device)) = &mut stated[0].part {
        device.kind = 9.into();
    }
    assert_eq!(
        caller(&declarations(stated, vec![])),
        "a device of no kind that the finish knows (9); the declarations aren't the host's"
    );
    let none = DeclaredIntent {
        place: buffa::MessageField::some(at(7, &[])),
        ..Default::default()
    };
    assert!(caller(&declarations(parts(), vec![none])).starts_with("an intent of no word"));
    let over_0 = intent_at(declared_intent::Intent::DummySwitch(Box::new(
        DummySwitch {
            dummy: "R1".to_string(),
            switch: "R2".to_string(),
            node: "m".to_string(),
            numerator: 1,
            denominator: 0,
            ..Default::default()
        },
    )));
    assert!(caller(&declarations(parts(), vec![over_0])).contains("over 0"));
}

/// A place of one span, of `line`, `column`, `end_line` and `end_column`.
fn place(line: u32, column: u32, end_line: u32, end_column: u32) -> Place {
    Place {
        call: buffa::MessageField::some(Span {
            line,
            column,
            end_line,
            end_column,
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn a_span_over_lines_has_carets_to_its_first_lines_end() {
    assert_eq!(
        rendered(
            "p.schi.star",
            "ab(cd\nef)\n",
            &place(1, 3, 2, 2),
            "it fails"
        ),
        "p.schi.star:1:3: it fails\nab(cd\n  ^^^\n"
    );
}

#[test]
fn columns_count_characters() {
    assert_eq!(
        rendered("p.schi.star", "x = \"µm\"\n", &place(1, 5, 1, 7), "here"),
        "p.schi.star:1:5: here\nx = \"µm\"\n    ^^\n"
    );
}

#[test]
fn no_place() {
    assert_eq!(
        rendered("p.schi.star", "x\n", &Place::default(), "it fails"),
        "p.schi.star: it fails\n"
    );
}

#[test]
fn a_span_beyond_the_text_is_at_its_nearest_place() {
    let text = "ab\ncµd\n";
    assert_eq!(offset(text, 0, 0), 0);
    assert_eq!(offset(text, 2, 2), 4);
    assert_eq!(offset(text, 2, 3), 6);
    assert_eq!(offset(text, 2, 99), 7);
    assert_eq!(offset(text, 3, 1), 8);
    assert_eq!(offset(text, u32::MAX, u32::MAX), 8);
    assert_eq!(range(text, &place(2, 3, 1, 1).call), 6..6);
    assert_eq!(
        rendered("p.schi.star", text, &place(9, 9, 9, 9), "at the end"),
        "p.schi.star:3:1: at the end\n\n^\n"
    );
}

#[test]
fn schematic_bindings_capture_ports_groups_instances_open_ports_without_spans() {
    use buffa::Message;
    use circuit_rust_proto::ledare::{Module, Netlist as CircuitNetlist};

    let child_pkg = Package {
        modules: vec![Module {
            name: "unit_abcd".to_string(),
            kind: module::Kind::MANUFACTURABLE.into(),
            ports: vec![
                Port {
                    name: "a".to_string(),
                    direction: port::Direction::INPUT.into(),
                    role: port::Role::SIGNAL.into(),
                    ..Default::default()
                },
                Port {
                    name: "y".to_string(),
                    direction: port::Direction::OUTPUT.into(),
                    role: port::Role::SIGNAL.into(),
                    ..Default::default()
                },
                Port {
                    name: "aux".to_string(),
                    direction: port::Direction::OUTPUT.into(),
                    role: port::Role::SIGNAL.into(),
                    ..Default::default()
                },
            ],
            body: Some(circuit_rust_proto::ledare::module::Body::Netlist(Box::new(
                CircuitNetlist {
                    nets: vec!["a".to_string(), "aux".to_string(), "y".to_string()],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        top: "unit_abcd".to_string(),
        ..Default::default()
    };

    let make_port = |name: &str, group: &str, no_connect: bool, line: u32| DeclaredPort {
        port: buffa::MessageField::some(Port {
            name: name.to_string(),
            direction: port::Direction::INOUT.into(),
            role: port::Role::SIGNAL.into(),
            group: group.to_string(),
            ..Default::default()
        }),
        no_connect,
        place: buffa::MessageField::some(place(line, 1, line, 10)),
        ..Default::default()
    };

    let make_inst = |name: &str, child_field: &str, connections: Vec<Connection>, line: u32| Part {
        name: name.to_string(),
        place: buffa::MessageField::some(place(line, 1, line, 20)),
        part: Some(part::Part::Instance(Box::new(Instance {
            child: child_field.to_string(),
            connections,
            ..Default::default()
        }))),
        ..Default::default()
    };

    let connection = |p: &str, net: &str, open: bool| Connection {
        name: p.to_string(),
        net: net.to_string(),
        open,
        ..Default::default()
    };

    let decls_a = Declarations {
        module: "parent".to_string(),
        script: "blocks/parent/parent.schi.star".to_string(),
        ports: vec![
            make_port("inp", "inputs", false, 2),
            make_port("unused", "", true, 3),
            make_port("out0", "outputs", false, 4),
            make_port("out1", "outputs", false, 5),
        ],
        parts: vec![
            // Deliberately out of alphabetical order to confirm deterministic sorting.
            make_inst(
                "XB",
                "second",
                vec![
                    connection("a", "inp", false),
                    connection("y", "out1", false),
                    connection("aux", "custom_open", true),
                ],
                8,
            ),
            make_inst(
                "XA",
                "first",
                vec![
                    connection("a", "inp", false),
                    connection("y", "out0", false),
                    connection("aux", "XA.aux", true),
                ],
                9,
            ),
        ],
        ..Default::default()
    };

    // Shifted spans + different script path + reversed part order must yield
    // byte-identical SchematicBindings.
    let mut decls_b = decls_a.clone();
    decls_b.script = "other/path/parent.schi.star".to_string();
    decls_b.parts.reverse();
    for p in &mut decls_b.ports {
        p.place = buffa::MessageField::some(place(99, 5, 99, 30));
    }
    for part in &mut decls_b.parts {
        part.place = buffa::MessageField::some(place(120, 5, 120, 40));
    }

    let mut children = BTreeMap::new();
    children.insert("first".to_string(), child_pkg.clone());
    children.insert("second".to_string(), child_pkg);

    let fin_a = finish(&decls_a, "", &pdk(), &children).expect("finishes a");
    let fin_b = finish(&decls_b, "", &pdk(), &children).expect("finishes b");
    assert_eq!(
        fin_a.bindings.encode_to_vec(),
        fin_b.bindings.encode_to_vec(),
        "SchematicBindings must be invariant to source spans, script paths, and part order"
    );

    let b = &fin_a.bindings;
    assert_eq!(b.module, fin_a.package.top);
    assert_eq!(b.port_group_order, vec!["inputs", "outputs"]);
    assert_eq!(b.ports.len(), 4);
    assert_eq!(b.ports[0].name, "inp");
    assert!(!b.ports[0].no_connect);
    assert_eq!(b.ports[0].group, "inputs");
    assert_eq!(b.ports[1].name, "unused");
    assert!(b.ports[1].no_connect);
    assert_eq!(b.ports[1].group, "");
    assert_eq!(b.ports[2].name, "out0");
    assert_eq!(b.ports[2].group, "outputs");
    assert_eq!(b.ports[3].name, "out1");
    assert_eq!(b.ports[3].group, "outputs");

    assert_eq!(b.instances.len(), 2);
    assert_eq!(b.instances[0].name, "XA");
    assert_eq!(b.instances[0].child_field, "first");
    assert_eq!(b.instances[0].open_ports.len(), 1);
    assert_eq!(b.instances[0].open_ports[0].port, "aux");
    assert_eq!(b.instances[0].open_ports[0].net, "XA.aux");

    assert_eq!(b.instances[1].name, "XB");
    assert_eq!(b.instances[1].child_field, "second");
    assert_eq!(b.instances[1].open_ports.len(), 1);
    assert_eq!(b.instances[1].open_ports[0].port, "aux");
    assert_eq!(b.instances[1].open_ports[0].net, "custom_open");
}
