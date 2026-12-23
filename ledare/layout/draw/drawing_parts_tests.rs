// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of a drawing's parts (drawing_parts.rs): of a diagram of two
//! frames, its frames and items and their members, and the request's
//! levels; of a diagram of one frame and of a script, items alone.

use super::*;
use expansion_rust_proto::ledare::stick::{ColumnIndex, FrameIndex, Origin, TrackIndex, WireIndex};
use graph_rust_proto::ledare::routing::{Graph, Segment};

fn origin(name: &str, start: u32, end: u32, row: &str) -> Origin {
    Origin {
        name: name.to_string(),
        start,
        end,
        what: format!("what {name} is"),
        row: row.to_string(),
        ..Default::default()
    }
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| n.to_string()).collect()
}

/// Two frames, `a` at bytes 10 to 100 and `b` at 110 to 200: `a` with a
/// track `t` whose wire stops at `n1` and `n2`, a column `c` of `n2`, a
/// segment `s1` from `n1` to `n2`, and a band `g`'s rail; `b` with an entry
/// of its own, `o1`; and a strap of the layout's own, at 210 to 230, that
/// makes `strap.x/g` and `strap.x/h`.
fn two_frames() -> Expanded {
    let mut expanded = Expanded {
        provenance: vec![
            origin("n1", 20, 25, ""),
            origin("n2", 26, 28, ""),
            origin("s1", 20, 25, ""),
            origin("native.g.rail", 30, 40, "g"),
            origin("o1", 120, 130, ""),
            origin("strap.x/g", 210, 230, ""),
            origin("strap.x/h", 210, 230, ""),
        ],
        frames: vec![
            FrameIndex {
                name: "a".into(),
                start: 10,
                end: 100,
                tracks: vec![TrackIndex {
                    label: "t".into(),
                    wires: vec![WireIndex {
                        stops: names(&["n1", "n2"]),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                columns: vec![ColumnIndex {
                    label: "c".into(),
                    nodes: names(&["n2"]),
                    ..Default::default()
                }],
                ..Default::default()
            },
            FrameIndex {
                name: "b".into(),
                start: 110,
                end: 200,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    *expanded.graph.get_or_insert_default() = Graph {
        segments: vec![Segment {
            name: "s1".into(),
            start: "n1".into(),
            end: "n2".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    expanded
}

#[test]
fn a_diagrams_items_are_its_tracks_columns_bands_and_entries_each_of_its_frame() {
    let found = DrawingParts::of(&two_frames(), false);
    let item = |kind: Kind, members: &[&str], frame: Option<usize>| Item {
        kind,
        members: names(members),
        frame,
    };
    assert_eq!(
        found.items,
        [
            // A node of each holder that holds it, and a segment of the
            // holder of both its ends.
            item(Kind::Track("t".into()), &["n1", "n2", "s1"], Some(0)),
            item(Kind::Column("c".into()), &["n2"], Some(0)),
            // A placed row's object of its band, with the band's offset.
            item(
                Kind::Band("g".into()),
                &["native.g.rail", "$row.g"],
                Some(0)
            ),
            // An entry's names by its range, of the frame that holds it,
            // or of none, the layout's own.
            item(
                Kind::Entry {
                    first: "o1".into(),
                    start: 120,
                    end: 130
                },
                &["o1"],
                Some(1)
            ),
            item(
                Kind::Entry {
                    first: "strap.x/g".into(),
                    start: 210,
                    end: 230
                },
                &["strap.x/g", "strap.x/h"],
                None
            ),
        ]
    );
    // A frame's members are its items', each once, and its offset.
    assert_eq!(
        found.frames,
        [
            Frame {
                name: "a".into(),
                start: 10,
                end: 100,
                members: names(&["n1", "n2", "s1", "native.g.rail", "$row.g", "$frame.a"]),
            },
            Frame {
                name: "b".into(),
                start: 110,
                end: 200,
                members: names(&["o1", "$frame.b"]),
            },
        ]
    );
    // The request's levels: the frames', then the items', each part by
    // its words without a place.
    let parts = found.parts();
    let keys = |level: &[Part]| -> Vec<String> { level.iter().map(|p| p.name.clone()).collect() };
    assert_eq!(parts.levels.len(), 2);
    assert_eq!(keys(&parts.levels[0]), ["the frame `a`", "the frame `b`"]);
    assert_eq!(
        keys(&parts.levels[1]),
        [
            "the track `t`",
            "the column `c`",
            "the band `g`",
            "the entry that makes o1",
            "the entry that makes strap.x/g",
        ]
    );
}

#[test]
fn a_diagram_of_one_frame_and_a_script_have_items_alone() {
    // One frame: no level of frames, and no item of a frame.
    let mut one = two_frames();
    one.frames.truncate(1);
    let found = DrawingParts::of(&one, false);
    assert!(found.frames.is_empty());
    assert!(found.items.iter().all(|item| item.frame.is_none()));
    assert_eq!(found.parts().levels.len(), 1);
    // A script: no frames, and no tracks or columns, so that each name is
    // of its band or of the word's call that makes it.
    let found = DrawingParts::of(&two_frames(), true);
    assert!(found.frames.is_empty());
    let kinds: Vec<String> = found.items.iter().map(Item::key).collect();
    assert_eq!(
        kinds,
        [
            "the entry that makes n1",
            "the entry that makes n2",
            "the band `g`",
            "the entry that makes o1",
            "the entry that makes strap.x/g",
        ]
    );
    // `n1` and `s1` share their call's range, so one entry holds both.
    assert_eq!(found.items[0].members, names(&["n1", "s1"]));
    // Nothing to narrow by: no levels.
    assert!(DrawingParts::default().parts().is_empty());
}

#[test]
fn a_straps_piece_to_a_column_is_the_straps_not_the_columns() {
    // `strap(net("vss"), g1, v, g2, layer = "m3")` between two frames, `v` a
    // column of frame `b` (Sol's review of #301): the strap's piece from
    // its landing on `g1` to `v`'s station on its line has one end that
    // `v` holds and one that nothing holds, so it is of the strap's entry,
    // of no frame, with the landing; only the station, which the column
    // holds, is the column's, of frame `b`.
    let mut expanded = two_frames();
    expanded.frames[1].columns.push(ColumnIndex {
        label: "v".into(),
        nodes: names(&["v@strap"]),
        ..Default::default()
    });
    expanded.provenance.extend([
        origin("strap.x/g1", 210, 230, ""),
        origin("v@strap", 225, 226, ""),
        origin("strap.x/g1-v", 210, 230, ""),
    ]);
    expanded
        .graph
        .get_or_insert_default()
        .segments
        .push(Segment {
            name: "strap.x/g1-v".into(),
            start: "strap.x/g1".into(),
            end: "v@strap".into(),
            ..Default::default()
        });
    let found = DrawingParts::of(&expanded, false);
    let item = |name: &str| {
        found
            .items
            .iter()
            .find(|item| item.members.iter().any(|m| m == name))
            .unwrap_or_else(|| panic!("{name}'s item"))
    };
    assert_eq!(item("strap.x/g1-v").key(), "the entry that makes strap.x/g");
    assert_eq!(item("strap.x/g1-v").frame, None);
    assert_eq!(item("strap.x/g1").key(), "the entry that makes strap.x/g");
    assert_eq!(item("v@strap").key(), "the column `v`");
    assert_eq!(item("v@strap").frame, Some(1));
    assert!(
        !found.frames[1]
            .members
            .contains(&"strap.x/g1-v".to_string())
    );
}
