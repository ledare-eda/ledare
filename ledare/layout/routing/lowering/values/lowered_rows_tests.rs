// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! rows.py's records and what they say: the matched pins, the free gaps
//! between rows and between frames, the frames' aligned rows, each gap's
//! rows, and the objects' names, each held to an answer recorded from
//! rows.py, which holds the same records on the caller's side.

use super::*;

fn shape(layer: &str) -> Shape {
    Shape::new(layer, Rect::new(0, 0, 10, 10), "")
}

fn contact(name: &str, matched: bool) -> Contact {
    Contact {
        name: name.into(),
        shape: shape("m1"),
        region: Rect::new(0, 0, 10, 10),
        kind: Kind::Sd,
        up: Some(true),
        matched,
        upright: false,
        no_cuts: Vec::new(),
        checked_site: None,
        continuable: None,
    }
}

fn row(name: &str, frame: &str, contacts: Vec<Contact>) -> Row {
    Row {
        name: name.into(),
        offset: 0,
        envelope: Rect::new(0, 0, 100, 100),
        frame: frame.into(),
        rail: None,
        contacts,
        clearance: 0,
        markers: Vec::new(),
    }
}

fn frame(name: &str, rows: &[&str]) -> Frame {
    Frame {
        name: name.into(),
        rows: rows.iter().map(|r| r.to_string()).collect(),
        offset: 0,
        envelope: Rect::new(0, 0, 100, 100),
        extent: Rect::new(0, 0, 100, 100),
        shapes: Vec::new(),
        cells: Vec::new(),
        fill_markers: Vec::new(),
        bridges: Vec::new(),
        device_class: String::new(),
    }
}

fn rows(
    rows: Vec<Row>,
    frames: Vec<Frame>,
    stated: Vec<Gap>,
    frame_gaps: Vec<Gap>,
    align: Option<Align>,
) -> Rows {
    Rows {
        rows,
        frames,
        pins: Ordered::new(),
        objects: Ordered::new(),
        anchors: Ordered::new(),
        owners: Ordered::new(),
        edges: Ordered::new(),
        reaches: Vec::new(),
        stepped: Vec::new(),
        least: Vec::new(),
        beyond: Vec::new(),
        marker_bounds: Vec::new(),
        viewed: Ordered::default(),
        stated,
        frame_gaps,
        align,
        shapes: Vec::new(),
        matched_groups: Vec::new(),
        placed_channels: Vec::new(),
        fingers: Vec::new(),
    }
}

#[test]
fn the_matched_pins_are_the_matched_contacts() {
    let given = rows(
        vec![
            row("upper", "", vec![contact("a", true), contact("b", false)]),
            row("lower", "", vec![contact("c", true), contact("a", true)]),
        ],
        Vec::new(),
        vec![Gap::Pinned(0)],
        Vec::new(),
        None,
    );
    assert_eq!(
        given.matched(),
        BTreeSet::from(["a".to_string(), "c".to_string()])
    );
    assert_eq!(given.rows[0].obstacle(), "row.upper");
    assert_eq!(given.rows[0].contacts[1].obstacle(), "native.b");
}

