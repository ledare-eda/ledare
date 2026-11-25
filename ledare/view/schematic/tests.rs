//! Tests of the view's model and HTML, on a scene, declarations and a
//! `.schi` text of their own; the build's views of a fixture block are
//! ledare/tests/schematic_view_test's, and the script's are
//! schematic_view_test.mjs's.

use buffa::MessageField;
use declarations_rust_proto::ledare::procedural::{
    self as procedural, Declarations, DeclaredIntent, Place, Span, declared_intent,
};
use scene_rust_proto::ledare::schematic::{
    LabelKind, PortDirection, ResolvedPin, Scene, SceneFlag, SceneLabel, ScenePart, SceneWire,
    SourceSpan,
};
use symbol_rust_proto::ledare::schematic::{GridBox, GridPoint};

use crate::html;
use crate::model::{self, ABSENT_GROUP, NetRole, line_and_column};

const TEXT: &str = r#"long = p().long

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
        symmetric("M1", "M2", doc = "The two sides are mirror images."),
        sensitive("a"),
        forward_biased("M1", "d", why = "x falls below vss"),
        aging_critical("M2", when = long, doc = "A long use."),
        moderate_match(
            ["M1", "M2"],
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

fn scene() -> Scene {
    let mut m1 = mosfet("M1", 10, "x", 9);
    m1.doc = "One side.".into();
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
fn declarations() -> Declarations {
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

#[test]
fn the_model_joins_the_scene_the_declarations_and_the_file() {
    let model = model::model(&scene(), &declarations(), TEXT, "pair.schi").expect("a model");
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
    let model = model::model(&scene(), &declarations, text, "x.schi").unwrap();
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
    let error = model::model(&scene(), &declarations, TEXT, "pair.schi").unwrap_err();
    assert!(
        error.contains("pair.schi:2:1, where the file has none"),
        "{error}"
    );
    let error =
        model::model(&scene(), &Declarations::default(), "schematic(", "bad.schi").unwrap_err();
    assert!(error.starts_with("bad.schi doesn't read:"), "{error}");
}

fn fragment(id: &str) -> String {
    let model = model::model(&scene(), &declarations(), TEXT, "pair.schi").unwrap();
    html::fragment(
        &model,
        &html::Heading {
            title: "pair".into(),
            pdk: "sky130A".into(),
        },
        "<svg class=\"schematic\" viewBox=\"0 0 600 300\"></svg>",
        [0.0, 0.0, 600.0, 300.0],
        id,
        480,
    )
}

/// Each rule of the `<style>` elements of `html`, its selectors.
fn selectors(html: &str) -> Vec<String> {
    let mut found = Vec::new();
    for style in html.split("<style>").skip(1) {
        let css = style.split("</style>").next().unwrap();
        for rule in css.split('}') {
            let Some((selectors, _)) = rule.split_once('{') else {
                continue;
            };
            // The selectors of a list, split at its commas outside
            // brackets, as `:is(.a,.b)` holds some.
            let mut depth = 0;
            let mut start = 0;
            for (at, character) in selectors.char_indices() {
                match character {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    ',' if depth == 0 => {
                        found.push(selectors[start..at].trim().to_owned());
                        start = at + 1;
                    }
                    _ => {}
                }
            }
            found.push(selectors[start..].trim().to_owned());
        }
    }
    found
}

#[test]
fn the_fragment_is_scoped_to_its_root_and_holds_no_alpine() {
    let html = fragment("view-1");
    assert!(html.starts_with(r#"<div id="view-1" class="schematic-view" tabindex="-1">"#));
    for selector in selectors(&html) {
        assert!(selector.starts_with("#view-1"), "unscoped `{selector}`");
    }
    assert!(html.contains("height:480px"));
    // What is marked on the drawing is coloured, and nothing of it is
    // dimmed: no rule of the drawing's sets an opacity.
    let style = html
        .split("<style>")
        .nth(1)
        .unwrap()
        .split("</style>")
        .next()
        .unwrap();
    for rule in style.split('}') {
        if let Some((selectors, declarations)) = rule.split_once('{')
            && selectors.contains("svg.schematic")
        {
            assert!(
                !declarations.contains("opacity"),
                "`{rule}` dims the drawing"
            );
        }
    }
    assert!(!html.contains("Alpine has already been initialized"));
    // Nothing that a page loads from elsewhere.
    for loads in [" src=", " href=", "@import", "url("] {
        assert!(!html.contains(loads), "{loads}");
    }
    // The panel waits in a template, which the script mounts.
    assert_eq!(html.matches("<template class=\"panes\">").count(), 1);
    assert!(html.contains(r#"x-data="$el.ledareSchematicView()""#));
    assert!(html.contains(r#"x-on:click="pin($el)""#));
    // The badge, the idle entry with the doc's first paragraph alone.
    assert!(html.contains("pair \u{b7} sky130A"));
    assert!(html.contains("A pair for the view's tests."));
    assert!(!html.contains("Its second paragraph"));
    // An entry of each part, net and intent, and their places.
    for entry in [
        r#"data-kind="part" data-name="M1""#,
        r#"data-kind="net" data-name="vss""#,
        r#"data-kind="intent" data-name="3""#,
    ] {
        assert!(html.contains(entry), "{entry}");
    }
    assert!(html.contains("pair.schi:13"));
    assert!(html.contains(
        "This variant lacks it: its <code>when</code>, <code>long</code>, is false here."
    ));
    assert!(html.contains(
        "<div class=\"why\">The pair moderate.</div><div class=\"why\">A second paragraph.</div>"
    ));
    // A mark of each present intent with parts, none of an absent one.
    assert!(html.contains(r#"<g data-intent="0"><rect "#));
    // Each of its elements closed, as no SVG element is void in HTML.
    let mark = html.split(r#"<g data-intent="0">"#).nth(1).unwrap();
    let mark = mark.split("</g>").next().unwrap();
    assert_eq!(
        mark.matches("<rect ").count(),
        mark.matches("</rect>").count()
    );
    assert_eq!(mark.matches("<rect ").count(), 2);
    assert_eq!(mark.matches("<line ").count(), 1);
    assert_eq!(mark.matches("</line>").count(), 1);
    assert!(!html.contains(r#"<g data-intent="3">"#));
    assert!(html.contains(r#"<svg class="marks" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 600 300" aria-hidden="true">"#));
}

#[test]
fn the_page_holds_alpine_once_after_its_fragment() {
    let fragment = fragment("view-2");
    let page = html::page("pair schematic", &fragment);
    assert!(page.starts_with("<!DOCTYPE html>"));
    assert_eq!(
        page.matches("Alpine has already been initialized").count(),
        1
    );
    let at_fragment = page.find("id=\"view-2\"").unwrap();
    let at_alpine = page.find("Alpine has already been initialized").unwrap();
    assert!(
        at_fragment < at_alpine,
        "Alpine starts after the fragment's script"
    );
    assert!(page.contains("color-scheme:light dark"));
    assert!(!html::ALPINE.contains("</script"));
}

#[test]
fn the_json_names_what_the_script_marks() {
    let model = model::model(&scene(), &declarations(), TEXT, "pair.schi").unwrap();
    let json = html::json(&model);
    assert!(json.starts_with(r#"{"parts":["M1","M2"],"nets":["a","vss","x","y"],"intents":["#));
    assert!(json.contains(r#"{"parts":[],"nets":[],"present":false}"#));
    assert!(!json.contains('<'));
}

#[test]
fn ids_and_arguments() {
    assert!(html::valid_id("a-1_b"));
    assert!(!html::valid_id("1a"));
    assert!(!html::valid_id("a b"));
    assert_eq!(
        html::default_id("latch bare", "0123456789abcdef"),
        "schematic-view-latch-bare-01234567"
    );
    let parsed = crate::parse(
        [
            "--scene=s.binpb",
            "--declarations=d.binpb",
            "--schematic=b.schi",
            "--output=o.html",
            "--fragment",
            "--id=v",
            "--height=300",
            "--pdk=sky130A",
        ]
        .map(String::from),
    )
    .unwrap();
    assert!(parsed.fragment);
    assert_eq!(parsed.options.id.as_deref(), Some("v"));
    assert_eq!(parsed.options.height, 300);
    assert_eq!(parsed.pdk, "sky130A");
    for bad in [
        vec!["--scene=s"],
        vec![
            "--scene=s",
            "--declarations=d",
            "--schematic=b",
            "--output=o",
            "--height=0",
        ],
        vec![
            "--scene=s",
            "--declarations=d",
            "--schematic=b",
            "--output=o",
            "--id=1",
        ],
        vec!["--nope"],
    ] {
        assert!(crate::parse(bad.into_iter().map(String::from)).is_err());
    }
}
