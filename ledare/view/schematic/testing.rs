// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Shared test fixtures for `schematic_view`: a pair schematic with parts,
//! nets, and intents in `.schi`, `Scene`, and `Declarations` form.

use buffa::MessageField;
use declarations_rust_proto::ledare::procedural::{
    self as procedural, Declarations, DeclaredIntent, Place, Span, declared_intent,
};
use scene_rust_proto::ledare::schematic::{
    LabelKind, PortDirection, ResolvedPin, Scene, SceneFlag, SceneLabel, ScenePart, SceneWire,
    SourceSpan,
};
use symbol_rust_proto::ledare::schematic::{GridBox, GridPoint};

use crate::model::line_and_column;

pub(crate) const TEXT: &str = r#"long = p().long

schematic(
    ports = [
        inp("a", at = (4, 10)),
        ground("vss"),
    ],
    parts = {
        "M1": nmos("core", w = 1000, l = 500, at = (10, 10), doc = "One side."),
        "M2": nmos("core", w = 1000, l = 500, at = (20, 10), flip = True),
    },
    intents = [
        symmetric(part("M1"), part("M2"), doc = "The two sides are mirror images."),
        sensitive(net("a")),
        forward_biased(term("M1.d"), why = "x falls below vss"),
        aging_critical(part("M2"), when = long, doc = "A long use."),
        moderate_match(
            [part("M1"), part("M2")],
            doc = """
                The pair moderate.

                A second paragraph.
            """,
        ),
    ],
    doc = """
        A pair for the view's tests.

        Its second paragraph, which the idle inspector leaves out.
    """,
)
"#;

fn grid_box(min_x: i32, min_y: i32, max_x: i32, max_y: i32) -> GridBox {
    GridBox {
        min_x,
        min_y,
        max_x,
        max_y,
        ..Default::default()
    }
}

fn pin(name: &str, net: &str) -> ResolvedPin {
    ResolvedPin {
        name: name.into(),
        net: net.into(),
        at: MessageField::some(GridPoint::default()),
        ..Default::default()
    }
}

fn mosfet(name: &str, x: i32, drain: &str, line: u32) -> ScenePart {
    ScenePart {
        name: name.into(),
        kind: "nmos".into(),
        device_class: "core".into(),
        size_text: "1/0.5".into(),
        size_formula: "1/0.5".into(),
        r#box: MessageField::some(grid_box(x - 2, 8, x + 1, 12)),
        pins: vec![
            pin("d", drain),
            pin("g", "a"),
            pin("s", "vss"),
            pin("b", "vss"),
        ],
        source: MessageField::some(SourceSpan {
            line,
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub(crate) fn scene() -> Scene {
    let mut m1 = mosfet("M1", 10, "x", 9);
    m1.doc = "One side.".into();
    // Its name and size stand right of it, in a room of their own.
    m1.text_room = MessageField::some(grid_box(11, 9, 14, 11));
    Scene {
        module: "pair".into(),
        doc: "A pair for the view's tests.\n\nIts second paragraph, which the idle inspector \
              leaves out."
            .into(),
        parts: vec![m1, mosfet("M2", 20, "y", 10)],
        wires: vec![SceneWire {
            net: "a".into(),
            ..Default::default()
        }],
        labels: vec![SceneLabel {
            net: "vss".into(),
            kind: LabelKind::GROUND.into(),
            ..Default::default()
        }],
        flags: vec![SceneFlag {
            port: "a".into(),
            direction: PortDirection::INPUT.into(),
            ..Default::default()
        }],
        legend: vec!["W/L in µm".into()],
        ..Default::default()
    }
}

/// The place of the entry of `TEXT` whose call starts with `call`.
fn place(call: &str) -> Place {
    let offset = TEXT.find(call).expect("the entry");
    let (line, column) = line_and_column(TEXT, offset);
    Place {
        call: MessageField::some(Span {
            line,
            column,
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// The declarations of a variant where `long` is false: every intent of
/// `TEXT` but the aging one.
pub(crate) fn declarations() -> Declarations {
    let declared = |call: &str, intent: declared_intent::Intent| DeclaredIntent {
        place: MessageField::some(place(call)),
        intent: Some(intent),
        ..Default::default()
    };
    Declarations {
        module: "pair".into(),
        intents: vec![
            declared(
                "symmetric(",
                declared_intent::Intent::Symmetric(Box::new(procedural::Pair {
                    a: "M1".into(),
                    b: "M2".into(),
                    ..Default::default()
                })),
            ),
            declared(
                "sensitive(",
                declared_intent::Intent::Sensitive(Box::new(procedural::Net {
                    net: "a".into(),
                    ..Default::default()
                })),
            ),
            declared(
                "forward_biased(",
                declared_intent::Intent::ForwardBiased(Box::new(procedural::ForwardBiased {
                    device: "M1".into(),
                    terminal: "d".into(),
                    why: "x falls below vss".into(),
                    ..Default::default()
                })),
            ),
            declared(
                "moderate_match(",
                declared_intent::Intent::ModerateMatch(Box::new(procedural::Preset {
                    members: vec!["M1".into(), "M2".into()],
                    ..Default::default()
                })),
            ),
        ],
        ..Default::default()
    }
}
