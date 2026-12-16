// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Tests of the crate `draw_rows`: the drawing that a placement's result
// fills, as `_draw_native` and `_placed_rows` filled the `Layout`, the rows
// checked against the build's, and a statement's key. draw_test.py holds
// the drawing to the Python's on the same command lines.

use super::*;
use buffa::MessageField;
use cell_rust_proto::ledare::Rect;
use circuit_rust_proto::ledare::Mosfet;
use placed_rust_proto::ledare::rows::Rows as PlacedRows;
use placement_rust_proto::ledare::rows::{
    DeclaredFrame, DeclaredRow, FillGroup, Meet, PinSet, PlaceRequest, StatedGap, Taps,
    declared_row, stated_gap,
};
use statements_rust_proto::ledare::{Statement, statement};

/// A shape's rect, which the cells' message holds inline.
type Inline = MessageField<Rect, buffa::Inline<Rect>>;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Inline {
    MessageField::some(Rect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    })
}

fn count(name: &str, count: i64) -> Count {
    Count {
        name: name.to_string(),
        count,
        ..Default::default()
    }
}

fn gap(nm: i64, source: Option<&str>) -> StatedGap {
    StatedGap {
        gap: Some(stated_gap::Gap::Nm(nm)),
        source: source.unwrap_or_default().to_string(),
        ..Default::default()
    }
}

