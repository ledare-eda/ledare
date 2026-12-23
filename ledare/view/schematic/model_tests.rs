// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for [`crate::model`].

use buffa::MessageField;
use declarations_rust_proto::ledare::procedural::{
    self as procedural, Declarations, DeclaredIntent, Place, Span, declared_intent,
};

use super::{ABSENT_GROUP, NetRole, line_and_column, model, scene_model};
use crate::testing::{TEXT, declarations, scene};

#[test]
fn the_model_joins_the_scene_the_declarations_and_the_file() {
    let model = model(&scene(), &declarations(), TEXT, "pair.schi").expect("a model");
    assert_eq!(model.file_name, "pair.schi");
    assert!(model.doc.starts_with("A pair for the view's tests."));

    // Parts as the scene gives them, a MOSFET's size with its unit.
    let m1 = &model.parts[0];
    assert_eq!(
        (m1.name.as_str(), m1.kind.as_str(), m1.class.as_str()),
        ("M1", "nmos", "core")
    );
    assert_eq!(m1.size, "1/0.5 µm");
    assert_eq!(
        m1.formula, "",
        "a formula that is its literal says nothing more"
    );
    assert_eq!(m1.doc, "One side.");
    assert_eq!(m1.line, 9);
    assert_eq!(m1.frame, [160.0, 160.0, 220.0, 240.0]);
    // An intent's mark goes around its box and its text's room together.
    assert_eq!(m1.marked, [160.0, 160.0, 280.0, 240.0]);
    assert_eq!(
        model.parts[1].marked, model.parts[1].frame,
        "a part without a text's room is marked around its box"
    );
    assert_eq!(m1.pins[0], ("d".to_owned(), "x".to_owned()));

    // Nets: the ports first, then grounds, then the rest, by name.
    let nets: Vec<(&str, NetRole)> = model
        .nets
        .iter()
        .map(|net| (net.name.as_str(), net.role))
        .collect();
    assert_eq!(
        nets,
        [
            ("a", NetRole::Input),
            ("vss", NetRole::Ground),
            ("x", NetRole::Internal),
            ("y", NetRole::Internal),
        ]
    );
    assert_eq!(
        model.nets[0].pins,
        [
            ("M1".to_owned(), "g".to_owned()),
            ("M2".to_owned(), "g".to_owned())
        ]
    );

    // Every intent of the file, in its order, the variant's lacking one.
    let intents: Vec<(&str, &str, bool)> = model
        .intents
        .iter()
        .map(|intent| (intent.word.as_str(), intent.label.as_str(), intent.present))
        .collect();
    assert_eq!(
        intents,
        [
            ("symmetric", "M1 \u{21c4} M2", true),
            ("sensitive", "a", true),
            ("forward_biased", "M1.d", true),
            ("aging_critical", "M2", false),
            ("moderate_match", "M1 M2", true),
        ]
    );
    let pair = &model.intents[0];
    assert_eq!(pair.kind, "Symmetric pair");
    assert_eq!(pair.declaration, "symmetric(part(\"M1\"), part(\"M2\"))");
    assert_eq!(pair.reason, "The two sides are mirror images.");
    assert_eq!(pair.parts, ["M1", "M2"]);
    assert_eq!(pair.line, 13);
    // A box around each part, its texts' room in it, BOX_MARGIN out.
    assert_eq!(
        pair.boxes,
        [[151.0, 151.0, 138.0, 98.0], [351.0, 151.0, 78.0, 98.0]]
    );
    // The pair stands side by side: its axis is upright, between them.
    let axis = pair.axis.expect("an axis");
    assert_eq!(axis[0], axis[2]);
    assert_eq!(axis[0], (190.0 + 390.0) / 2.0);
    assert!(axis[1] < 160.0 && axis[3] > 240.0);

    assert_eq!(model.intents[1].nets, ["a"]);
    assert!(model.intents[1].parts.is_empty());
    assert_eq!(model.intents[1].reason, "");

    // A junction's why is its reason, and its declaration leaves it out.
    let junction = &model.intents[2];
    assert_eq!(
        junction.declaration,
        "forward_biased(term(\"M1.d\"), why = \"\u{2026}\")"
    );
    assert_eq!(junction.reason, "x falls below vss");
    assert_eq!(junction.parts, ["M1"]);
    assert_eq!(junction.nets, ["x"], "the terminal's net");

    // The variant lacks the aging intent: it marks nothing, and says why.
    let aging = &model.intents[3];
    assert!(!aging.present);
    assert!(aging.parts.is_empty() && aging.boxes.is_empty());
    assert_eq!(aging.when, "long");
    assert_eq!(
        aging.declaration,
        "aging_critical(part(\"M2\"), when = long)"
    );
    assert_eq!(aging.reason, "A long use.");

    // A reason of two paragraphs keeps them.
    assert_eq!(
        model.intents[4].reason,
        "The pair moderate.\n\nA second paragraph."
    );

    // Groups by kind, in the order of their first intents, the absent last.
    let groups: Vec<(&str, &[usize])> = model
        .groups
        .iter()
        .map(|group| (group.label.as_str(), group.intents.as_slice()))
        .collect();
    assert_eq!(
        groups,
        [
            ("Symmetric pairs", &[0][..]),
            ("Sensitive nets", &[1][..]),
            ("Forward-biased junctions", &[2][..]),
            ("Matched, moderate", &[4][..]),
            (ABSENT_GROUP, &[3][..]),
        ]
    );
}

