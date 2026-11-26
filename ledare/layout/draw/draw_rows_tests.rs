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
    DeclaredFrame, DeclaredRow, FillGroup, Meet, PinSet, PlaceRequest, StatedGap, Taps, stated_gap,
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
    let drawing = drawing(found(declared(), result(), Vec::new())).expect("the rows are drawn");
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
    let drawing = drawing(found(
        Declarations::default(),
        Placed::default(),
        Vec::new(),
    ))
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
    let drawing = drawing(found(
        Declarations::default(),
        Placed::default(),
        stated.clone(),
    ))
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
    let held = other.display().to_string();
    // The diagram's step names the file as given, the script's as
    // `pathlib` holds it, each a RuntimeError of the file.
    assert_eq!(
        same_rows(Form::Diagram, "//b:b", OsStr::new(&given), &placed),
        Err(Failure::Unread(format!(
            "{held}: RuntimeError: //b:b: its rows placed again differ from those that \
             place_rows placed and Stick's expansion read ({given}): the two place them \
             through the same Rust, so this is a fault of Ledare's"
        )))
    );
    assert_eq!(
        same_rows(Form::Script, "//b:b", OsStr::new(&given), &placed),
        Err(Failure::Unread(format!(
            "{held}: RuntimeError: //b:b: the rows that the host placed ({held}) differ from \
             those placed again: the two place them through the same Rust, so this is a fault \
             of Ledare's"
        )))
    );
    // A result of no rows is none's bytes, an empty file's.
    let empty = file("empty.binpb", b"");
    assert_eq!(
        same_rows(Form::Script, "//b:b", empty.as_os_str(), &Placed::default()),
        Ok(())
    );
    // A file that isn't there, as `read_bytes` failed.
    let nowhere = other.with_file_name("nowhere.binpb");
    let Err(Failure::Unread(words)) =
        same_rows(Form::Diagram, "//b:b", nowhere.as_os_str(), &placed)
    else {
        panic!("a missing file is read");
    };
    assert!(
        words.starts_with(&format!("{}: FileNotFoundError: ", nowhere.display())),
        "{words}"
    );
}

#[test]
fn rows_of_cells_are_found_in_any_frame() {
    assert!(!cells_declared(&declared()));
    let mut cells = declared();
    cells.frames[1].rows.push(DeclaredRow {
        row: Some(declared_row::Row::Instances(Box::default())),
        ..Default::default()
    });
    assert!(cells_declared(&cells));
}
