// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Tests of the crate `golden`: an entry's facts and hashes, whole and in
// their parts; the golden file's text and its reading, and the reading's
// refusals in Python's words; how two files' entries differ; a test's run,
// its files and its words; and a Drawing written for a diff, each in the
// words that golden.py gave, which golden.rs keeps.

use super::*;
use cell_rust_proto::ledare::{Cell, Pin, Placement, Rect, Shape};
use golden_rust_proto::ledare::DeviceDrawn;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> buffa::MessageField<Rect, buffa::Inline<Rect>> {
    buffa::MessageField::some(Rect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    })
}

fn shape(layer: &str, net: &str, x0: i64) -> Shape {
    Shape {
        layer: layer.to_string(),
        net: net.to_string(),
        rect: rect(x0, 0, x0 + 100, 50),
        ..Default::default()
    }
}

fn pin(net: &str) -> Pin {
    Pin {
        net: net.to_string(),
        layer: "m1".to_string(),
        rect: rect(0, 0, 10, 10),
        ..Default::default()
    }
}

/// A drawing of a top that places a child, and a cell drawn elsewhere.
fn drawing() -> Drawing {
    let child = Cell {
        name: "child".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: vec![shape("m1", "a", 0), shape("m2", "b", 200)],
            pins: vec![pin("a")],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let elsewhere = Cell {
        name: "elsewhere".to_string(),
        body: Some(cell::Body::ExternalGds(Box::new(ExternalGds {
            gds: vec![1, 2, 3],
            cell: "elsewhere".to_string(),
            pins: vec![pin("x"), pin("y")],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let top = Cell {
        name: "top".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: vec![shape("m1", "a", -3_660)],
            placements: vec![Placement {
                name: "X1".to_string(),
                cell: "child".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    Drawing {
        cells: vec![child, elsewhere, top],
        devices: vec![DeviceDrawn {
            device: "M1".to_string(),
            count: 2,
            ..Default::default()
        }],
        bbox: rect(-3_660, 0, 3_660, 14_480),
        description: "rows".to_string(),
        ..Default::default()
    }
}

fn drawn(name: &str, drawing: Drawing) -> Entry {
    Entry {
        name: name.to_string(),
        drawing: Some(drawing),
        error: String::new(),
    }
}

fn failing(name: &str, error: &str) -> Entry {
    Entry {
        name: name.to_string(),
        drawing: None,
        error: error.to_string(),
    }
}

fn facts(entry: &Golden) -> &Drawn {
    drawn_of(entry).expect("a drawn entry")
}

#[test]
fn an_entry_is_hashed_whole_and_its_facts_counted() {
    let drawing = drawing();
    let entry = golden(&drawn("gf180mcuD", drawing.clone()));
    let d = facts(&entry);
    let mut without = drawing.clone();
    without.description.clear();
    assert_eq!(d.sha256, sha256(&without.encode_to_vec()));
    assert_eq!((d.shapes, d.pins, d.cells), (Some(3), Some(3), Some(3)));
    let b = d.bbox.as_option().unwrap();
    assert_eq!(
        (b.x0, b.y0, b.x1, b.y1),
        (Some(-3.66), Some(0.0), Some(3.66), Some(14.48))
    );
    assert_eq!(d.description_sha256, sha256(b"rows"));
    let mut quiet = drawing;
    quiet.description.clear();
    assert_eq!(facts(&golden(&drawn("a", quiet))).description_sha256, "");
    assert_eq!(
        golden(&failing("b", "ValueError: no")).result,
        Some(golden::Result::Error("ValueError: no".to_string()))
    );
}

/// The three part hashes of a drawing, and its whole one.
fn hashes(drawing: &Drawing) -> [String; 4] {
    let entry = golden(&drawn("x", drawing.clone()));
    let d = facts(&entry);
    [
        d.pins_sha256.clone(),
        d.shapes_sha256.clone(),
        d.other_sha256.clone(),
        d.sha256.clone(),
    ]
}

fn geometry_of(drawing: &mut Drawing, k: usize) -> &mut Geometry {
    match &mut drawing.cells[k].body {
        Some(cell::Body::Geometry(g)) => g,
        _ => panic!("cell {k} is drawn"),
    }
}

fn external_of(drawing: &mut Drawing, k: usize) -> &mut ExternalGds {
    match &mut drawing.cells[k].body {
        Some(cell::Body::ExternalGds(e)) => e,
        _ => panic!("cell {k} is drawn elsewhere"),
    }
}

#[test]
fn each_part_of_a_drawing_changes_its_own_hash_and_the_whole() {
    let base = hashes(&drawing());
    let changed = |change: &dyn Fn(&mut Drawing)| {
        let mut drawing = drawing();
        change(&mut drawing);
        let found = hashes(&drawing);
        [0, 1, 2, 3].map(|k| found[k] != base[k])
    };
    assert_eq!(
        changed(&|d| geometry_of(d, 0).pins[0].net = "z".into()),
        [true, false, false, true]
    );
    assert_eq!(
        changed(&|d| geometry_of(d, 0).shapes[1].net = "z".into()),
        [false, true, false, true]
    );
    // A placement moves both the pins and the shapes.
    assert_eq!(
        changed(&|d| geometry_of(d, 2).placements[0].x = 5),
        [true, true, false, true]
    );
    assert_eq!(
        changed(&|d| d.devices[0].count = 3),
        [false, false, true, true]
    );
    assert_eq!(
        changed(&|d| geometry_of(d, 0).top_to_bottom = true),
        [false, false, true, true]
    );
    // A cell drawn elsewhere: its pins are its pins', its GDS its shapes'.
    assert_eq!(
        changed(&|d| external_of(d, 1).pins[0].net = "w".into()),
        [true, false, false, true]
    );
    assert_eq!(
        changed(&|d| external_of(d, 1).gds = vec![9]),
        [false, true, false, true]
    );
    // The description is hashed apart.
    assert_eq!(changed(&|d| d.description = "other".into()), [false; 4]);
}

#[test]
fn an_entry_is_a_line_as_pythons_text_format_writes_one() {
    let entry = Golden {
        name: "gf180mcuD".into(),
        result: Some(golden::Result::Drawn(Box::new(Drawn {
            sha256: "f2".into(),
            shapes: Some(462),
            pins: Some(0),
            cells: Some(3),
            bbox: buffa::MessageField::some(BoxUm {
                x0: Some(-3.66),
                y0: Some(0.0),
                x1: Some(3.66),
                y1: Some(1e-5),
                ..Default::default()
            }),
            pins_sha256: "16".into(),
            shapes_sha256: "0b".into(),
            other_sha256: "a1".into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    assert_eq!(
        one_line(&entry),
        "name: \"gf180mcuD\" drawn { sha256: \"f2\" shapes: 462 pins: 0 cells: 3 bbox { x0: -3.66 \
         y0: 0.0 x1: 3.66 y1: 1e-05 } pins_sha256: \"16\" shapes_sha256: \"0b\" other_sha256: \
         \"a1\" }"
    );
    let error = Golden {
        name: "sky130A f\u{e9}".into(),
        result: Some(golden::Result::Error("a \"b\"\n\tc\\".into())),
        ..Default::default()
    };
    assert_eq!(
        one_line(&error),
        // Not ASCII as it is, as protobuf 6 writes a string by default.
        "name: \"sky130A f\u{e9}\" error: \"a \\\"b\\\"\\n\\tc\\\\\""
    );
}

#[test]
fn a_golden_file_has_its_header_and_its_entries_a_line_each() {
    let entries = [golden(&failing("a", "no"))];
    let written = text(&entries, "//p:t");
    assert!(written.starts_with("# proto-file: ledare/layout/golden.proto\n"));
    assert!(written.contains("#   //p:t\n"));
    assert!(written.ends_with("docs/layout.md.\n\nentries { name: \"a\" error: \"no\" }\n"));
    assert!(text(&[], "//p:t").ends_with("docs/layout.md.\n"));
    // Read back as written.
    assert_eq!(parse(&written).unwrap(), entries);
}

#[test]
fn a_golden_file_is_read_in_the_forms_that_it_is_written_in() {
    let new = golden(&drawn("gf180mcuD", drawing()));
    let failed = golden(&failing(
        "e",
        "a 'b'\n\t\r\u{1}\u{7f} \"c\" \\ \u{e9}\u{4e00}",
    ));
    let written = text(&[new.clone(), failed.clone()], "//p:t");
    assert!(
        written.contains("error: \"a \\'b\\'\\n\\t\\r\\001\\177 \\\"c\\\" \\\\ \u{e9}\u{4e00}\"")
    );
    assert_eq!(parse(&written).unwrap(), [new, failed]);
    // Its entries across lines, as a formatter leaves them, between
    // comments; a field left out, as older golden files hold it.
    let spread = "# a\nentries {\n  name: \"a\"  # b\n  drawn {\n    shapes: 1\n    bbox { x0: -0.0 y1: \
                  1e-05 }\n  }\n}\nentries { name: \"b\" error: \"\" }\n";
    let read = parse(spread).unwrap();
    let d = facts(&read[0]);
    assert_eq!((d.shapes, d.pins, d.sha256.as_str()), (Some(1), None, ""));
    let b = d.bbox.as_option().unwrap();
    assert!(b.x0.is_some_and(|x| x == 0.0 && x.is_sign_negative()));
    assert_eq!((b.y0, b.y1), (None, Some(1e-5)));
    assert_eq!(read[1].result, Some(golden::Result::Error(String::new())));
    // The floats that Python's repr writes, read as Python reads them.
    for value in [
        "inf", "-inf", "nan", "1.5e+16", "-2.5e-07", "0.0", "123.456",
    ] {
        let read = parse(&format!("entries {{ drawn {{ bbox {{ x0: {value} }} }} }}")).unwrap();
        let x0 = facts(&read[0]).bbox.as_option().unwrap().x0.unwrap();
        assert_eq!(ledare_literals::float(x0), value);
    }
}

#[test]
fn a_form_that_no_golden_file_holds_is_refused_by_name() {
    let refused = |text: &str| parse(text).unwrap_err().0;
    // Integers that Python reads, as 462 or another, or refuses: no golden
    // file holds one.
    for value in [
        "++462",
        "--462",
        "0x+1ce",
        "0x1ce",
        "012",
        "+1",
        "-0",
        "1_0",
        "1.5",
        "abc",
        "--170141183460469231731687303715884105728",
    ] {
        let text = format!("entries {{ drawn {{ shapes: {value} }} }}");
        assert_eq!(
            refused(&text),
            format!(
                "1:27 : '{text}': a golden file doesn't hold the integer {value}: it holds one in \
                 decimal, as Python's str writes it"
            )
        );
    }
    // Floats, each but as Python's repr writes it.
    for value in [
        "-03.66", "07f", "1.25e0f", "3.660", "1e5", "1E+05", "1.0e+16", "-nan", "NaN", "infinity",
        "+1.5", ".5", "1.", "3", "1_0.5", "0x1p3", "1.5.5",
    ] {
        let text = format!("entries {{ drawn {{ bbox {{ x0: {value} }} }} }}");
        assert_eq!(
            refused(&text),
            format!(
                "1:30 : '{text}': a golden file doesn't hold the float {value}: it holds one as \
                 Python's repr writes it"
            )
        );
    }
    // Escapes and characters, each but as `text` escapes it.
    let every = "it holds a tab, a line feed and a return as \\t, \\n and \\r, another \
                 control character in three octal digits, and a quote, an apostrophe and a \
                 backslash after a backslash";
    for (name, why) in [
        (
            r"\N{LATIN SMALL LETTER G}f180mcuD",
            format!(r"the escape \N: {every}"),
        ),
        (r"\u0067", format!(r"the escape \u: {every}")),
        (r"\U00010000", format!(r"the escape \U: {every}")),
        (r"\uD800", format!(r"the escape \u: {every}")),
        (r"\x41", format!(r"the escape \x: {every}")),
        (r"\q", format!(r"the escape \q: {every}")),
        (
            r"\400",
            "\\400 for '\u{100}': it holds it as \u{100}".to_string(),
        ),
        (r"\101", r"\101 for 'A': it holds it as A".to_string()),
        (r"\011", r"\011 for '\t': it holds it as \t".to_string()),
        (r"\0", r"\0 for '\x00': it holds it as \000".to_string()),
        ("a'b", r"'\'' unescaped: it holds it as \'".to_string()),
        ("a\tb", r"'\t' unescaped: it holds it as \t".to_string()),
    ] {
        let text = format!("entries {{ name: \"{name}\" }}");
        assert_eq!(
            refused(&text),
            format!("1:17 : '{text}': a golden file doesn't hold {why}"),
            "{name}"
        );
    }
    let cases = [
        (
            "entries { name: \"abc\\\"",
            "1:17 : 'entries { name: \"abc\\\"': a golden file doesn't hold a backslash at a \
             string's end: it holds a backslash as \\\\",
        ),
        (
            "entries { name: 'a' }",
            "1:17 : 'entries { name: 'a' }': a golden file doesn't hold the string 'a': it holds a \
             string in double quotes",
        ),
        (
            "entries { name: \"a\" \"b\" }",
            "1:21 : 'entries { name: \"a\" \"b\" }': a golden file doesn't hold a string in parts, \
             one after another: it holds a string in one pair of quotes",
        ),
        (
            "entries < name: \"a\" >",
            "1:9 : 'entries < name: \"a\" >': a golden file doesn't hold < after entries: it holds \
             a message's fields in braces",
        ),
        (
            "entries: [{ name: \"a\" }]",
            "1:8 : 'entries: [{ name: \"a\" }]': a golden file doesn't hold a colon after entries: \
             it holds a message's fields after its name, in braces",
        ),
        (
            "entries { name: \"a\"; }",
            "1:20 : 'entries { name: \"a\"; }': a golden file doesn't hold ; after a field: it \
             parts fields by whitespace alone",
        ),
        (
            "entries { name: \"a\", }",
            "1:20 : 'entries { name: \"a\", }': a golden file doesn't hold , after a field: it \
             parts fields by whitespace alone",
        ),
        (
            "entries { [test]: 1 }",
            "1:11 : 'entries { [test]: 1 }': a golden file doesn't hold an extension's field, \
             [...]: golden.proto's messages have no extensions",
        ),
        (
            "entries { error: \"x\" name: \"a\" }",
            "1:22 : a golden file doesn't hold name after error: it holds ledare.Golden's fields \
             in their order, each once",
        ),
        (
            "entries { name: \"\" name: \"a\" }",
            "1:20 : a golden file doesn't hold name after name: it holds ledare.Golden's fields in \
             their order, each once",
        ),
        (
            "entries { drawn { shapes: 1 sha256: \"s\" } }",
            "1:29 : a golden file doesn't hold sha256 after shapes: it holds ledare.Drawn's fields \
             in their order, each once",
        ),
    ];
    for (text, words) in cases {
        assert_eq!(refused(text), words, "{text:?}");
    }
}

#[test]
fn a_golden_file_that_python_refuses_is_refused_in_its_words() {
    // Each as Python's reader of golden files refused it, by protobuf 6.33.4's
    // text_format: an error of the token read quotes its line, one of the
    // token before doesn't.
    let refused = |text: &str| parse(text).unwrap_err().0;
    let cases = [
        (
            "entries { name: \"a\" }\n<<<<<<< HEAD\n",
            "2:1 : '<<<<<<< HEAD': Expected identifier or number, got <.",
        ),
        (
            "entries { nmae: \"a\" }",
            "1:11 : Message type \"ledare.Golden\" has no field named \"nmae\".",
        ),
        (
            "entries { name: \"a\" name: \"b\" }",
            "1:27 : Message type \"ledare.Golden\" should not have multiple \"name\" fields.",
        ),
        (
            "entries { drawn {} error: \"b\" }",
            "1:20 : Field \"error\" is specified along with field \"drawn\", another member of \
             oneof \"result\" for message type \"ledare.Golden\".",
        ),
        ("entries { name: \"a\"", "1:17 : Expected \"}\"."),
        (
            "entries { name \"a\" }",
            "1:16 : 'entries { name \"a\" }': Expected \":\".",
        ),
        (
            "entries { drawn { shapes: 3000000000 } }",
            "1:27 : 'entries { drawn { shapes: 3000000000 } }': Value out of range: 3000000000",
        ),
        (
            "entries { name: \"a",
            "1:17 : 'entries { name: \"a': String missing ending quote: '\"a'",
        ),
        (
            "entries { name: 3 }",
            "1:17 : 'entries { name: 3 }': Expected string but found: '3'",
        ),
        (
            "<<<<<<< HEAD",
            "1:1 : '<<<<<<< HEAD': Expected identifier or number, got <.",
        ),
        ("{", "1:1 : '{': Expected identifier or number, got {."),
        (
            "entries { drawn { shapes: -2147483649 } }",
            "1:27 : 'entries { drawn { shapes: -2147483649 } }': Value out of range: -2147483649",
        ),
        (
            "entries { drawn { shapes: 99999999999999999999 } }",
            "1:27 : 'entries { drawn { shapes: 99999999999999999999 } }': Value out of range: \
             99999999999999999999",
        ),
        (
            "\u{feff}# a",
            "1:1 : '\u{feff}# a': Expected identifier or number, got \u{feff}.",
        ),
    ];
    for (text, words) in cases {
        assert_eq!(refused(text), words, "{text:?}");
    }
}

fn entry(name: &str, shapes: i32, sha: &str) -> Golden {
    let mut found = golden(&drawn(name, drawing()));
    if let Some(golden::Result::Drawn(d)) = &mut found.result {
        d.shapes = Some(shapes);
        d.sha256 = sha.to_string();
    }
    found
}

#[test]
fn how_entries_differ_is_worded() {
    let old = [entry("a", 3, "x"), entry("b", 3, "x"), entry("c", 3, "x")];
    assert!(differences(&old, &old).is_empty());
    let new = [entry("a", 4, "y"), entry("b", 3, "z"), entry("d", 3, "x")];
    assert_eq!(
        differences(&old, &new),
        [
            "a: shapes 3 -> 4",
            "b: the drawing differs, its facts don't",
            "d: new, 3 shapes, (-3.66, 0) to (3.66, 14.48) um",
            "c: no longer drawn",
        ]
    );
    assert_eq!(
        tally(&old, &new),
        "3 of 3 entries new or changed, 1 no longer drawn"
    );
    let reordered = [old[1].clone(), old[0].clone(), old[2].clone()];
    assert_eq!(
        differences(&old, &reordered),
        ["the entries are in another order"]
    );
    let twice = [old[0].clone(), old[0].clone()];
    assert_eq!(
        differences(&twice, &[old[0].clone()]),
        ["a: more than once in the golden file"]
    );
    let fails = golden(&failing("a", "ValueError: no"));
    assert_eq!(
        differences(&old[..1], std::slice::from_ref(&fails)),
        ["a: drawn before (3 shapes, (-3.66, 0) to (3.66, 14.48) um), now fails: ValueError: no"]
    );
    assert_eq!(
        tally(&old[..1], std::slice::from_ref(&fails)),
        "1 of 1 entry new or changed, 1 stopped drawing (a)"
    );
    assert_eq!(
        differences(&[fails], &old[..1]),
        ["a: failed before (ValueError: no), now drawn: 3 shapes, (-3.66, 0) to (3.66, 14.48) um"]
    );
}

#[test]
fn the_parts_and_the_description_are_named_when_they_differ() {
    let base = golden(&drawn("a", drawing()));
    let with = |change: &dyn Fn(&mut Drawn)| {
        let mut found = base.clone();
        if let Some(golden::Result::Drawn(d)) = &mut found.result {
            change(d);
        }
        found
    };
    let differ =
        |change: &dyn Fn(&mut Drawn)| differences(std::slice::from_ref(&base), &[with(change)]);
    assert_eq!(
        differ(&|d| {
            d.pins_sha256 = "p".into();
            d.sha256 = "w".into();
        }),
        ["a: only pins differ"]
    );
    assert_eq!(
        differ(&|d| {
            d.pins_sha256 = "p".into();
            d.other_sha256 = "o".into();
            d.sha256 = "w".into();
        }),
        ["a: pins and other drawing data differ"]
    );
    assert_eq!(
        differ(&|d| d.shapes_sha256 = "s".into()),
        ["a: component hashes differ, the whole drawing doesn't"]
    );
    assert_eq!(
        differ(&|d| {
            d.other_sha256.clear();
            d.sha256 = "w".into();
        }),
        ["a: the drawing differs; component hashes missing or added: update the golden file"]
    );
    assert_eq!(
        differ(&|d| d.description_sha256 = "q".into()),
        ["a: only the description differs, not the drawing"]
    );
    assert_eq!(
        differ(&|d| {
            d.cells = Some(9);
            if let Some(b) = d.bbox.as_option_mut() {
                b.x1 = Some(4.0);
            }
        }),
        ["a: cells 3 -> 9; bbox (-3.66, 0) to (3.66, 14.48) um -> (-3.66, 0) to (4, 14.48) um"]
    );
}

#[test]
fn entries_are_equal_as_pythons_protobuf_compares_them() {
    let new = golden(&drawn("a", drawing()));
    let with = |change: &dyn Fn(&mut Drawn)| {
        let mut found = new.clone();
        if let Some(golden::Result::Drawn(d)) = &mut found.result {
            change(d);
        }
        found
    };
    let boxed = |change: &dyn Fn(&mut BoxUm)| {
        with(&|d: &mut Drawn| {
            if let Some(b) = d.bbox.as_option_mut() {
                change(b);
            }
        })
    };
    // A float by its bits: -0.0 isn't 0.0, as Python's protobuf finds, in a golden
    // file that holds it, read as Python reads it.
    let signed = boxed(&|b| b.y0 = Some(-0.0));
    let read = parse(&text(std::slice::from_ref(&signed), "//p:t")).unwrap();
    assert_eq!(
        differences(&read, std::slice::from_ref(&new)),
        ["a: bbox (-3.66, -0) to (3.66, 14.48) um -> (-3.66, 0) to (3.66, 14.48) um"]
    );
    assert_eq!(
        tally(&read, std::slice::from_ref(&new)),
        "1 of 1 entry new or changed"
    );
    // A NaN is itself.
    let nan = boxed(&|b| b.x0 = Some(f64::NAN));
    assert!(differences(std::slice::from_ref(&nan), std::slice::from_ref(&nan)).is_empty());
    // A box that one holds empty and the other doesn't: the entries differ,
    // and their boxes, each empty, don't.
    let unboxed = with(&|d| d.bbox = buffa::MessageField::none());
    let empty = with(&|d| d.bbox = buffa::MessageField::some(BoxUm::default()));
    assert_eq!(differences(&[unboxed], &[empty]), ["a: "]);
}

#[test]
fn errors_are_shown_on_a_line_and_compared_where_they_part() {
    let old = golden(&failing("a", "CellError: top\n  short of m1"));
    let new = golden(&failing("a", "CellError: top\n  short of m2"));
    assert_eq!(
        differences(&[old], &[new]),
        ["a: another error: CellError: top\\n  short of m2 (was: CellError: top\\n  short of m1)"]
    );
    let long = "x".repeat(200);
    let (a, b) = (format!("{long}a"), format!("{long}b"));
    assert_eq!(
        differences(&[golden(&failing("e", &a))], &[golden(&failing("e", &b))]),
        [format!(
            "e: another error, alike in its first 200 characters: ...{}b (was: ...{}a)",
            "x".repeat(40),
            "x".repeat(40)
        )]
    );
    assert_eq!(shown(&"y".repeat(170)), format!("{}...", "y".repeat(157)));
}

/// A run's arguments of a golden file `source`.
fn args(source: &str) -> Args {
    Args {
        source: source.to_string(),
        target: "//p:t".to_string(),
        golden: "_main/p/t.txtpb".to_string(),
        ..Default::default()
    }
}

fn directory(name: &str) -> PathBuf {
    let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let made = root.join(name);
    let _ = std::fs::remove_dir_all(&made);
    std::fs::create_dir_all(&made).unwrap();
    made
}

/// A run of the entries `made` against the golden file `old`.
fn ran(args: &Args, made: &[Entry], old: Option<&str>, place: &Place) -> (i32, String) {
    ran_sharded(args, made, old, place, &Shard::default())
}

/// A run of `shard`'s entries `made` against the golden file `old`.
fn ran_sharded(
    args: &Args,
    made: &[Entry],
    old: Option<&str>,
    place: &Place,
    shard: &Shard,
) -> (i32, String) {
    let mut out = String::new();
    let status = run(
        args,
        &mut || Ok(made.to_vec()),
        shard,
        &mut || Ok(old.map(str::to_string)),
        place,
        &mut out,
    )
    .unwrap();
    (status, out)
}

#[test]
fn a_run_passes_fails_and_says_how_to_write_the_file() {
    let made = vec![drawn("gf180mcuD", drawing())];
    let content = text(&[golden(&made[0])], "//p:t");
    let outputs = directory("outputs");
    let place = Place {
        outputs: Some(outputs.display().to_string()),
        ..Default::default()
    };
    assert_eq!(
        ran(&args("p/t.txtpb"), &made, Some(&content), &place),
        (0, "1 entry, as in p/t.txtpb\n".to_string())
    );
    let (status, out) = ran(&args("p/t.txtpb"), &made, None, &place);
    assert_eq!(status, 1);
    assert_eq!(
        out,
        format!(
            "p/t.txtpb doesn't exist yet: create it with\n  {UPDATE_ALL}\nor this one with\n  \
             bazel run //p:t -- --update\n"
        )
    );
    let other = text(&[golden(&failing("gf180mcuD", "no"))], "//p:t");
    let (status, out) = ran(&args("p/t.txtpb"), &made, Some(&other), &place);
    assert_eq!(status, 1);
    assert!(
        out.starts_with(
            "p/t.txtpb differs from what was drawn (1 of 1 entry new or changed):\n  gf180mcuD: \
             failed before (no), now drawn"
        ),
        "{out}"
    );
    assert!(out.contains("  bazel run //p:t -- --dump=<directory>\n"));
    assert!(out.contains("full, is bazel-testlogs/p/t/test.outputs/t.txtpb\n"));
    assert_eq!(
        std::fs::read_to_string(outputs.join("t.txtpb")).unwrap(),
        content
    );
    let (status, out) = ran(&args("p/t.txtpb"), &made, Some("<<<<<<<\n"), &place);
    assert_eq!(status, 1);
    assert!(out.starts_with(
        "p/t.txtpb can't be parsed: 1:1 : '<<<<<<<': Expected identifier or number, got <.\nIf \
         a merge left conflicts in it, write it anew with\n"
    ));
}

#[test]
fn an_update_writes_the_file_into_the_workspace_and_names_it() {
    let workspace = directory("workspace");
    let written = workspace.join("written");
    let place = Place {
        workspace: Some(workspace.display().to_string()),
        ..Default::default()
    };
    let made = vec![drawn("gf180mcuD", drawing())];
    let mut update = args("p/q/t.txtpb");
    update.update = true;
    update.written = written.clone();
    assert_eq!(
        ran(&update, &made, None, &place),
        (0, "Wrote p/q/t.txtpb: 1 entry\n".to_string())
    );
    let content = std::fs::read_to_string(workspace.join("p/q/t.txtpb")).unwrap();
    assert_eq!(content, text(&[golden(&made[0])], "//p:t"));
    let old = text(&[golden(&failing("gf180mcuD", "no"))], "//p:t");
    assert_eq!(
        ran(&update, &made, Some(&old), &place).1,
        "Wrote p/q/t.txtpb: 1 of 1 entry new or changed\n  gf180mcuD: failed before (no), now \
         drawn: 3 shapes, (-3.66, 0) to (3.66, 14.48) um\n"
    );
    assert_eq!(
        ran(&update, &made, Some("{"), &place).1,
        "p/q/t.txtpb can't be parsed: 1:1 : '{': Expected identifier or number, got {.\nWrote \
         p/q/t.txtpb anew: 1 entry\n"
    );
    assert_eq!(
        std::fs::read_to_string(&written).unwrap(),
        "p/q/t.txtpb\np/q/t.txtpb\np/q/t.txtpb\n"
    );
    // The file `--written` names as Python's `Path` keeps it, without a
    // trailing slash.
    let mut slashed = update.clone();
    slashed.written = PathBuf::from(format!("{}/", written.display()));
    assert_eq!(ran(&slashed, &made, None, &place).0, 0);
    assert_eq!(
        std::fs::read_to_string(&written).unwrap(),
        "p/q/t.txtpb\n".repeat(4)
    );
    assert_eq!(
        ran(&update, &made, None, &Place::default()),
        (
            2,
            "--update writes into the source tree: run it with bazel run\n".to_string()
        )
    );
}

#[test]
fn an_update_of_another_modules_golden_writes_nothing() {
    // A block of another module's repository: its golden file isn't in the
    // workspace that `bazel run` runs in, whose file of the same path an
    // update would write. It is refused before any entry is made or the
    // golden file read; the test, without `--update`, still runs.
    let workspace = directory("other_repository");
    let place = Place {
        workspace: Some(workspace.display().to_string()),
        ..Default::default()
    };
    let mut update = args("cell/cell_layout_golden.txtpb");
    update.target = "@@other+//cell:cell_layout_golden".into();
    update.repository = "other+".into();
    update.update = true;
    let mut out = String::new();
    let status = run(
        &update,
        &mut || panic!("no entry is made"),
        &Shard::default(),
        &mut || panic!("no golden file is read"),
        &place,
        &mut out,
    )
    .unwrap();
    assert_eq!(
        (status, out),
        (
            2,
            "--update writes cell/cell_layout_golden.txtpb into the workspace that bazel run \
             runs in, but @@other+//cell:cell_layout_golden is of another module, @@other+, \
             whose sources aren't there: update its golden file in that module's own \
             workspace\n"
                .to_string()
        )
    );
    assert_eq!(std::fs::read_dir(&workspace).unwrap().count(), 0);
    let made = vec![drawn("gf180mcuD", drawing())];
    let content = text(&[golden(&made[0])], &update.target);
    update.update = false;
    assert_eq!(ran(&update, &made, Some(&content), &place).0, 0);
    // A failing test says where its golden file is updated: in that
    // module's own workspace, as --update refuses it in this one.
    let (status, out) = ran(&update, &made, None, &place);
    assert_eq!(status, 1);
    assert!(
        out.contains("  bazel run //cell:cell_layout_golden -- --update\n")
            && !out.contains("@@other+//cell"),
        "{out}"
    );
    assert!(
        out.ends_with(
            "in the workspace of @@other+, another module's, whose golden file --update \
             refuses to write here\n"
        ),
        "{out}"
    );
}

#[test]
fn a_snapshot_update_writes_only_the_spdx_notice_it_is_given() {
    let workspace = directory("snapshot_spdx");
    let place = Place {
        workspace: Some(workspace.display().to_string()),
        ..Default::default()
    };
    let made = [drawn("gf180mcuD", drawing())];
    let expected = text(&[golden(&made[0])], "//p:t");
    let source = "framework_tests/private/golden/t.txtpb";
    let mut update = args(source);
    update.update = true;
    assert_eq!(ran(&update, &made, None, &place).0, 0);
    let destination = workspace.join(source);
    assert_eq!(std::fs::read_to_string(&destination).unwrap(), expected);

    update.spdx_header =
        "# SPDX-FileCopyrightText: Example Project\n# SPDX-License-Identifier: MIT\n\n".into();
    assert_eq!(ran(&update, &made, None, &place).0, 0);
    assert_eq!(
        std::fs::read_to_string(destination).unwrap(),
        format!("{}{expected}", update.spdx_header)
    );
}

#[test]
fn a_shard_updates_nothing_and_its_entries_must_be_named_once() {
    let mut update = args("p/t.txtpb");
    update.update = true;
    let mut out = String::new();
    let status = run(
        &update,
        &mut || panic!("no entry is made"),
        &Shard::new(2, 1).unwrap(),
        &mut || Ok(None),
        &Place::default(),
        &mut out,
    );
    assert_eq!(status, Ok(2));
    assert!(out.starts_with("--update needs every entry"));
    let twice = vec![failing("a", "x"), failing("a", "y")];
    let failed = run(
        &args("p/t.txtpb"),
        &mut || Ok(twice.clone()),
        &Shard::default(),
        &mut || Ok(None),
        &Place::default(),
        &mut String::new(),
    );
    assert_eq!(
        failed,
        Err(raised("ValueError", "entries named more than once: a"))
    );
    assert_eq!(
        Shard::new(2, 2),
        Err(raised("ValueError", "invalid test shard coordinates"))
    );
    let shard = Shard::from_env(&|name: &str| match name {
        "TEST_TOTAL_SHARDS" => Some("3".into()),
        "TEST_SHARD_INDEX" => Some(" 2 ".into()),
        _ => None,
    })
    .unwrap();
    assert_eq!(shard.select(&[0, 1, 2, 3, 4, 5]), [2, 5]);
    // A variable set empty, as Python's `int` refuses it; digits past
    // ASCII, which Python's `int` reads, refused by name.
    let of = |count: &'static str| {
        Shard::from_env(&move |name: &str| (name == "TEST_TOTAL_SHARDS").then(|| count.into()))
    };
    assert_eq!(
        of(""),
        Err(raised(
            "ValueError",
            "invalid literal for int() with base 10: ''"
        ))
    );
    assert_eq!(
        of("\u{ff11}"),
        Err(raised(
            "ValueError",
            "TEST_TOTAL_SHARDS is '\u{ff11}', which Bazel writes in ASCII digits"
        ))
    );
    // The status file touched: made, or its time made now.
    let status = directory("status").join("touched");
    std::fs::write(&status, "kept").unwrap();
    let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1000);
    std::fs::File::options()
        .append(true)
        .open(&status)
        .unwrap()
        .set_modified(old)
        .unwrap();
    let path = status.display().to_string();
    Shard::from_env(&|name: &str| (name == "TEST_SHARD_STATUS_FILE").then(|| path.clone()))
        .unwrap();
    let touched = std::fs::metadata(&status).unwrap();
    assert!(touched.modified().unwrap() > old);
    assert_eq!(std::fs::read_to_string(&status).unwrap(), "kept");
}

#[test]
fn a_text_and_an_error_are_pythons() {
    assert_eq!(
        read_text(b"a\r\nb\rc\n".to_vec()),
        Ok("a\nb\nc\n".to_string())
    );
    for (bytes, words) in [
        (
            &b"ab\xff"[..],
            "'utf-8' codec can't decode byte 0xff in position 2: invalid start byte",
        ),
        (
            b"\xe2\x82(",
            "'utf-8' codec can't decode bytes in position 0-1: invalid continuation byte",
        ),
        (
            b"a\xe2\x82",
            "'utf-8' codec can't decode bytes in position 1-2: unexpected end of data",
        ),
    ] {
        assert_eq!(
            read_text(bytes.to_vec()),
            Err(raised("UnicodeDecodeError", words))
        );
    }
    assert_eq!(raised("ValueError", "").to_string(), "ValueError");
    assert_eq!(raised("ValueError", "no").to_string(), "ValueError: no");
}

/// `drawing()` dumped, written out by hand rather than by the printer that
/// it holds to, so that a printer that loses a part fails: each cell, the
/// top's placement among them, each device, the box and the description.
const DUMPED: &str = "cells {\n  name: \"child\"\n  geometry {\n    shapes {\n      layer: \"m1\" \
                      net: \"a\" rect { x1: 100 y1: 50 }\n    }\n    shapes {\n      layer: \"m2\" \
                      net: \"b\" rect { x0: 200 x1: 300 y1: 50 }\n    }\n    pins {\n      net: \
                      \"a\" layer: \"m1\" rect { x1: 10 y1: 10 }\n    }\n  }\n}\ncells {\n  name: \
                      \"elsewhere\"\n  external_gds {\n    gds: \"\\001\\002\\003\"\n    cell: \
                      \"elsewhere\"\n    pins {\n      net: \"x\" layer: \"m1\" rect { x1: 10 y1: 10 \
                      }\n    }\n    pins {\n      net: \"y\" layer: \"m1\" rect { x1: 10 y1: 10 }\n    \
                      }\n  }\n}\ncells {\n  name: \"top\"\n  geometry {\n    shapes {\n      layer: \
                      \"m1\" net: \"a\" rect { x0: -3660 x1: -3560 y1: 50 }\n    }\n    placements \
                      {\n      name: \"X1\" cell: \"child\"\n    }\n  }\n}\ndevices {\n  device: \"M1\" \
                      count: 2\n}\nbbox {\n  x0: -3660 x1: 3660 y1: 14480\n}\ndescription: \"rows\"\n";

#[test]
fn a_dumped_drawing_has_each_flat_message_on_a_line() {
    assert_eq!(dumped(&drawing()), DUMPED);
    let mut child = drawing();
    child.cells.truncate(1);
    assert_eq!(
        dumped(&child),
        "cells {\n  name: \"child\"\n  geometry {\n    shapes {\n      layer: \"m1\" net: \"a\" \
         rect { x1: 100 y1: 50 }\n    }\n    shapes {\n      layer: \"m2\" net: \"b\" rect { x0: \
         200 x1: 300 y1: 50 }\n    }\n    pins {\n      net: \"a\" layer: \"m1\" rect { x1: 10 y1: \
         10 }\n    }\n  }\n}\ndevices {\n  device: \"M1\" count: 2\n}\nbbox {\n  x0: -3660 x1: \
         3660 y1: 14480\n}\ndescription: \"rows\"\n"
    );
    // A cell drawn elsewhere: its name as it is, its GDS's bytes past ASCII
    // in octal, as Python's printer writes them.
    let mut elsewhere = drawing();
    elsewhere.cells = vec![elsewhere.cells.swap_remove(1)];
    elsewhere.cells[0].name = "els\u{e9}".into();
    external_of(&mut elsewhere, 0).gds = vec![1, 0x41, 0xff, 0x22];
    elsewhere.devices.clear();
    elsewhere.bbox = Default::default();
    elsewhere.description.clear();
    assert_eq!(
        dumped(&elsewhere),
        "cells {\n  name: \"els\u{e9}\"\n  external_gds {\n    gds: \"\\001A\\377\\\"\"\n    cell: \
         \"elsewhere\"\n    pins {\n      net: \"x\" layer: \"m1\" rect { x1: 10 y1: 10 }\n    }\n    \
         pins {\n      net: \"y\" layer: \"m1\" rect { x1: 10 y1: 10 }\n    }\n  }\n}\n"
    );
    let at = directory("dump");
    let mut out = String::new();
    dump(&[drawn("sky130A a/b", child)], &at, &mut out).unwrap();
    assert!(at.join("sky130A_a_b.txtpb").exists());
    assert_eq!(
        out,
        format!("Wrote the Drawings of 1 entry to {}\n", at.display())
    );
}

/// Whether `change` makes the pins', the shapes' and the other data's hashes
/// of `base` differ, each of 64 hex digits, where it always makes the whole
/// drawing's differ.
fn parts_changed(base: &Drawing, change: &dyn Fn(&mut Drawing)) -> [bool; 3] {
    let before = hashes(base);
    let mut changed = base.clone();
    change(&mut changed);
    let after = hashes(&changed);
    assert_ne!(after[3], before[3], "the whole drawing's hash");
    for hash in &after[..3] {
        assert_eq!(hash.len(), 64, "{hash}");
    }
    [0, 1, 2].map(|k| after[k] != before[k])
}

/// How `change` makes `base`'s entry differ, in the run's words.
fn worded(base: &Drawing, change: &dyn Fn(&mut Drawing)) -> Vec<String> {
    let mut changed = base.clone();
    change(&mut changed);
    differences(
        &[golden(&drawn("x", base.clone()))],
        &[golden(&drawn("x", changed))],
    )
}

/// An edit of a part of a drawing.
type Edit<T> = fn(&mut T);

fn rect_of(rect: &mut buffa::MessageField<Rect, buffa::Inline<Rect>>) -> &mut Rect {
    rect.as_option_mut().expect("a rectangle")
}

#[test]
fn a_pins_each_field_in_a_child_or_its_parent_changes_the_pins_alone() {
    let mut base = drawing();
    geometry_of(&mut base, 2).pins.push(pin("t"));
    for k in [0, 2] {
        let edits: [Edit<Pin>; 6] = [
            |p| p.net = "other".into(),
            |p| p.layer = "m3".into(),
            |p| rect_of(&mut p.rect).x0 += 5,
            |p| rect_of(&mut p.rect).y0 += 5,
            |p| rect_of(&mut p.rect).x1 += 5,
            |p| rect_of(&mut p.rect).y1 += 5,
        ];
        for edit in edits {
            assert_eq!(
                parts_changed(&base, &|d| edit(&mut geometry_of(d, k).pins[0])),
                [true, false, false],
                "cell {k}"
            );
        }
    }
    assert_eq!(
        worded(&base, &|d| rect_of(&mut geometry_of(d, 2).pins[0].rect)
            .x1 += 5),
        ["x: only pins differ"]
    );
}

#[test]
fn a_shapes_each_field_changes_the_shapes_alone() {
    let base = drawing();
    let edits: [Edit<Shape>; 6] = [
        |s| s.layer = "m3".into(),
        |s| s.net = "other".into(),
        |s| rect_of(&mut s.rect).x0 += 5,
        |s| rect_of(&mut s.rect).y0 += 5,
        |s| rect_of(&mut s.rect).x1 += 5,
        |s| rect_of(&mut s.rect).y1 += 5,
    ];
    for edit in edits {
        assert_eq!(
            parts_changed(&base, &|d| edit(&mut geometry_of(d, 0).shapes[0])),
            [false, true, false]
        );
    }
    assert_eq!(
        worded(&base, &|d| rect_of(
            &mut geometry_of(d, 0).shapes[0].rect
        )
        .y1 += 5),
        ["x: only shapes/geometry differ"]
    );
}

#[test]
fn a_placements_each_transform_and_its_cell_change_the_pins_and_the_shapes() {
    let base = drawing();
    let edits: [(&str, Edit<Placement>); 5] = [
        ("x", |p| p.x = 5),
        ("y", |p| p.y = 5),
        ("rotation", |p| p.rotation = 90),
        ("mirror", |p| p.mirror = true),
        ("cell", |p| p.cell = "another_child".into()),
    ];
    for (field, edit) in edits {
        let change = |d: &mut Drawing| edit(&mut geometry_of(d, 2).placements[0]);
        assert_eq!(
            parts_changed(&base, &change),
            [true, true, false],
            "{field}"
        );
        assert_eq!(
            worded(&base, &change),
            ["x: pins and shapes/geometry differ"],
            "{field}"
        );
    }
}

#[test]
fn a_cell_drawn_elsewhere_is_its_shapes_and_its_declared_pins() {
    let base = drawing();
    assert_eq!(
        parts_changed(&base, &|d| external_of(d, 1).gds = b"other GDS".to_vec()),
        [false, true, false]
    );
    assert_eq!(
        parts_changed(&base, &|d| external_of(d, 1).cell = "other_cell".into()),
        [false, true, false]
    );
    assert_eq!(
        parts_changed(&base, &|d| rect_of(&mut external_of(d, 1).pins[0].rect)
            .x0 += 5),
        [true, false, false]
    );
}

#[test]
fn the_devices_the_dummies_and_the_box_are_other_data() {
    let base = drawing();
    let counted = |d: &mut Drawing| d.devices[0].count += 1;
    assert_eq!(parts_changed(&base, &counted), [false, false, true]);
    assert_eq!(
        worded(&base, &counted),
        ["x: only other drawing data differ"]
    );
    let dummy = |d: &mut Drawing| {
        let geometry = geometry_of(d, 0);
        geometry.dummies.push(Default::default());
        geometry.dummies[0].name = "dummy1".into();
    };
    assert_eq!(parts_changed(&base, &dummy), [false, false, true]);
    assert_eq!(
        parts_changed(&base, &|d| rect_of(&mut d.bbox).x0 -= 5),
        [false, false, true]
    );
}

#[test]
fn the_description_is_hashed_apart_and_the_facts_count_each_cell_once() {
    let base = drawing();
    let mut reworded = base.clone();
    reworded.description = "reworded".into();
    assert_eq!(hashes(&base), hashes(&reworded));
    let (a, b) = (
        golden(&drawn("x", base.clone())),
        golden(&drawn("x", reworded)),
    );
    assert_ne!(facts(&a).description_sha256, facts(&b).description_sha256);
    // The child counted once, though placed three times.
    let mut placed = base;
    for name in ["X2", "X3"] {
        geometry_of(&mut placed, 2).placements.push(Placement {
            name: name.into(),
            cell: "child".into(),
            x: 500,
            ..Default::default()
        });
    }
    let d = facts(&golden(&drawn("x", placed))).clone();
    assert_eq!((d.shapes, d.pins, d.cells), (Some(3), Some(3), Some(3)));
}

#[test]
fn a_golden_file_without_the_parts_hashes_is_to_be_updated_not_redrawn() {
    let new = golden(&drawn("x", drawing()));
    let mut old = new.clone();
    if let Some(golden::Result::Drawn(d)) = &mut old.result {
        d.pins_sha256.clear();
        d.shapes_sha256.clear();
        d.other_sha256.clear();
    }
    assert_eq!(
        differences(std::slice::from_ref(&old), std::slice::from_ref(&new)),
        ["x: component hashes missing or added: update the golden file"]
    );
}

#[test]
fn the_tally_counts_the_changed_the_stopped_and_the_gone_apart() {
    let old = [entry("a", 3, "x"), entry("b", 3, "x"), entry("c", 3, "x")];
    assert_eq!(
        differences(&old[..2], &[old[0].clone(), golden(&failing("c", "E: no"))]),
        ["c: new, fails: E: no", "b: no longer drawn"]
    );
    // Not those that are no longer drawn, nor their order.
    let reversed: Vec<Golden> = old.iter().rev().cloned().collect();
    let other = [entry("a", 3, "y"), entry("d", 3, "x")];
    assert_eq!(
        (
            changed(&old, &old[..2]),
            changed(&old, &reversed),
            changed(&old, &other)
        ),
        (0, 0, 2)
    );
    assert_eq!(tally(&old, &old), "0 of 3 entries new or changed");
    assert_eq!(
        tally(&old, &old[..2]),
        "0 of 2 entries new or changed, 1 no longer drawn"
    );
    assert_eq!(
        tally(&old, &other),
        "2 of 2 entries new or changed, 2 no longer drawn"
    );
    // Only the drawings that started failing are named.
    let failed = |name: &str, error: &str| golden(&failing(name, error));
    let before = [
        entry("a", 3, "x"),
        failed("b", "E: old"),
        entry("c", 3, "x"),
        entry("removed", 3, "x"),
        failed("fixed", "E: old"),
    ];
    let after = [
        failed("a", "E: new"),
        failed("b", "E: changed"),
        failed("c", "E: new"),
        failed("added", "E: new"),
        entry("fixed", 3, "x"),
    ];
    assert_eq!(
        tally(&before, &after),
        "5 of 5 entries new or changed, 2 stopped drawing (a, c), 1 no longer drawn"
    );
}

#[test]
fn a_change_of_drawing_and_description_and_an_errors_lines_are_worded() {
    let mut reworded = entry("a", 3, "y");
    if let Some(golden::Result::Drawn(d)) = &mut reworded.result {
        d.description_sha256 = "ee".into();
    }
    assert_eq!(
        differences(&[entry("a", 3, "x")], &[reworded]),
        ["a: the drawing differs, its facts don't; the description differs too"]
    );
    assert_eq!(
        differences(
            &[entry("a", 3, "x")],
            &[golden(&failing("a", "E: no\nmore"))]
        ),
        ["a: drawn before (3 shapes, (-3.66, 0) to (3.66, 14.48) um), now fails: E: no\\nmore"]
    );
    // An error of `finish`, its cell's name alone on its first line: what
    // is wrong shown on the line, as much of it as is shown.
    let error = format!(
        "LayoutError: ota_1:\n  x and y are shorted: m3 (0, 1)-(2, 3) touches m3 (2, 1)-(4, \
         3)\n\nRows:\n{}",
        "a plan\n".repeat(40)
    );
    let one_line = |text: &str| format!("{}...", &text.replace('\n', "\\n")[..157]);
    let shown = one_line(&error);
    let fails = golden(&failing("a", &error));
    assert_eq!(
        differences(&[], std::slice::from_ref(&fails)),
        [format!("a: new, fails: {shown}")]
    );
    assert_eq!(
        differences(&[entry("a", 3, "x")], std::slice::from_ref(&fails)),
        [format!(
            "a: drawn before (3 shapes, (-3.66, 0) to (3.66, 14.48) um), now fails: {shown}"
        )]
    );
    let found = differences(std::slice::from_ref(&fails), &[entry("a", 3, "x")]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains(&format!("failed before ({shown})")),
        "{found:?}"
    );
    let other = error.replace("x and y", "x and z");
    assert_eq!(
        differences(&[fails], &[golden(&failing("a", &other))]),
        [format!(
            "a: another error: {} (was: {shown})",
            one_line(&other)
        )]
    );
    // Alike past what is shown, after a line break.
    let start = format!("E: no\n{}", "x".repeat(200));
    assert_eq!(
        differences(
            &[golden(&failing("a", &format!("{start}\nsecond")))],
            &[golden(&failing("a", &format!("{start}\nthird")))]
        ),
        [format!(
            "a: another error, alike in its first 207 characters: ...{x}\\nthird (was: \
             ...{x}\\nsecond)",
            x = "x".repeat(39)
        )]
    );
    // Long first lines that differ at once, each shortened.
    let (old, new) = (
        format!("E: {}", "x".repeat(300)),
        format!("F: {}", "x".repeat(300)),
    );
    assert_eq!(
        differences(
            &[golden(&failing("a", &old))],
            &[golden(&failing("a", &new))]
        ),
        [format!(
            "a: another error: {}... (was: {}...)",
            &new[..157],
            &old[..157]
        )]
    );
}

#[test]
fn a_golden_files_header_is_comments_alone() {
    let written = text(&[golden(&failing("a", "no"))], "//p:t");
    let (header, rest) = written.split_once("\n\n").unwrap();
    assert!(header.lines().all(|line| line.starts_with('#')), "{header}");
    assert!(rest.starts_with("entries {"));
    let empty = text(&[], "//p:t");
    assert!(!empty.contains("\n\n"));
    assert_eq!(parse(&empty).unwrap(), Vec::<Golden>::new());
}

/// Three entries, as a size variants' test draws them: two drawn, one
/// failing between them; their top's shape a grid step wider, `wider`.
fn three(wider: bool) -> Vec<Entry> {
    let mut drawn_once = drawing();
    if wider {
        rect_of(&mut geometry_of(&mut drawn_once, 2).shapes[0].rect).x1 += 5;
    }
    vec![
        drawn("gf180mcuD", drawn_once.clone()),
        failing("gf180mcuD M1 fingers+1", "ValueError: odd"),
        drawn("sky130A", drawn_once),
    ]
}

/// The golden file of `entries`.
fn file_of(entries: &[Entry]) -> String {
    text(&entries.iter().map(golden).collect::<Vec<_>>(), "//p:t")
}

#[test]
fn a_shard_compares_its_own_entries_with_the_golden_files_alone() {
    let before = three(false);
    let content = file_of(&before);
    let place = Place::default();
    // Each shard passes, one of no entries too.
    for index in 0..4_i64 {
        let shard = Shard::new(4, index).unwrap();
        let (status, out) = ran_sharded(
            &args("p/t.txtpb"),
            &shard.select(&before),
            Some(&content),
            &place,
            &shard,
        );
        assert_eq!(status, 0, "{index}: {out}");
    }
    // A change of each kind, an entry's, a new one, one no longer drawn,
    // another order and an entry twice, fails a shard.
    let mut added = before.clone();
    added.push(failing("new", "ValueError: new"));
    let reversed: Vec<Entry> = before.iter().rev().cloned().collect();
    let twice = vec![before[0].clone(), before[0].clone(), before[2].clone()];
    for after in [three(true), added, before[..2].to_vec(), reversed, twice] {
        let statuses: Vec<i32> = (0..2_i64)
            .map(|index| {
                let shard = Shard::new(2, index).unwrap();
                let selected = shard.select(&after);
                ran_sharded(
                    &args("p/t.txtpb"),
                    &selected,
                    Some(&content),
                    &place,
                    &shard,
                )
                .0
            })
            .collect();
        let names: Vec<&str> = after.iter().map(|e| e.name.as_str()).collect();
        assert!(statuses.contains(&1), "{names:?}: {statuses:?}");
    }
    // A name twice in the golden file shows in the shard that has both.
    let doubled = file_of(&[before[0].clone(), before[1].clone(), before[0].clone()]);
    let (status, out) = ran_sharded(
        &args("p/t.txtpb"),
        &[before[0].clone(), before[2].clone()],
        Some(&doubled),
        &place,
        &Shard::new(2, 0).unwrap(),
    );
    assert_eq!(status, 1);
    assert!(
        out.contains("gf180mcuD: more than once in the golden file\n"),
        "{out}"
    );
}

#[test]
fn a_shards_partial_golden_file_is_named_as_the_shards() {
    let outputs = directory("shard_outputs");
    let place = Place {
        outputs: Some(outputs.display().to_string()),
        ..Default::default()
    };
    let shard = Shard::new(2, 0).unwrap();
    let selected = shard.select(&three(true));
    let mut sharded = args("blocks/x/x_layout_golden.txtpb");
    sharded.target = "//blocks/x:x_layout_golden".into();
    let (status, out) = ran_sharded(
        &sharded,
        &selected,
        Some(&file_of(&three(false))),
        &place,
        &shard,
    );
    assert_eq!(status, 1);
    let file = "x_layout_golden.shard_1_of_2.txtpb";
    assert!(
        out.contains("This shard's partial golden file, with every error in\n"),
        "{out}"
    );
    assert!(out.contains(&format!(
        "full, is bazel-testlogs/blocks/x/x_layout_golden/shard_1_of_2/test.outputs/{file}\n"
    )));
    // `bazel run` refuses a sharded test unless it runs unsharded.
    let unsharded = "bazel run --test_sharding_strategy=disabled //blocks/x:x_layout_golden";
    assert!(out.contains(&format!("  {unsharded} -- --dump=<directory>\n")));
    assert!(out.contains(&format!("  {unsharded} -- --update\n")));
    assert_eq!(
        parse(&std::fs::read_to_string(outputs.join(file)).unwrap()).unwrap(),
        selected.iter().map(golden).collect::<Vec<_>>()
    );
}

#[test]
fn a_run_names_what_is_no_longer_drawn_another_order_and_a_file_it_cant_read() {
    let before = three(false);
    let content = file_of(&before);
    let (status, out) = ran(
        &args("p/t.txtpb"),
        &before[..2],
        Some(&content),
        &Place::default(),
    );
    assert_eq!(status, 1);
    assert!(
        out.starts_with(
            "p/t.txtpb differs from what was drawn (0 of 2 entries new or changed, 1 no longer \
             drawn):\n  sky130A: no longer drawn\n"
        ),
        "{out}"
    );
    let reversed: Vec<Entry> = before.iter().rev().cloned().collect();
    let (status, out) = ran(
        &args("p/t.txtpb"),
        &reversed,
        Some(&content),
        &Place::default(),
    );
    assert_eq!(status, 1);
    assert!(
        out.starts_with(
            "p/t.txtpb differs from what was drawn (0 of 3 entries new or changed):\n  the \
             entries are in another order\n"
        ),
        "{out}"
    );
    // A golden file that can't be read: the file the test would write is
    // in its outputs all the same.
    let outputs = directory("unreadable_outputs");
    let place = Place {
        outputs: Some(outputs.display().to_string()),
        ..Default::default()
    };
    let conflicted = format!(
        "<<<<<<< ours\n{content}=======\n{}>>>>>>> theirs\n",
        file_of(&three(true))
    );
    let (status, out) = ran(&args("p/t.txtpb"), &before, Some(&conflicted), &place);
    assert_eq!(status, 1);
    assert!(
        out.contains("\nIf a merge left conflicts in it, write it anew with\n"),
        "{out}"
    );
    assert!(out.contains("  bazel run //p:t -- --update\n"));
    assert_eq!(
        std::fs::read_to_string(outputs.join("t.txtpb")).unwrap(),
        content
    );
}

#[test]
fn a_dump_writes_the_drawn_entries_alone_and_never_two_to_a_file() {
    let working = directory("working");
    let place = Place {
        working: Some(working.display().to_string()),
        ..Default::default()
    };
    let mut dumping = args("p/t.txtpb");
    dumping.dump = "drawings".into();
    let (status, out) = ran(&dumping, &three(false), None, &place);
    assert_eq!(status, 1);
    assert!(
        out.starts_with(&format!(
            "Wrote the Drawings of 2 entries to {}\n",
            working.join("drawings").display()
        )),
        "{out}"
    );
    let mut files: Vec<String> = std::fs::read_dir(working.join("drawings"))
        .unwrap()
        .map(|file| file.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    files.sort();
    assert_eq!(files, ["gf180mcuD.txtpb", "sky130A.txtpb"]);
    assert_eq!(
        std::fs::read_to_string(working.join("drawings/gf180mcuD.txtpb")).unwrap(),
        DUMPED
    );
    // Two entries whose names give one file: refused, before anything is
    // written.
    let other = directory("working_twice");
    let place = Place {
        working: Some(other.display().to_string()),
        ..Default::default()
    };
    let twice = vec![drawn("a b", drawing()), drawn("a_b", drawing())];
    let refused = run(
        &dumping,
        &mut || Ok(twice.clone()),
        &Shard::default(),
        &mut || Ok(None),
        &place,
        &mut String::new(),
    );
    assert_eq!(
        refused,
        Err(raised(
            "ValueError",
            "'a b' and 'a_b' would both be a_b.txtpb"
        ))
    );
    assert!(!other.join("drawings").exists());
}

/// The bytes of `field` set, as a message holding it alone writes them: a
/// number or a choice of 1, a text of "set", an empty message; one element
/// of a repeated field.
fn set_field(field: &buffa_descriptor::FieldDescriptor) -> Vec<u8> {
    use buffa_descriptor::ScalarType;
    let kind = match field.kind() {
        FieldKind::Singular(kind) | FieldKind::List(kind) => kind,
        FieldKind::Map { .. } => panic!("{} is a map, which cell.proto has none of", field.name()),
    };
    // (wire type, value)
    let (wire, value): (u32, Vec<u8>) = match kind {
        SingularKind::Scalar(ScalarType::Double | ScalarType::Fixed64 | ScalarType::Sfixed64) => {
            (1, 1.5f64.to_bits().to_le_bytes().to_vec())
        }
        SingularKind::Scalar(ScalarType::Float | ScalarType::Fixed32 | ScalarType::Sfixed32) => {
            (5, 1.5f32.to_bits().to_le_bytes().to_vec())
        }
        SingularKind::Scalar(ScalarType::String | ScalarType::Bytes) => (2, b"\x03set".to_vec()),
        SingularKind::Message(_) => (2, vec![0]),
        SingularKind::Scalar(_) | SingularKind::Enum(_) => (0, vec![1]),
    };
    let mut tag = (field.number() << 3) | wire;
    let mut bytes = Vec::new();
    while tag >= 0x80 {
        bytes.push((tag & 0x7f) as u8 | 0x80);
        tag >>= 7;
    }
    bytes.push(tag as u8);
    bytes.extend(value);
    bytes
}

#[test]
fn every_field_of_a_geometry_changes_the_whole_hash_and_its_parts() {
    // Each field of Geometry, as golden.proto's descriptors list them, so
    // also one that a later version of cell.proto adds: set in the top
    // cell, it changes the drawing's hash and the hashes of the parts that
    // keep it, the other data's but of its shapes, its pins and its
    // placements.
    let pool = Arc::clone(&POOL);
    let geometry = pool
        .message_index("ledare.Geometry")
        .expect("golden.proto's descriptors hold ledare.Geometry");
    let base = drawing();
    let fields = pool.message(geometry).fields();
    assert!(fields.len() > 20, "{}", fields.len());
    for field in fields {
        let mut bytes = geometry_of(&mut base.clone(), 2).encode_to_vec();
        bytes.extend(set_field(field));
        let changed = Geometry::decode_from_slice(&bytes).expect("a geometry");
        let parts = match field.name() {
            "shapes" => [false, true, false],
            "pins" => [true, false, false],
            "placements" => [true, true, false],
            _ => [false, false, true],
        };
        assert_eq!(
            parts_changed(&base, &|d| *geometry_of(d, 2) = changed.clone()),
            parts,
            "{}",
            field.name()
        );
    }
    // A shape that G13's relaxation added as a strip, which GDS writes
    // merged with its net's metal, draws its shapes otherwise.
    assert_eq!(
        parts_changed(&base, &|d| geometry_of(d, 0).shapes[1].relaxed_strip = true),
        [false, true, false]
    );
}