#[test]
fn a_preset_match_is_grouped_by_the_preset_that_its_variant_chose() {
    let text = "schematic(\n    ports = [inp(\"a\")],\n    parts = {},\n    intents = [\n        \
                preset_match([part(\"M1\"), part(\"M2\")], level = p().level),\n    ],\n)\n";
    let offset = text.find("preset_match(").unwrap();
    let (line, column) = line_and_column(text, offset);
    let declarations = Declarations {
        intents: vec![DeclaredIntent {
            place: MessageField::some(Place {
                call: MessageField::some(Span {
                    line,
                    column,
                    ..Default::default()
                }),
                ..Default::default()
            }),
            intent: Some(declared_intent::Intent::PreciseMatch(Box::new(
                procedural::Preset {
                    members: vec!["M1".into(), "M2".into()],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let model = model(&scene(), &declarations, text, "x.schi").unwrap();
    let intent = &model.intents[0];
    assert_eq!(intent.word, "precise_match");
    assert_eq!(intent.kind, "Matched group, precise");
    assert_eq!(
        intent.declaration,
        "preset_match([part(\"M1\"), part(\"M2\")], level = p().level)"
    );
    assert_eq!(model.groups[0].label, "Matched, precise");
}

#[test]
fn declarations_of_another_file_are_refused() {
    let mut declarations = declarations();
    declarations.intents[0].place = MessageField::some(Place {
        call: MessageField::some(Span {
            line: 2,
            column: 1,
            ..Default::default()
        }),
        ..Default::default()
    });
    let error = model(&scene(), &declarations, TEXT, "pair.schi").unwrap_err();
    assert!(
        error.contains("pair.schi:2:1, where the file has none"),
        "{error}"
    );
    let error = model(&scene(), &Declarations::default(), "schematic(", "bad.schi").unwrap_err();
    assert!(error.starts_with("bad.schi doesn't read:"), "{error}");
}

#[test]
fn a_mark_takes_in_its_parts_text_room_on_every_side_and_a_passives() {
    use scene_rust_proto::ledare::schematic::ScenePart;
    use symbol_rust_proto::ledare::schematic::GridBox;

    let grid_box = |min_x, min_y, max_x, max_y| GridBox {
        min_x,
        min_y,
        max_x,
        max_y,
        ..Default::default()
    };
    let marked = |kind: &str, body: GridBox, room: GridBox| {
        let scene_part = ScenePart {
            name: "P".into(),
            kind: kind.into(),
            r#box: MessageField::some(body),
            text_room: MessageField::some(room),
            ..Default::default()
        };
        super::part(&scene(), &scene_part, "").marked
    };
    // A MOSFET's box, 8..11 by 8..12 grid steps (160..220 by 160..240), with
    // its texts' room to the left, above and below.
    let mosfet = grid_box(8, 8, 11, 12);
    assert_eq!(
        marked("nmos", mosfet.clone(), grid_box(4, 9, 8, 11)),
        [80.0, 160.0, 220.0, 240.0],
        "a room to the left"
    );
    assert_eq!(
        marked("nmos", mosfet.clone(), grid_box(8, 5, 11, 8)),
        [160.0, 100.0, 220.0, 240.0],
        "a room above"
    );
    assert_eq!(
        marked("nmos", mosfet.clone(), grid_box(8, 12, 11, 15)),
        [160.0, 160.0, 220.0, 300.0],
        "a room below"
    );
    // A resistor's narrow box, its texts' room to the right.
    assert_eq!(
        marked("resistor", grid_box(8, 8, 10, 12), grid_box(10, 9, 14, 11)),
        [160.0, 160.0, 280.0, 240.0],
        "a passive's room"
    );
}

#[test]
fn a_scene_alone_has_its_parts_nets_and_anchors_and_no_intents() {
    let alone = scene_model(&scene());
    let parts: Vec<&str> = alone.parts.iter().map(|part| part.name.as_str()).collect();
    let nets: Vec<&str> = alone.nets.iter().map(|net| net.name.as_str()).collect();
    assert_eq!(parts, ["M1", "M2"]);
    assert_eq!(nets, ["a", "vss", "x", "y"]);
    assert!(alone.intents.is_empty() && alone.groups.is_empty());
    assert!(alone.file_name.is_empty());
    let at = |key: &str| {
        let found: Vec<[f64; 2]> = alone
            .anchors
            .iter()
            .filter(|(k, _)| k == key)
            .map(|(_, at)| *at)
            .collect();
        assert_eq!(found.len(), 1, "{key} once");
        found[0]
    };
    // A part at the middle of its box's top, a pin and a net at a pin.
    let pitch = schematic_svg::GRID_PITCH;
    assert_eq!(at("part:M1"), [9.5 * pitch, 8.0 * pitch]);
    assert_eq!(at("pin:M2.g"), [0.0, 0.0]);
    assert_eq!(at("net:x"), [0.0, 0.0]);
    assert_eq!(
        alone.anchors,
        model(&scene(), &declarations(), TEXT, "pair.schi")
            .unwrap()
            .anchors
    );
}

#[test]
fn validate_child_fields_accepts_placed_and_conditional_fields_and_rejects_unknown() {
    use scene_rust_proto::ledare::schematic::ScenePart;

    let text = r#"use_opt = p().opt

schematic(
    ports = [inp("a"), out("y")],
    parts = {
        "X1": instance(child("stage"), at = (10, 10)),
        "X2": instance(child("opt"), at = (20, 10), when = use_opt),
    },
)
"#;
    let scene = scene_rust_proto::ledare::schematic::Scene {
        module: "top".into(),
        parts: vec![ScenePart {
            name: "X1".into(),
            kind: "instance".into(),
            child_module: "stage".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let declarations = Declarations {
        module: "top".into(),
        parts: vec![procedural::Part {
            name: "X1".into(),
            part: Some(procedural::part::Part::Instance(Box::new(
                procedural::Instance {
                    child: "stage".into(),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let m = model(&scene, &declarations, text, "top.schi").unwrap();
    assert_eq!(m.parts[0].child_field, "stage");
    assert!(m.conditional_child_fields.contains("opt"));

    super::validate_child_fields(
        &m,
        "top",
        &[
            ("stage".into(), "//pkg:stage".into()),
            ("opt".into(), "//pkg:opt".into()),
        ],
    )
    .expect("placed and conditional fields are accepted");

    let err = super::validate_child_fields(&m, "top", &[("missing".into(), "//pkg:x".into())])
        .unwrap_err();
    assert!(err.contains("top") && err.contains("missing"), "{err}");
}

#[test]
fn port_items_follow_declaration_order_with_groups_lines_and_no_connect_ports() {
    use circuit_rust_proto::ledare::{Port, port as circuit_port};
    use declarations_rust_proto::ledare::procedural::{DeclaredPort, DeclaredPortGroup};

    let text = r#"schematic(
    ports = [
        port_group(
            "inputs",
            [
                inp("a", at = (4, 10)),
                inp("b", at = (4, 14)),
            ],
        ),
        ground("vss"),
        ground("sub", no_connect = True),
    ],
    parts = {},
)
"#;
    let place_at = |line: u32| {
        MessageField::some(Place {
            call: MessageField::some(Span {
                line,
                column: 1,
                ..Default::default()
            }),
            ..Default::default()
        })
    };
    let declarations = Declarations {
        module: "grouped".into(),
        ports: vec![
            DeclaredPort {
                port: MessageField::some(Port {
                    name: "a".into(),
                    direction: circuit_port::Direction::INPUT.into(),
                    group: "inputs".into(),
                    ..Default::default()
                }),
                place: place_at(6),
                ..Default::default()
            },
            DeclaredPort {
                port: MessageField::some(Port {
                    name: "b".into(),
                    direction: circuit_port::Direction::INPUT.into(),
                    group: "inputs".into(),
                    ..Default::default()
                }),
                place: place_at(7),
                ..Default::default()
            },
            DeclaredPort {
                port: MessageField::some(Port {
                    name: "vss".into(),
                    direction: circuit_port::Direction::INOUT.into(),
                    role: circuit_port::Role::GROUND.into(),
                    ..Default::default()
                }),
                place: place_at(10),
                ..Default::default()
            },
            DeclaredPort {
                port: MessageField::some(Port {
                    name: "sub".into(),
                    direction: circuit_port::Direction::INOUT.into(),
                    role: circuit_port::Role::GROUND.into(),
                    ..Default::default()
                }),
                no_connect: true,
                place: place_at(11),
                ..Default::default()
            },
        ],
        port_groups: vec![DeclaredPortGroup {
            name: "inputs".into(),
            place: place_at(3),
            ..Default::default()
        }],
        ..Default::default()
    };
    let m = model(&scene(), &declarations, text, "grouped.schi").unwrap();
    assert_eq!(m.port_items.len(), 3);
    match &m.port_items[0] {
        super::PortItem::Group(group) => {
            assert_eq!(group.name, "inputs");
            assert_eq!(group.line, 3);
            let names: Vec<(&str, u32, NetRole)> = group
                .ports
                .iter()
                .map(|p| (p.name.as_str(), p.line, p.role))
                .collect();
            assert_eq!(names, [("a", 6, NetRole::Input), ("b", 7, NetRole::Input)]);
        }
        other => panic!("expected group first, got {other:?}"),
    }
    match &m.port_items[1] {
        super::PortItem::Port(port) => {
            assert_eq!(
                (port.name.as_str(), port.line, port.role),
                ("vss", 10, NetRole::Ground)
            );
        }
        other => panic!("expected ungrouped vss, got {other:?}"),
    }
    match &m.port_items[2] {
        super::PortItem::Port(port) => {
            assert_eq!(
                (port.name.as_str(), port.line, port.role),
                ("sub", 11, NetRole::Ground)
            );
        }
        other => panic!("expected no_connect sub, got {other:?}"),
    }
    let net_a = m.nets.iter().find(|n| n.name == "a").unwrap();
    assert_eq!(net_a.group, "inputs");
    assert_eq!(net_a.line, 6);
    let net_sub = m.nets.iter().find(|n| n.name == "sub").unwrap();
    assert!(net_sub.is_port);
    assert_eq!(net_sub.role, NetRole::Ground);
    assert_eq!(net_sub.line, 11);
    assert!(net_sub.pins.is_empty());
}

#[test]
fn a_differential_pair_marks_its_parts_without_an_axis() {
    let text = "schematic(\n    ports = [inp(\"a\")],\n    parts = {},\n    intents = [\n        \
                differential_pair(part(\"M1\"), part(\"M2\"), doc = \"The mismatched input pair.\"),\n    ],\n)\n";
    let offset = text.find("differential_pair(").unwrap();
    let (line, column) = line_and_column(text, offset);
    let declarations = Declarations {
        intents: vec![DeclaredIntent {
            place: MessageField::some(Place {
                call: MessageField::some(Span {
                    line,
                    column,
                    ..Default::default()
                }),
                ..Default::default()
            }),
            intent: Some(declared_intent::Intent::DifferentialPair(Box::new(
                procedural::Pair {
                    a: "M1".into(),
                    b: "M2".into(),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let m = model(&scene(), &declarations, text, "diff.schi").expect("a model");
    assert_eq!(m.intents.len(), 1);
    let intent = &m.intents[0];
    assert_eq!(intent.word, "differential_pair");
    assert_eq!(intent.kind, "Differential pair");
    assert_eq!(intent.label, "M1 \u{21c4} M2");
    assert_eq!(
        intent.declaration,
        "differential_pair(part(\"M1\"), part(\"M2\"))"
    );
    assert_eq!(intent.reason, "The mismatched input pair.");
    assert_eq!(intent.parts, ["M1", "M2"]);
    assert_eq!(intent.boxes.len(), 2);
    assert!(intent.axis.is_none());
    assert_eq!(m.groups.len(), 1);
    assert_eq!(m.groups[0].label, "Differential pairs");
    assert_eq!(m.groups[0].intents, [0]);
}
