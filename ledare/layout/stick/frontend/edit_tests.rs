// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the track edits: how an edit reads and prints, the references
//! that a merge, a split and a move rewrite in the diagram's text, and which
//! points an edit leaves without an image anew.

use std::collections::BTreeMap;

use super::newly_unpaired;
use crate::tests::fixtures::{edited, schema};
use crate::*;

/// A diagram whose track edits rewrite references: a `mirror_y`'s `about`
/// and `within`, an ordered list, and columns' pins. Its symmetry isn't judged here:
/// [`apply`] reads the text alone.
const REFERENCES: &str = "layout(
    frames = [
        frame(
            columns = [
                left_end(top, bottom),
                a := column(net(\"vss\")),
                b := column(net(\"vss\")),
                right_end(top, bottom),
            ],
            rows = [
                top := rail(net(\"vss\"), a, b),
                t1 := track(wire(net(\"vss\"), a), wire(net(\"vss\"), b)),
                t2 := track(wire(net(\"vss\"), a)),
                t3 := track(wire(net(\"vss\"), b)),
                bottom := rail(net(\"vss\"), a, b),
            ],
            symmetry = [
                mirror_y(about = t2),
                mirror_y(within = [t1, t2]),
            ],
        ),
    ],
    statements = [
        top_to_bottom(t1, t3),
    ],
    interface = interface(
        exports = [
            expose(
                port(\"vss\"),
                pins = {
                    \"a\": between_joins(a, t2, bottom),
                    \"b\": between_joins(b, t1, bottom),
                },
            ),
        ],
        requires_from_parent = [
            connect(port(\"vss\"), all_pins = True),
        ],
    ),
)
";

#[test]
fn an_edit_prints_as_it_parses() {
    for written in [
        "move t1 --above=t2",
        "move t1 --below=t2",
        "merge t1 t2 --order=lower,upper,upper",
        "split t1 t0 --above --wires=1,3",
        "split t1 t0 --below --wires=2",
    ] {
        let words: Vec<&str> = written.split_whitespace().collect();
        assert_eq!(Edit::parse(&words).unwrap().to_string(), written);
    }
    for wrong in [
        "move t1",
        "move t1 --above=t2 --below=t3",
        "merge t1 t2",
        "merge t1 t2 --order=up",
        "split t1 t0 --wires=1",
        "split t1 t0 --above --wires=0",
        "turn t1",
        "move t1 --above=t2 --order=upper",
    ] {
        let words: Vec<&str> = wrong.split_whitespace().collect();
        assert!(Edit::parse(&words).is_err(), "{wrong}");
    }
}

#[test]
fn a_merge_renames_the_lower_track_where_its_references_keep_their_meaning() {
    let text = edited(REFERENCES, "merge t1 t2 --order=upper,upper,lower").unwrap();
    assert!(
        text.contains("\"a\": between_joins(a, t1, bottom),"),
        "{text}"
    );
    assert!(text.contains("mirror_y(about = t1),"), "{text}");
    assert!(text.contains("mirror_y(within = [t1, t1]),"), "{text}");
    assert!(
        text.contains(
            "t1 := track(wire(net(\"vss\"), a), wire(net(\"vss\"), b), wire(net(\"vss\"), a)),"
        ),
        "{text}"
    );
    assert!(!text.contains("t2"), "{text}");
    assert!(read(&text, &schema()).is_ok());
}

#[test]
fn a_split_extends_a_within_and_an_order_and_moves_a_pin_to_the_new_track() {
    let text = edited(REFERENCES, "split t1 t0 --above --wires=2").unwrap();
    assert!(
        text.contains("t0 := track(wire(net(\"vss\"), b)),"),
        "{text}"
    );
    assert!(
        text.contains("t1 := track(wire(net(\"vss\"), a)),"),
        "{text}"
    );
    assert!(
        text.contains("\"b\": between_joins(b, t0, bottom)"),
        "{text}"
    );
    assert!(text.contains("mirror_y(within = [t0, t2]),"), "{text}");
    assert!(
        text.contains("top_to_bottom(t1, t3),\n        top_to_bottom(t0, t3),"),
        "{text}"
    );
    assert!(read(&text, &schema()).is_ok());
    // The same split, the new track below, leaves `within` as it is: its
    // first is still `t1`, which stands above both.
    let text = edited(REFERENCES, "split t1 t0 --below --wires=2").unwrap();
    assert!(text.contains("mirror_y(within = [t1, t2]),"), "{text}");
}

#[test]
fn a_split_of_a_mirror_y_axis_is_refused() {
    let messages = edited(REFERENCES, "split t3 t4 --below --wires=1").unwrap_err();
    assert_eq!(messages.len(), 1, "{messages:?}");
    let messages = edited(
        &REFERENCES.replace(
            "t2 := track(wire(net(\"vss\"), a)),",
            "t2 := track(wire(net(\"vss\"), a), wire(net(\"vss\"), b)),",
        ),
        "split t2 t4 --below --wires=2",
    )
    .unwrap_err();
    assert_eq!(
        messages,
        [
            "this statement's axis lies on `t2`, which the split would make two tracks: split the \
          tracks around it instead"
        ]
    );
}

#[test]
fn a_split_undoes_a_merge_and_a_move_back_undoes_a_move() {
    // Without the pins and the axis, which a merge leaves on one track that
    // its split can't tell apart, and the order, which a split states of
    // both tracks.
    let text = REFERENCES
        .replace(
            "    interface = interface(\n        exports = [\n            expose(\n                port(\"vss\"),\n                pins = {\n                    \"a\": between_joins(a, t2, bottom),\n                    \"b\": between_joins(b, t1, bottom),\n                },\n            ),\n        ],\n        requires_from_parent = [\n            connect(port(\"vss\"), all_pins = True),\n        ],\n    ),\n",
            "",
        )
        .replace("                mirror_y(about = t2),\n", "")
        .replace("    statements = [\n        top_to_bottom(t1, t3),\n    ],\n", "");
    let merged = edited(&text, "merge t1 t2 --order=upper,lower,upper").unwrap();
    assert_eq!(
        edited(&merged, "split t1 t2 --below --wires=2").unwrap(),
        text
    );
    // Without the symmetry statement too, whose lines a move would change.
    let text = text.replace(
        "            symmetry = [\n                mirror_y(within = [t1, t2]),\n            ],\n",
        "",
    );
    let moved = edited(&text, "move t2 --below=t3").unwrap();
    assert_ne!(moved, text);
    assert_eq!(edited(&moved, "move t2 --above=t3").unwrap(), text);
}

/// A track edit in a row of cells' own lists, `above` and `below`: a move
/// and a merge, each kept in its list, the row's `mirrored` and `turned`
/// kept, the edited text read again.
#[test]
fn a_track_edit_in_a_row_of_cells_keeps_its_list_and_the_rows_turns() {
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(stages),
                right_end(stages),
            ],
            rows = [
                stages := cells(
                    \"X1 | X2\",
                    mirrored = [part(\"X1\")],
                    turned = {part(\"X1\"): 90, part(\"X2\"): 270},
                    above = [
                        ua1 := track(wire(net(\"a\"), contacts(stages))),
                        ua2 := track(wire(net(\"y\"), contacts(stages))),
                    ],
                    below = [
                        ub1 := track(wire(net(\"vdd\"), contacts(stages))),
                        ub2 := track(wire(net(\"vss\"), contacts(stages), layer = \"m3\")),
                    ],
                ),
            ],
        ),
    ],
)
";
    let moved = edit_text(
        text,
        &Edit::Move {
            track: "ua2".to_string(),
            to: Place::Above("ua1".to_string()),
        },
    )
    .unwrap();
    let merged = edit_text(
        &moved,
        &Edit::Merge {
            upper: "ub1".to_string(),
            lower: "ub2".to_string(),
            order: vec![Which::Upper, Which::Lower],
        },
    )
    .unwrap();
    let document = read(&merged, &schema()).unwrap();
    let [RowsEntry::Cells(stages)] = &document.layout.frames[0].thing.rows[..] else {
        panic!("one row of cells: {merged}");
    };
    let labels = |tracks: &[Labelled<Track>]| -> Vec<String> {
        tracks
            .iter()
            .map(|t| t.label.as_ref().unwrap().value.clone())
            .collect()
    };
    assert_eq!(labels(&stages.thing.above), ["ua2", "ua1"], "{merged}");
    assert_eq!(labels(&stages.thing.below), ["ub1"], "{merged}");
    assert_eq!(stages.thing.below[0].thing.wires.len(), 2, "{merged}");
    assert!(
        merged.contains(
            "mirrored = [part(\"X1\")],
                    turned = {part(\"X1\"): 90, part(\"X2\"): 270},"
        ),
        "{merged}"
    );
    // A move refuses to take a track out of the row's own list.
    let refused = edit_text(
        text,
        &Edit::Move {
            track: "ua1".to_string(),
            to: Place::Below("ub2".to_string()),
        },
    );
    assert!(refused.is_err(), "{refused:?}");
}

#[test]
fn a_point_is_known_by_what_made_it_not_by_its_words() {
    let (t1_a, t2_a) = (Span::new(10, 11), Span::new(20, 21));
    // Before a merge of `t1` and `t2`, `t2`'s join at `a` has no image.
    let before = [(t2_a, "\"vss\" at `a` on `t2`".to_string())];
    let aliases = [("t2".to_string(), "t1".to_string())];
    // After it, in a text whose ranges are 100 on, `t2`'s join is paired
    // and `t1`'s isn't: the same words, as `t2` reads as `t1`.
    let origin = BTreeMap::from([(Span::new(110, 111), t1_a), (Span::new(120, 121), t2_a)]);
    let after = [(Span::new(110, 111), "\"vss\" at `a` on `t1`".to_string())];
    assert_eq!(
        newly_unpaired(&before, &after, &origin, &aliases),
        after.to_vec()
    );
    // Where it is `t2`'s join that still has none, nothing is new.
    let after = [(Span::new(120, 121), "\"vss\" at `a` on `t1`".to_string())];
    assert!(newly_unpaired(&before, &after, &origin, &aliases).is_empty());
    // A point that no range of the given text made is new.
    let after = [(Span::new(130, 131), "\"vss\" at `b` on `t1`".to_string())];
    assert_eq!(
        newly_unpaired(&before, &after, &origin, &aliases),
        after.to_vec()
    );
}
