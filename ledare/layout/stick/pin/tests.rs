// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the pins, on diagrams read with pin_test.proto's parameters:
//! what a run takes out and writes, and what it leaves to the lowering,
//! of choices and expansions made by hand at the places of the diagrams'
//! derived sources.

use std::sync::Arc;

use buffa::MessageField;
use choices_rust_proto::ledare::stick::{DiagramChoices, FrameGap, Gap, Place, Room, RoomJoin};
use expansion_rust_proto::ledare::stick::{Expanded, Origin};
use graph_rust_proto::ledare::routing::{Graph, Node, Via, node};
use lowering_rust_proto::ledare::lowering::{
    FrameGapTaken, GapTaken, RoomTaken, RoomVia, cut_choice::Way,
};
use pin_report_rust_proto::ledare::stick::pin::item::Kind;
use stick_frontend::{DescriptorPool, DynamicMessage, Pdk, Schema, derived, read};

use crate::{Chosen, Pinned, holds, pin, strip, words};

const MESSAGE: &str = "ledare.stick_pin_test.PinTestParameters";

fn pool() -> Arc<DescriptorPool> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("PIN_TEST_DESCRIPTORS").expect("PIN_TEST_DESCRIPTORS");
    let path = runfiles.rlocation(&path).expect("the descriptor set");
    Arc::new(DescriptorPool::decode(&std::fs::read(path).unwrap()).unwrap())
}

fn schema() -> Schema {
    Schema::new(&pool(), MESSAGE, &[Pdk::new("gf180mcuD")]).unwrap()
}

