//! Unit tests for [`crate::model`].

use buffa::MessageField;
use declarations_rust_proto::ledare::procedural::{
    self as procedural, Declarations, DeclaredIntent, Place, Span, declared_intent,
};

use super::{ABSENT_GROUP, NetRole, line_and_column, model};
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
    assert_eq!(pair.declaration, "symmetric(\"M1\", \"M2\")");
    assert_eq!(pair.reason, "The two sides are mirror images.");
    assert_eq!(pair.parts, ["M1", "M2"]);
    assert_eq!(pair.line, 13);
    assert_eq!(pair.boxes.len(), 2);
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
        "forward_biased(\"M1\", \"d\", why = \"\u{2026}\")"
    );
    assert_eq!(junction.reason, "x falls below vss");
    assert_eq!(junction.parts, ["M1"]);
    assert_eq!(junction.nets, ["x"], "the terminal's net");

    // The variant lacks the aging intent: it marks nothing, and says why.
    let aging = &model.intents[3];
    assert!(!aging.present);
    assert!(aging.parts.is_empty() && aging.boxes.is_empty());
    assert_eq!(aging.when, "long");
    assert_eq!(aging.declaration, "aging_critical(\"M2\", when = long)");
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
                preset_match([\"M1\", \"M2\"], level = p().level),\n    ],\n)\n";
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
        "preset_match([\"M1\", \"M2\"], level = p().level)"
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