#[test]
fn the_rails_are_each_tap_rows_and_each_rail_pin_of_a_row_of_cells() {
    // A tap row's rail, which lies across whatever its contact or its
    // metal's shape, then a row of cells: X1's vss pin spans it (a rail)
    // along its bottom, its a pin doesn't (a terminal); X2's vss, turned a
    // quarter, stands upright as its contact says, square as its metal
    // is; X3's, as drawn, lies across, though its metal is taller than it
    // is wide, as in a narrow cell. A transistor row's contacts are no
    // rails.
    let of = |name: &str, kind: Kind, rect: Rect, upright: bool| Contact {
        kind,
        up: None,
        shape: Shape::new("m1", rect, "vss"),
        region: rect,
        upright,
        no_cuts: Vec::new(),
        ..contact(name, false)
    };
    let mut tap = row("tap", "", vec![contact("tap.a", false)]);
    tap.rail = Some(of("tap.rail", Kind::Rail, Rect::new(0, 0, 100, 1000), true));
    let cells = row(
        "cells",
        "",
        vec![
            of(
                "cells.X1.vss",
                Kind::Rail,
                Rect::new(0, 0, 4000, 340),
                false,
            ),
            of(
                "cells.X1.a",
                Kind::Terminal,
                Rect::new(0, 0, 100, 400),
                false,
            ),
            of(
                "cells.X2.vss",
                Kind::Rail,
                Rect::new(4660, 0, 5000, 340),
                true,
            ),
            of(
                "cells.X3.vss",
                Kind::Rail,
                Rect::new(0, 0, 1000, 1400),
                false,
            ),
        ],
    );
    let given = rows(vec![tap, cells], Vec::new(), Vec::new(), Vec::new(), None);
    let found: Vec<(&str, bool)> = given.rails().map(|(c, up)| (c.name.as_str(), up)).collect();
    assert_eq!(
        found,
        [
            ("tap.rail", false),
            ("cells.X1.vss", false),
            ("cells.X2.vss", true),
            ("cells.X3.vss", false)
        ]
    );
}

#[test]
fn unmatched_terminals_excludes_rails_transistor_contacts_and_matched_terminals() {
    let make = |name: &str, kind: Kind, matched: bool| Contact {
        kind,
        up: None,
        shape: Shape::new("m3", Rect::new(0, 0, 2500, 10000), "vref"),
        region: Rect::new(0, 0, 2500, 10000),
        matched,
        upright: false,
        no_cuts: Vec::new(),
        ..contact(name, matched)
    };
    let mut tap = row("tap", "", vec![contact("tap.sd", false)]);
    tap.rail = Some(make("tap.rail", Kind::Rail, false));
    let mixed = row(
        "mixed",
        "",
        vec![
            make("cells.X1.vref", Kind::Terminal, false),
            make("cells.X1.vss", Kind::Rail, false),
            make("res.R1.a", Kind::Terminal, true),
            make("res.R2.a", Kind::Terminal, false),
            make("mos.M1.g", Kind::Gate, false),
            make("mos.M1.s", Kind::Sd, false),
        ],
    );
    let given = rows(vec![tap, mixed], Vec::new(), Vec::new(), Vec::new(), None);
    assert_eq!(
        given.unmatched_terminals(),
        BTreeSet::from(["cells.X1.vref".to_string(), "res.R2.a".to_string()])
    );
}

#[test]
fn gaps_at_least_a_value_are_free() {
    let given = rows(
        vec![
            row("a", "", Vec::new()),
            row("b", "", Vec::new()),
            row("c", "", Vec::new()),
        ],
        Vec::new(),
        vec![Gap::Pinned(400), Gap::AtLeast(300)],
        Vec::new(),
        None,
    );
    assert_eq!(given.free(), [false, true]);
    assert_eq!(given.frames_free(), Vec::<bool>::new());
    assert!(given.any_free());
    let pinned = rows(
        Vec::new(),
        Vec::new(),
        vec![Gap::Pinned(400)],
        vec![Gap::Pinned(0)],
        None,
    );
    assert!(!pinned.any_free());
    let frames = rows(
        Vec::new(),
        Vec::new(),
        Vec::new(),
        vec![Gap::AtLeast(0)],
        None,
    );
    assert_eq!(
        (frames.frames_free(), frames.any_free()),
        (vec![true], true)
    );
}