/// A diagram of a frame between two rails, `top` and `bottom`, with
/// columns `c1` and `c2` of net "a", the tracks `tracks` between them, the
/// formulas `formulas` and the statements `statements`, after a file
/// comment, so that its derived source is no text of the file's.
fn diagram(formulas: &str, tracks: &str, statements: &str) -> String {
    format!(
        "# A fixture of the pins.

{formulas}
layout(
    frames = [
        frame(
            columns = [
                left_end(top, bottom),
                c1 := column(\"a\"),
                c2 := column(\"a\"),
                right_end(top, bottom),
            ],
            rows = [
                top := rail(\"a\", c1, c2),
{tracks}                bottom := rail(\"a\", c1, c2),
            ],
        ),
    ],
    statements = [
{statements}    ],
)
"
    )
}

/// The canonical text of `text`.
fn canonical(text: &str) -> String {
    stick_frontend::print(&read(text, &schema()).expect("the diagram reads"))
}

/// The range of the `nth` match of `needle` in `text`, from 0.
fn range(text: &str, needle: &str, nth: usize) -> (u32, u32) {
    let start = text
        .match_indices(needle)
        .nth(nth)
        .unwrap_or_else(|| panic!("{needle} #{nth} in {text}"))
        .0;
    (start as u32, (start + needle.len()) as u32)
}

/// A via of the graph, `name`, made by the join at `at`.
struct Made {
    name: &'static str,
    at: (u32, u32),
}

fn expanded(vias: &[Made]) -> Expanded {
    Expanded {
        graph: MessageField::some(Graph {
            nodes: vias
                .iter()
                .map(|v| Node {
                    kind: Some(node::Kind::Via(Box::new(Via {
                        name: v.name.to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }),
        provenance: vias
            .iter()
            .map(|v| Origin {
                name: v.name.to_string(),
                start: v.at.0,
                end: v.at.1,
                what: format!("the via {}", v.name),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// A room of `vias`, each a via's name, its place and its join's text, at
/// `way`.
fn room(way: Way, stated: bool, vias: &[(&str, (u32, u32), &str)]) -> Room {
    Room {
        taken: MessageField::some(RoomTaken {
            choice: vias[0].0.to_string(),
            vias: vias
                .iter()
                .map(|(name, ..)| RoomVia {
                    via: name.to_string(),
                    ..Default::default()
                })
                .collect(),
            way: way.into(),
            stated,
            ..Default::default()
        }),
        choice: MessageField::some(Place {
            name: vias[0].0.to_string(),
            what: format!("the via {}", vias[0].0),
            ..Default::default()
        }),
        vias: vias
            .iter()
            .map(|(name, at, join)| RoomJoin {
                via: MessageField::some(Place {
                    name: name.to_string(),
                    start: at.0,
                    end: at.1,
                    what: format!("the via {name}"),
                    ..Default::default()
                }),
                join: join.to_string(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

fn gap(upper: &str, lower: &str, nm: i64) -> Gap {
    Gap {
        taken: MessageField::some(GapTaken {
            upper: upper.to_string(),
            lower: lower.to_string(),
            nm,
            ..Default::default()
        }),
        statement: format!("exact_gap({upper}, {lower}, {nm})"),
        ..Default::default()
    }
}

/// `text` stripped and pinned with `chosen` of its stripped text's derived
/// source, which `chosen` is given.
fn pinned(text: &str, chosen: impl Fn(&str) -> Vec<Chosen>) -> Pinned {
    let schema = schema();
    let found = strip(text, "fixture.stk", &schema, "pinned").expect("it strips");
    let document = read(&found.text, &schema).expect("the stripped text reads");
    let places = derived(&document, None).expect("its derived source");
    pin(
        &found.text,
        "fixture.stk",
        &schema,
        "pinned",
        found.binding,
        &chosen(&places),
        found.removed,
    )
    .expect("it pins")
}

/// The choices of a drawing of `diagram("", tracks, "")`'s derived
/// source: `c1` and `c2` on `t1` and `t2` a room each, along x, and the
/// gaps between `top`, `bottom` at 500 nm.
fn two_rooms(places: &str) -> Vec<Chosen> {
    let (c1, c2) = (range(places, "c1", 2), range(places, "c2", 2));
    vec![Chosen {
        choices: DiagramChoices {
            source: "layout".to_string(),
            rooms: vec![
                room(Way::X, false, &[("v1", c1, "via(c1, cuts = \"two_x\")")]),
                room(Way::Y, false, &[("v2", c2, "via(c2, cuts = \"two_y\")")]),
            ],
            gaps: vec![gap("top", "bottom", 500)],
            ..Default::default()
        },
        expanded: expanded(&[Made { name: "v1", at: c1 }, Made { name: "v2", at: c2 }]),
    }]
}

const TRACK: &str = "                t1 := track(wire(\"a\", c1, c2)),\n";

#[test]
fn a_run_writes_the_rooms_and_the_gaps_that_the_lowering_chose() {
    let text = canonical(&diagram("", TRACK, ""));
    let found = pinned(&text, two_rooms);
    let expected = canonical(&diagram(
        "pinned = True\n",
        "                t1 := track(wire(\"a\", via(c1, cuts = \"two_x\" if pinned else None), \
         via(c2, cuts = \"two_y\" if pinned else None))),\n",
        "        exact_gap(top, bottom, 500, when = pinned),\n",
    ));
    assert_eq!(found.text, expected);
    assert_eq!(found.report.rooms, 2);
    assert_eq!(found.report.bound, "pinned = True");
    let kinds: Vec<_> = found
        .report
        .pinned
        .iter()
        .map(|i| i.kind.as_known())
        .collect();
    assert_eq!(kinds, [Some(Kind::CUTS), Some(Kind::CUTS), Some(Kind::GAP)]);
    // Each pin at its line of the text as written.
    let line = expected
        .lines()
        .position(|l| l.contains("exact_gap"))
        .unwrap() as u32
        + 1;
    assert_eq!(found.report.pinned[2].line, line);
    assert_eq!(
        found.report.pinned[2].text,
        "exact_gap(top, bottom, 500, when = pinned)"
    );
    assert!(words(&found.report, "fixture.stk").contains("2 rooms of vias' cuts on 2 joins"));
}

#[test]
fn a_run_again_strips_its_pins_and_writes_the_same_text() {
    let text = canonical(&diagram("", TRACK, ""));
    let first = pinned(&text, two_rooms);
    // Stripped, the pinned text is the text that the first run drew, its
    // bare columns bare again and its binding gone with its pins.
    let schema = schema();
    let again = strip(&first.text, "fixture.stk", &schema, "pinned").unwrap();
    assert_eq!(again.text, text);
    assert_eq!(again.removed, 3);
    let second = pinned(&first.text, two_rooms);
    assert_eq!(second.text, first.text);
    assert_eq!(second.report.stripped, 3);
    assert_eq!(second.report.pinned, first.report.pinned);
}

#[test]
fn a_switch_that_the_designer_binds_and_uses_keeps_its_formula_and_its_uses() {
    // The designer's own: a switch bound to a formula, a `when` on a track
    // and a `when` together with another switch, and gap statements under
    // it that aren't the pins' form, one with a `why`, one under `not`.
    let formulas = "pinned = p().flag or pdk() == \"gf180mcuD\"\nflag = p().flag\n";
    let tracks = "                t1 := track(wire(\"a\", c1, c2)),\n\
                  t2 := track(wire(\"a\", c1, c2), when = pinned and flag),\n";
    let statements = "        exact_gap(top, bottom, 400, why = \"the designer's\", when = pinned),\n\
                      least_gap(top, bottom, 100, when = not pinned),\n";
    let text = canonical(&diagram(formulas, tracks, statements));
    let found = pinned(&text, |places| {
        let c1 = range(places, "c1", 2);
        vec![Chosen {
            choices: DiagramChoices {
                source: "layout".to_string(),
                rooms: vec![room(
                    Way::X,
                    false,
                    &[("v1", c1, "via(c1, cuts = \"two_x\")")],
                )],
                gaps: vec![gap("top", "bottom", 500)],
                ..Default::default()
            },
            expanded: expanded(&[Made { name: "v1", at: c1 }]),
        }]
    });
    let expected = canonical(&diagram(
        formulas,
        "                t1 := track(wire(\"a\", via(c1, cuts = \"two_x\" if pinned else None), \
         c2)),\n                t2 := track(wire(\"a\", c1, c2), when = pinned and flag),\n",
        statements,
    ));
    assert_eq!(found.text, expected);
    assert_eq!(found.report.bound, "");
    // The gap is the designer's to state.
    let skipped: Vec<_> = found
        .report
        .skipped
        .iter()
        .map(|i| (i.text.as_str(), i.why.as_str()))
        .collect();
    assert_eq!(
        skipped,
        [(
            "the gap between top and bottom",
            "the diagram's `exact_gap` of them states it"
        )]
    );
    assert_eq!(found.report.stated_gaps, 1);
    // A run again takes out its own pin alone.
    let again = strip(&found.text, "fixture.stk", &schema(), "pinned").unwrap();
    assert_eq!(again.text, text);
    assert_eq!(again.binding, None);
}

#[test]
fn a_join_that_takes_no_pin_leaves_its_rooms_open_and_is_listed() {
    // t1's c1 writes its own cuts; t2's c1 and c2 are one room, of which
    // c2's join makes a via that no room is of; t3's c1 and c2 rooms chose
    // different ways on one join's vias, as a set's contacts may; t4's c2
    // took one cut's room.
    let tracks = "                t1 := track(wire(\"a\", via(c1, cuts = \"two_y\"), c2)),\n\
                  t2 := track(wire(\"a\", c1, c2)),\n\
                  t3 := track(wire(\"a\", c1, c2)),\n\
                  t4 := track(wire(\"a\", c1, c2)),\n";
    let text = canonical(&diagram("", tracks, ""));
    let found = pinned(&text, |places| {
        let at = |needle: &str, nth: usize| range(places, needle, nth);
        // Each track's joins: c1 and c2 are each named at their columns, on
        // the top rail, then on each track in turn.
        let t1c1 = at("via(c1, cuts = \"two_y\")", 0);
        let (t2c1, t2c2) = (at("c1", 3), at("c2", 3));
        let (t3c1, t3c2) = (at("c1", 4), at("c2", 4));
        let t4c2 = at("c2", 5);
        vec![Chosen {
            choices: DiagramChoices {
                source: "layout".to_string(),
                rooms: vec![
                    room(Way::Y, true, &[("s1", t1c1, "")]),
                    room(
                        Way::X,
                        false,
                        &[
                            ("v21", t2c1, "via(c1, cuts = \"two_x\")"),
                            ("v22", t2c2, "via(c2, cuts = \"two_x\")"),
                        ],
                    ),
                    room(Way::X, false, &[("v31", t3c1, "via(c1, cuts = \"two_x\")")]),
                    room(Way::Y, false, &[("v32", t3c1, "via(c1, cuts = \"two_y\")")]),
                    room(Way::X, false, &[("v33", t3c2, "via(c2, cuts = \"two_x\")")]),
                    room(
                        Way::ONE_CUT,
                        false,
                        &[("v42", t4c2, "via(c2, cuts = \"one\")")],
                    ),
                ],
                ..Default::default()
            },
            expanded: expanded(&[
                Made {
                    name: "s1",
                    at: t1c1,
                },
                Made {
                    name: "v21",
                    at: t2c1,
                },
                Made {
                    name: "v22",
                    at: t2c2,
                },
                Made {
                    name: "x22",
                    at: t2c2,
                },
                Made {
                    name: "v31",
                    at: t3c1,
                },
                Made {
                    name: "v32",
                    at: t3c1,
                },
                Made {
                    name: "v33",
                    at: t3c2,
                },
                Made {
                    name: "v42",
                    at: t4c2,
                },
            ]),
        }]
    });
    // t3's c2 alone is pinned: its room's one join takes it.
    let expected = canonical(&diagram(
        "pinned = True\n",
        "                t1 := track(wire(\"a\", via(c1, cuts = \"two_y\"), c2)),\n\
                         t2 := track(wire(\"a\", c1, c2)),\n\
                         t3 := track(wire(\"a\", c1, via(c2, cuts = \"two_x\" if pinned else \
         None))),\n\
                         t4 := track(wire(\"a\", c1, c2)),\n",
        "",
    ));
    assert_eq!(found.text, expected);
    assert_eq!(found.report.rooms, 1);
    assert_eq!(found.report.stated_rooms, 1);
    let skipped: Vec<_> = found
        .report
        .skipped
        .iter()
        .map(|i| (i.kind.as_known(), i.text.as_str(), i.why.as_str()))
        .collect();
    let line = |track: &str| expected.lines().position(|l| l.contains(track)).unwrap() + 1;
    assert_eq!(
        skipped,
        [
            (
                Some(Kind::CUTS),
                "c2",
                "it makes a via whose cuts the lowering chooses no room for (x22), which its \
                 `cuts` would name too"
            ),
            (
                Some(Kind::CUTS),
                "c1",
                "its vias' rooms chose different ways (two_x, two_y), which one `cuts` can't \
                 state"
            ),
            (
                Some(Kind::ROOM),
                "the via v21",
                &*format!("its via's join at {}:43, c2, takes no pin", line("t2 := "))
            ),
            (
                Some(Kind::ROOM),
                "the via v31",
                &*format!("its via's join at {}:39, c1, takes no pin", line("t3 := "))
            ),
            (
                Some(Kind::ROOM),
                "the via v32",
                &*format!("its via's join at {}:39, c1, takes no pin", line("t3 := "))
            ),
            (
                Some(Kind::ROOM),
                "the via v42",
                "the solve chose one cut's room, which a pin would state as a single cut that \
                 the block accepts, an opt-out of the redundant cuts' rule that is the \
                 designer's to state (`cuts = \"one\"`, with its exceptions entry)"
            ),
        ]
    );
}

#[test]
fn a_frames_gap_is_pinned_by_their_labels_and_one_without_a_label_is_listed() {
    let text = canonical(&diagram("", TRACK, ""));
    let found = pinned(&text, |_| {
        vec![Chosen {
            choices: DiagramChoices {
                source: "layout".to_string(),
                frame_gaps: vec![FrameGap {
                    taken: MessageField::some(FrameGapTaken {
                        left: "top".to_string(),
                        right: "top_1".to_string(),
                        nm: 700,
                        ..Default::default()
                    }),
                    statement: "exact_gap(<label>, <label>, 700)".to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            expanded: Expanded::default(),
        }]
    });
    // Nothing pinned, so nothing bound.
    assert_eq!(found.text, text);
    assert_eq!(found.report.skipped.len(), 1);
    assert_eq!(
        found.report.skipped[0].kind.as_known(),
        Some(Kind::FRAME_GAP)
    );
    assert!(
        found.report.skipped[0]
            .why
            .starts_with("a frame without a label")
    );
}

#[test]
fn a_switch_that_is_false_in_the_variant_is_told() {
    let schema = schema();
    let text = canonical(&diagram(
        "pinned = p().flag\n",
        "                t1 := track(wire(\"a\", c1, c2), when = pinned),\n",
        "",
    ));
    let mut parameters = DynamicMessage::new_by_name(pool(), MESSAGE).unwrap();
    let gf180 = || Pdk::new("gf180mcuD");
    assert_eq!(
        holds(
            &text,
            "fixture.stk",
            &schema,
            "pinned",
            &parameters,
            gf180()
        )
        .unwrap(),
        Some(false)
    );
    parameters
        .merge_with_options(&[0x08, 0x01], &build_decode::options())
        .unwrap();
    assert_eq!(
        holds(
            &text,
            "fixture.stk",
            &schema,
            "pinned",
            &parameters,
            gf180()
        )
        .unwrap(),
        Some(true)
    );
    // Unbound, it is the run's to bind.
    assert_eq!(
        holds(
            &text,
            "fixture.stk",
            &schema,
            "unbound",
            &parameters,
            gf180()
        )
        .unwrap(),
        None
    );
}

#[test]
fn a_switch_that_names_a_thing_is_refused() {
    let text = canonical(&diagram("", TRACK, ""));
    let refused = strip(&text, "fixture.stk", &schema(), "t1").unwrap_err();
    assert!(refused.words().contains("`t1` names a thing or a subcell"));
}

#[test]
fn a_run_with_no_pin_to_write_keeps_the_designers_formula_of_its_switch() {
    // An earlier run's pin under a switch of the designer's formula, which
    // only that pin reads; the drawing now chooses nothing that a pin
    // states: the run refuses rather than write the diagram without the
    // binding, which a later run would bind `True`.
    let text = canonical(&diagram(
        "pinned = p().flag\n",
        "                t1 := track(wire(\"a\", via(c1, cuts = \"two_x\" if pinned else None), \
         c2)),\n",
        "",
    ));
    let schema = schema();
    let found = strip(&text, "fixture.stk", &schema, "pinned").unwrap();
    assert!(found.binding.is_some());
    let nothing = vec![Chosen {
        choices: DiagramChoices {
            source: "layout".to_string(),
            ..Default::default()
        },
        expanded: Expanded::default(),
    }];
    let refused = pin(
        &found.text,
        "fixture.stk",
        &schema,
        "pinned",
        found.binding,
        &nothing,
        found.removed,
    )
    .unwrap_err();
    assert!(
        refused.words().contains("the diagram is left as it is"),
        "{}",
        refused.words()
    );
    // A binding of `True`, the run's own, goes with its pins.
    let text = canonical(&diagram(
        "pinned = True\n",
        "                t1 := track(wire(\"a\", via(c1, cuts = \"two_x\" if pinned else None), \
         c2)),\n",
        "",
    ));
    let found = strip(&text, "fixture.stk", &schema, "pinned").unwrap();
    let written = pin(
        &found.text,
        "fixture.stk",
        &schema,
        "pinned",
        found.binding,
        &nothing,
        found.removed,
    )
    .unwrap();
    assert_eq!(written.text, canonical(&diagram("", TRACK, "")));
}