/// Two frames of a tap row each, the first's gap stated, the gap between
/// them auto; a meet and a fill group.
fn declared() -> Declarations {
    let frame = |name: &str, gaps: Vec<StatedGap>| DeclaredFrame {
        name: name.to_string(),
        rows: vec![
            DeclaredRow {
                row: Some(declared_row::Row::Taps(Box::new(Taps {
                    name: format!("{name}_tap"),
                    net: "vss".to_string(),
                    ..Default::default()
                }))),
                ..Default::default()
            };
            2
        ],
        gaps,
        ..Default::default()
    };
    Declarations {
        frames: vec![
            frame("left", vec![gap(300, Some("b.stk:7"))]),
            frame("right", vec![gap(0, None)]),
        ],
        gaps: vec![gap(500, Some("b.stk:9"))],
        meets: vec![Meet {
            a: MessageField::some(PinSet {
                row: "left_tap".to_string(),
                net: "vss".to_string(),
                ..Default::default()
            }),
            source: Some("b.stk:11".to_string()),
            ..Default::default()
        }],
        fill_groups: vec![FillGroup {
            instances: vec!["X1".to_string(), "X2".to_string()],
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// A placement's result: two shapes, one of them of a subcell's scope and
/// a relaxed strip, which the cell draws as the rows' own; fingers of M1
/// given twice, strips and diodes; a dummy and a description.
fn result() -> Placed {
    Placed {
        rows: MessageField::some(PlacedRows {
            shapes: vec![
                Shape {
                    layer: "m1".to_string(),
                    net: "vss".to_string(),
                    rect: rect(0, 0, 10, 2),
                    ..Default::default()
                },
                Shape {
                    layer: "poly".to_string(),
                    rect: rect(1, 1, 2, 5),
                    scope: "core".to_string(),
                    relaxed_strip: true,
                    source: shape::Source::BLOCK.into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        fingers: vec![count("M1", 2), count("M2", 4), count("M1", 6)],
        strips: vec![count("R1", 3), count("M2", 1)],
        diodes: vec![count("D1", 1)],
        dummies: vec![Mosfet {
            d: "vss".to_string(),
            fingers: 2,
            ..Default::default()
        }],
        description: "two taps".to_string(),
        ..Default::default()
    }
}

/// A placement of `placed`, of `declarations`, which its request carries,
/// with the statements `stated`.
fn found(declarations: Declarations, placed: Placed, stated: Vec<Stated>) -> Placement {
    Placement {
        request: PlaceRequest {
            declarations: MessageField::some(declarations),
            ..Default::default()
        },
        placed,
        stated,
    }
}

#[test]
fn the_rows_are_drawn_in_a_cell_of_nothing_drawn_before() {
    let drawing =
        drawing(found(declared(), result(), Vec::new()), Vec::new()).expect("the rows are drawn");
    // Each shape as `cell.add` drew it: of its layer, its rect and its net,
    // GENERATED, of the cell's own scope and no relaxed strip.
    let drawn = |layer: &str, net: &str, rect: Inline| Shape {
        layer: layer.to_string(),
        net: net.to_string(),
        rect,
        source: shape::Source::GENERATED.into(),
        ..Default::default()
    };
    assert_eq!(
        drawing.cell.shapes,
        [
            drawn("m1", "vss", rect(0, 0, 10, 2)),
            drawn("poly", "", rect(1, 1, 2, 5))
        ]
    );
    let rows = &drawing.rows;
    assert_eq!(rows.before_rows, [0, 0, 0]);
    assert_eq!(rows.after_rows, [2, 0, 0]);
    assert_eq!(rows.native_at, [0, 2, 0]);
    assert_eq!(rows.descriptions, ["two taps"]);
    // M1's fingers as a dict kept them, the later count at the first place,
    // then the strips' and the diodes', a device's added to its fingers.
    let drawn: Vec<(&str, i64)> = drawing
        .own
        .drawn
        .entries()
        .iter()
        .map(|(name, count)| (name.as_str(), *count))
        .collect();
    assert_eq!(drawn, [("M1", 6), ("M2", 5), ("R1", 3), ("D1", 1)]);
    let dummies: Vec<Mosfet> = rows
        .dummies
        .iter()
        .map(|dummy| dummy.decoded().expect("the dummy decodes"))
        .collect();
    assert_eq!(dummies, result().dummies);
    // The result whole, as its bytes, and the declarations that it was
    // placed of.
    let native = rows.native.as_ref().expect("the rows are placed");
    assert_eq!(
        native.placed().map(|placed| placed.expect("it decodes")),
        Some(result())
    );
    assert!(matches!(&native.rows, Object::Rows(placed) if **placed == declared()));
    // What placing them again needs: the meets, the fill groups and where
    // statements state the gaps, a gap of no statement's as "".
    let meets: Vec<Meet> = rows.meets.iter().map(|m| m.decoded().unwrap()).collect();
    assert_eq!(meets, declared().meets);
    let groups: Vec<FillGroup> = rows
        .fill_groups
        .iter()
        .map(|g| g.decoded().unwrap())
        .collect();
    assert_eq!(groups, declared().fill_groups);
    assert_eq!(
        rows.gap_sources,
        (
            vec![vec!["b.stk:7".to_string()], vec![String::new()]],
            vec!["b.stk:9".to_string()]
        )
    );
    // Nothing of rows of cells.
    assert!(rows.libraries.is_empty() && rows.modules.is_empty() && rows.subcells.is_empty());
    assert!(rows.instances.entries().is_empty() && rows.row_cells.is_empty());
}

#[test]
fn a_result_of_no_rows_draws_nothing_but_its_description() {
    let drawing = drawing(
        found(Declarations::default(), Placed::default(), Vec::new()),
        Vec::new(),
    )
    .expect("nothing is drawn");
    assert!(drawing.cell.shapes.is_empty());
    assert_eq!(drawing.rows.native_at, [0, 0, 0]);
    assert_eq!(drawing.rows.descriptions, [""]);
    assert_eq!(drawing.rows.gap_sources, (Vec::new(), Vec::new()));
}

fn least_widths(nets: &[&str]) -> Stated {
    statements::from_message(&Statement {
        kind: Some(statement::Kind::LeastWidths(Box::new(
            cell_rust_proto::ledare::RelaxationStatement {
                nets: nets.iter().map(|n| n.to_string()).collect(),
                layers: vec!["m1".to_string()],
                why: "DFM".to_string(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    })
    .expect("the statement reads")
}

#[test]
fn the_statements_are_held_in_their_order_each_with_its_key() {
    let stated = vec![least_widths(&["a"]), least_widths(&["b", "c"])];
    let drawing = drawing(
        found(Declarations::default(), Placed::default(), stated.clone()),
        Vec::new(),
    )
    .expect("the statements are held");
    let records = drawing.statements.records();
    assert_eq!(records.len(), 2);
    for (record, expected) in records.iter().zip(&stated) {
        assert!(matches!(&record.object, Object::Stated(held) if held == expected));
        assert_eq!(record.key, key_of(expected));
    }
    // Statements of other values have other keys, and each is found by
    // its own, as `in` found it.
    assert_ne!(records[0].key, records[1].key);
    let key = key_of(&least_widths(&["b", "c"]));
    assert_eq!(
        drawing.statements.next(key.as_ref(), 0),
        draw_state::Next::Equal(1)
    );
}

#[test]
fn a_value_is_keyed_as_pythons_equality_tells_it_apart() {
    let text = Value::Str("a".into());
    assert_eq!(key(&text, 0), Some(Key::Str("a".to_string())));
    // A bool by its number, as `True == 1`.
    assert_eq!(key(&Value::Bool(true), 0), key(&Value::Int(1), 0));
    let tuple = Value::Tuple(vec![text.clone(), Value::Int(3)]);
    assert_eq!(
        key(&tuple, 0),
        Some(Key::Tuple(vec![Key::Str("a".to_string()), Key::Int(3)]))
    );
    // A list has none, as Python's is no key, nor a tuple holding one, nor
    // a tuple past the depth.
    let list = Value::List(vec![text.clone()]);
    assert_eq!(key(&list, 0), None);
    assert_eq!(key(&Value::Tuple(vec![list]), 0), None);
    assert_eq!(key(&tuple, KEYED_DEPTH), None);
}

/// A file of `bytes` in the test's temporary directory, by `name`.
fn file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let directory = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, Into::into);
    let path = directory.join(name);
    std::fs::write(&path, bytes).expect("the file is written");
    path
}

#[test]
fn the_rows_are_checked_against_the_builds_as_the_python_checked_them() {
    let placed = result();
    let rows = placed.rows.as_option().expect("rows").encode_to_vec();
    let same = file("same.binpb", &rows);
    assert_eq!(
        same_rows(Form::Diagram, "//b:b", same.as_os_str(), &placed),
        Ok(())
    );
    let other = file("other.binpb", b"\x0a\x00");
    let given = format!("{}/./other.binpb", other.parent().unwrap().display());
    // Both diagram and script forms name the path as given without `pathlib`
    // normalization.
    assert_eq!(
        same_rows(Form::Diagram, "//b:b", OsStr::new(&given), &placed).map_err(|f| f.said()),
        Err(format!(
            "{given}: RuntimeError: //b:b: its rows placed again differ from those that \
             place_rows placed and Stick's expansion read ({given}): the two place them \
             through the same Rust, so this is a fault of Ledare's"
        ))
    );
    assert_eq!(
        same_rows(Form::Script, "//b:b", OsStr::new(&given), &placed).map_err(|f| f.said()),
        Err(format!(
            "{given}: RuntimeError: //b:b: the rows that the host placed ({given}) differ from \
             those placed again: the two place them through the same Rust, so this is a fault \
             of Ledare's"
        ))
    );
    // A result of no rows is none's bytes, an empty file's.
    let empty = file("empty.binpb", b"");
    assert_eq!(
        same_rows(Form::Script, "//b:b", empty.as_os_str(), &Placed::default()),
        Ok(())
    );
    // A file that isn't there, as `read_bytes` failed.
    let nowhere = other.with_file_name("nowhere.binpb");
    let Err(failure) = same_rows(Form::Diagram, "//b:b", nowhere.as_os_str(), &placed) else {
        panic!("a missing file is read");
    };
    let words = failure.said();
    assert!(
        words.starts_with(&format!("{}: FileNotFoundError: ", nowhere.display())),
        "{words}"
    );
}

/// gf180mcuD's rules, whose m1 asks 0.1444 um^2.
fn gf180() -> tech::Tech {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("GF180MCUD").expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the descriptor's bytes");
    let pdk = pdk_rust_proto::ledare::Pdk::decode_from_slice(&bytes).expect("it decodes");
    tech::Tech::new(pdk).expect("it has layout rules")
}

/// A row's source's or drain's contact `name` on `net`, at `at`.
fn sd(name: &str, net: &str, at: Inline) -> placed_rust_proto::ledare::rows::Contact {
    placed_rust_proto::ledare::rows::Contact {
        name: name.to_string(),
        shape: MessageField::some(Shape {
            layer: "m1".to_string(),
            net: net.to_string(),
            rect: at,
            ..Default::default()
        }),
        kind: contact::Kind::SD.into(),
        ..Default::default()
    }
}

/// A graph whose pins name `sources`, each the start of a segment, which
/// draws metal at it, and an export of each of `exported`, which draws none.
fn pins(sources: &[&str], exported: &[&str]) -> Graph {
    let pin = |source: &str| graph_rust_proto::ledare::routing::Node {
        kind: Some(node::Kind::Pin(Box::new(
            graph_rust_proto::ledare::routing::Pin {
                name: format!("pin.{source}"),
                source: source.to_string(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    Graph {
        nodes: sources.iter().chain(exported).map(|s| pin(s)).collect(),
        segments: sources
            .iter()
            .map(|source| graph_rust_proto::ledare::routing::Segment {
                name: format!("seg.{source}"),
                layer: "m1".to_string(),
                start: format!("pin.{source}"),
                end: "elsewhere".to_string(),
                ..Default::default()
            })
            .collect(),
        exports: exported
            .iter()
            .map(|source| graph_rust_proto::ledare::routing::Export {
                net: source.to_string(),
                parts: vec![format!("pin.{source}")],
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// A net's contacts in a row are untaken where no pin of the graph names
/// one of them, and listed where one's m1, merged with the rows', is under
/// the least area: x's lone pad is; y's, of the same size, is taken; vss's
/// pad is joined to a strap that holds the area; and z's pad holds it
/// alone; w's two contacts, one of them taken, are taken.
#[test]
fn the_untaken_nets_are_those_whose_pads_no_pin_names_under_the_area() {
    let tech = gf180();
    let pad = |x: i64| rect(x - 130, 760, x + 130, 1100);
    let m1 = |net: &str, at: Inline| Shape {
        layer: "m1".to_string(),
        net: net.to_string(),
        rect: at,
        ..Default::default()
    };
    let placed = Placed {
        rows: MessageField::some(PlacedRows {
            rows: vec![placed_rust_proto::ledare::rows::Row {
                name: "nmos".to_string(),
                contacts: vec![
                    sd("nmos.vss.sd.0", "vss", pad(-800)),
                    sd("nmos.x.sd.1", "x", pad(0)),
                    sd("nmos.y.sd.2", "y", pad(800)),
                    sd("nmos.z.sd.3", "z", pad(1600)),
                    sd("nmos.w.sd.4", "w", pad(2400)),
                    sd("nmos.w.sd.5", "w", pad(3200)),
                ],
                ..Default::default()
            }],
            shapes: vec![
                m1("vss", pad(-800)),
                m1("vss", rect(-930, -1000, -670, 760)),
                m1("x", pad(0)),
                m1("y", pad(800)),
                m1("z", rect(1470, 760, 1730, 1400)),
                m1("w", pad(2400)),
                m1("w", pad(3200)),
            ],
            ..Default::default()
        }),
        ..Default::default()
    };
    let graph = pins(&["nmos.y.sd.2", "nmos.w.sd.4"], &[]);
    let found = small_untaken(&tech, &placed, &graph).unwrap();
    assert_eq!(
        found,
        vec![Untaken {
            row: "nmos".to_string(),
            nets: vec!["x".to_string()],
            ..Default::default()
        }]
    );
    // An export that names x's contact draws no metal on it: x is untaken.
    let graph = pins(&["nmos.y.sd.2", "nmos.w.sd.4"], &["nmos.x.sd.1"]);
    assert_eq!(small_untaken(&tech, &placed, &graph).unwrap(), found);
    // With x taken too, nothing is: the rows are placed once.
    let graph = pins(&["nmos.x.sd.1", "nmos.y.sd.2", "nmos.w.sd.4"], &[]);
    assert_eq!(small_untaken(&tech, &placed, &graph).unwrap(), vec![]);
}

/// Rows placed of more elements than buffa's default decoder reads: 32 MiB
/// of them, which a layout of some 200,000 shapes makes, is its limit.
fn placed_past_buffas_limit() -> Placed {
    Placed {
        fingers: vec![count("m", 1); 1_000_000],
        ..Default::default()
    }
}

/// `untaken` reads the rows that the build placed as every input is read,
/// so a capacitor array's, whose rows placed pass buffa's default limit,
/// draws (a block of 4,096 MIM units once failed here with "the rows placed:
/// element memory limit exceeded").
#[test]
fn the_rows_placed_are_read_past_buffas_default_limit() {
    let placed = placed_past_buffas_limit();
    let bytes = placed.encode_to_vec();
    let refused = Placed::decode_from_slice(&bytes)
        .expect_err("the rows are past buffa's default limit, or the test proves nothing");
    assert_eq!(refused.to_string(), "element memory limit exceeded");
    assert_eq!(read_placed(&bytes).expect("reads"), placed);
}