#[test]
fn frames_hold_their_aligned_rows_and_gaps_their_neighbours() {
    let given = |align: Option<Align>| {
        rows(
            vec![
                row("a", "left", Vec::new()),
                row("b", "left", Vec::new()),
                row("c", "right", Vec::new()),
                row("d", "right", Vec::new()),
                row("e", "right", Vec::new()),
            ],
            vec![frame("left", &["a", "b"]), frame("right", &["c", "d", "e"])],
            vec![Gap::Pinned(0); 3],
            vec![Gap::Pinned(0)],
            align,
        )
    };
    assert_eq!(given(Some(Align::Top)).aligned(), Ok(vec![0, 2]));
    assert_eq!(given(Some(Align::Bottom)).aligned(), Ok(vec![1, 4]));
    let named = Align::Named(vec!["b".into(), "d".into()]);
    assert_eq!(given(Some(named)).aligned(), Ok(vec![1, 3]));
    // Where it can't be read, refused, frame by frame, in rows.py's words
    // (`Rows.aligned`): the names run short, or none at all, a named row of
    // another frame, and a frame of no row, whatever the alignment.
    let why = "where each frame's rows are aligned with the first frame's";
    let short = given(Some(Align::Named(vec!["a".into()]))).aligned();
    assert_eq!(
        short,
        Err(format!(
            "frame right: the frames' alignment names no row of it, {why}"
        ))
    );
    assert_eq!(
        given(None).aligned(),
        Err(format!(
            "frame left: the frames' alignment names no row of it, {why}"
        ))
    );
    let other = given(Some(Align::Named(vec!["b".into(), "a".into()]))).aligned();
    assert_eq!(
        other,
        Err(format!(
            "frame right: the frames' alignment names a, which is no row of it, {why}"
        ))
    );
    let mut empty = given(Some(Align::Top));
    empty.frames.push(frame("empty", &[]));
    assert_eq!(
        empty.aligned(),
        Err(format!("frame empty holds no row, {why}"))
    );
    assert_eq!(given(None).adjacent(), [(0, 1), (2, 3), (3, 4)]);
    let one = rows(
        vec![row("a", "", Vec::new())],
        Vec::new(),
        Vec::new(),
        Vec::new(),
        None,
    );
    assert_eq!(one.aligned(), Ok(Vec::new()));
}

#[test]
fn frames_and_rows_out_of_alphabetical_order_keep_their_order() {
    // Frames z then a, their rows declared r2, r1 and r9, r4, r3: by the
    // order given, never by name.
    let given = |align: Option<Align>| {
        rows(
            vec![
                row("r2", "z", Vec::new()),
                row("r1", "z", Vec::new()),
                row("r9", "a", Vec::new()),
                row("r4", "a", Vec::new()),
                row("r3", "a", Vec::new()),
            ],
            vec![frame("z", &["r2", "r1"]), frame("a", &["r9", "r4", "r3"])],
            vec![Gap::Pinned(0), Gap::AtLeast(5), Gap::Pinned(0)],
            vec![Gap::AtLeast(0)],
            align,
        )
    };
    assert_eq!(given(Some(Align::Top)).aligned(), Ok(vec![0, 2]));
    assert_eq!(given(Some(Align::Bottom)).aligned(), Ok(vec![1, 4]));
    let named = Align::Named(vec!["r1".into(), "r4".into()]);
    assert_eq!(given(Some(named)).aligned(), Ok(vec![1, 3]));
    let free = given(None);
    assert_eq!(free.adjacent(), [(0, 1), (2, 3), (3, 4)]);
    assert_eq!(
        (free.free(), free.frames_free()),
        (vec![false, true, false], vec![true])
    );
}

#[test]
fn rows_where_no_frames_stand_are_one_stack_of_one_frame() {
    // Rows a, b and c, top to bottom, with no frames: a solve that moves
    // them takes them as one stack, each two neighbours a gap, which the
    // gaps are only where `adjacent` pairs every two, the rows of one frame.
    // Of none ('') or of one frame's name, f: one stack. A and b of none
    // above c of x: refused at the first two neighbours of two frames, b
    // and c, each frame as Python writes it. A check of the first two rows
    // alone, or one that passed over '' as no frame, would hold them.
    let stack = |frames: [&str; 3]| {
        let rows_of: Vec<Row> = ["a", "b", "c"]
            .into_iter()
            .zip(frames)
            .map(|(name, frame)| row(name, frame, Vec::new()))
            .collect();
        rows(rows_of, Vec::new(), Vec::new(), Vec::new(), None).one_stack()
    };
    assert_eq!(stack(["", "", ""]), Ok(()));
    assert_eq!(stack(["f", "f", "f"]), Ok(()));
    assert_eq!(
        stack(["", "", "x"]),
        Err(
            "rows b and c are in frames '' and 'x', where no frames stand: the solve moves the \
             rows as one stack, whose gaps pair neighbours of one frame"
                .to_string()
        )
    );
}

