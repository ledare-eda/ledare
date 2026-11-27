// Tests of the crate `golden`: an entry's facts and hashes, whole and in
// their parts; the golden file's text and its reading, and the reading's
// refusals in Python's words; how two files' entries differ; a test's run,
// its files and its words; and a Drawing written for a diff, as golden.py
// gives each.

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
fn a_golden_file_is_read_in_the_forms_that_golden_py_writes() {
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
    // comments; a field left out, as older versions of golden.py did.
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
        assert_eq!(python_format::float_repr(x0), value);
    }
}

#[test]
fn a_form_that_golden_py_doesnt_write_is_refused_by_name() {
    let refused = |text: &str| parse(text).unwrap_err().0;
    // Integers that Python reads, as 462 or another, or refuses: none is
    // golden.py's.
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
                "1:27 : '{text}': golden.py doesn't write the integer {value}: it writes one in \
                 decimal, as Python's str does"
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
                "1:30 : '{text}': golden.py doesn't write the float {value}: it writes one as \
                 Python's repr does"
            )
        );
    }
    // Escapes and characters, each but as golden.py escapes it.
    let every = "it escapes a tab, a line feed and a return as \\t, \\n and \\r, another \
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
            "\\400 for '\u{100}': it writes it as \u{100}".to_string(),
        ),
        (r"\101", r"\101 for 'A': it writes it as A".to_string()),
        (r"\011", r"\011 for '\t': it writes it as \t".to_string()),
        (r"\0", r"\0 for '\x00': it writes it as \000".to_string()),
        ("a'b", r#""'" unescaped: it writes it as \'"#.to_string()),
        ("a\tb", r"'\t' unescaped: it writes it as \t".to_string()),
    ] {
        let text = format!("entries {{ name: \"{name}\" }}");
        assert_eq!(
            refused(&text),
            format!("1:17 : '{text}': golden.py doesn't write {why}"),
            "{name}"
        );
    }
    let cases = [
        (
            "entries { name: \"abc\\\"",
            "1:17 : 'entries { name: \"abc\\\"': golden.py doesn't write a backslash at a \
             string's end: it writes a backslash as \\\\",
        ),
        (
            "entries { name: 'a' }",
            "1:17 : 'entries { name: 'a' }': golden.py doesn't write the string 'a': it writes a \
             string in double quotes",
        ),
        (
            "entries { name: \"a\" \"b\" }",
            "1:21 : 'entries { name: \"a\" \"b\" }': golden.py doesn't write a string in parts, \
             one after another: it writes a string in one pair of quotes",
        ),
        (
            "entries < name: \"a\" >",
            "1:9 : 'entries < name: \"a\" >': golden.py doesn't write < after entries: it writes \
             a message's fields in braces",
        ),
        (
            "entries: [{ name: \"a\" }]",
            "1:8 : 'entries: [{ name: \"a\" }]': golden.py doesn't write a colon after entries: \
             it writes a message's fields after its name, in braces",
        ),
        (
            "entries { name: \"a\"; }",
            "1:20 : 'entries { name: \"a\"; }': golden.py doesn't write ; after a field: it \
             parts fields by whitespace alone",
        ),
        (
            "entries { name: \"a\", }",
            "1:20 : 'entries { name: \"a\", }': golden.py doesn't write , after a field: it \
             parts fields by whitespace alone",
        ),
        (
            "entries { [test]: 1 }",
            "1:11 : 'entries { [test]: 1 }': golden.py doesn't write an extension's field, \
             [...]: golden.proto's messages have no extensions",
        ),
        (
            "entries { error: \"x\" name: \"a\" }",
            "1:22 : golden.py doesn't write name after error: it writes ledare.Golden's fields \
             in their order, each once",
        ),
        (
            "entries { name: \"\" name: \"a\" }",
            "1:20 : golden.py doesn't write name after name: it writes ledare.Golden's fields in \
             their order, each once",
        ),
        (
            "entries { drawn { shapes: 1 sha256: \"s\" } }",
            "1:29 : golden.py doesn't write sha256 after shapes: it writes ledare.Drawn's fields \
             in their order, each once",
        ),
    ];
    for (text, words) in cases {
        assert_eq!(refused(text), words, "{text:?}");
    }
}

#[test]
fn a_golden_file_that_python_refuses_is_refused_in_its_words() {
    // Each as golden.py's `parse` refused it, by protobuf 6.33.4's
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
fn how_entries_differ_is_golden_pys_words() {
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
    // A float by its bits: -0.0 isn't 0.0, as golden.py found, in a golden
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
    let mut out = String::new();
    let status = run(
        args,
        &mut || Ok(made.to_vec()),
        &Shard::default(),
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
    update.written = written.display().to_string();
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
    slashed.written = format!("{}/", written.display());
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

#[test]
fn a_dumped_drawing_has_each_flat_message_on_a_line() {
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
    // in octal, as golden.py's `dumped` wrote them.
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