#[test]
fn mappings_keep_their_order_and_take_a_replaced_value_in_place() {
    // As rows.py's dicts: a key given again keeps its place, and its first
    // key, with the later value: b, a; z, y; and m1, li, the m1 shape of
    // another source replacing the first's row.
    let mut given = rows(Vec::new(), Vec::new(), Vec::new(), Vec::new(), None);
    let square = |layer: &str, side: i64| Shape::new(layer, Rect::new(0, 0, side, side), "");
    given.pins.insert("b".into(), square("m1", 1));
    given.pins.insert("a".into(), square("m2", 2));
    given.pins.insert("b".into(), square("m3", 3));
    given.anchors.insert("z".into(), "r2".into());
    given.anchors.insert("y".into(), "r1".into());
    given.anchors.insert("z".into(), "r9".into());
    given.owners.insert(square("m1", 5), "r2".into());
    given.owners.insert(square("li", 5), "r1".into());
    given.owners.insert(
        Shape {
            source: 3,
            ..square("m1", 5)
        },
        "r4".into(),
    );
    let pins: Vec<(&str, &str)> = given
        .pins
        .iter()
        .map(|(k, v)| (k.as_str(), v.layer.as_str()))
        .collect();
    assert_eq!(pins, [("b", "m3"), ("a", "m2")]);
    let anchors: Vec<(&str, &str)> = given
        .anchors
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    assert_eq!(anchors, [("z", "r9"), ("y", "r1")]);
    let owners: Vec<(&str, &str)> = given
        .owners
        .iter()
        .map(|(k, v)| (k.layer.as_str(), v.as_str()))
        .collect();
    assert_eq!(owners, [("m1", "r4"), ("li", "r1")]);
    // The first key stays, with its source, as rows.py's dicts keep it.
    let sources: Vec<i32> = given.owners.iter().map(|(k, _)| k.source).collect();
    assert_eq!(sources, [shapes::UNKNOWN, shapes::UNKNOWN]);
}

/// `Object::space_from` as it read its spaces for each shape: the
/// reference that `space_on` is held to.
fn space_from_each(o: &Object, layer: &str, net: &str) -> Option<i64> {
    if !o.net.is_empty()
        && o.net == net
        && let Some(&nm) = o.net_spaces.get(layer)
    {
        return Some(nm);
    }
    o.spaces.get(layer).copied()
}

#[test]
fn an_objects_spaces_on_a_layer_are_those_that_it_gave_each_shape() {
    // Objects of each net and of none, with spaces and their own net's
    // spaces on some layers, below 0, 0 and above: on each layer, for a
    // shape of each net and of none, `space_on` gives what reading the
    // spaces for the shape gave, `space_from` too, and it keeps a space
    // above 0 from some net exactly where one of the nets is given one.
    let layers = ["m1", "m2", "m3", "via1"];
    let nets = ["a", "b", ""];
    let mut seed: u64 = 3;
    let mut below = |n: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from((seed >> 33) % u64::try_from(n).unwrap()).unwrap()
    };
    let mut kept = 0;
    for _ in 0..2_000 {
        let mut o = Object::of(Rect::new(0, 0, 10, 10));
        o.net = nets[below(3)].to_string();
        for _ in 0..below(4) {
            o.spaces
                .insert(layers[below(4)].to_string(), [-5, 0, 100][below(3)]);
        }
        for _ in 0..below(4) {
            o.net_spaces
                .insert(layers[below(4)].to_string(), [-5, 0, 40][below(3)]);
        }
        for layer in layers.iter().chain(&["m4"]) {
            let on = o.space_on(layer);
            let mut any = false;
            for net in nets.iter().chain(&["c"]) {
                let want = space_from_each(&o, layer, net);
                assert_eq!(on.from(net), want, "{o:?} {layer} {net}");
                assert_eq!(o.space_from(layer, net), want);
                any |= want.is_some_and(|nm| nm > 0);
            }
            assert_eq!(on.any(), any, "{o:?} {layer}");
            kept += usize::from(any);
        }
    }
    assert!(kept > 1_000, "{kept}");
}
