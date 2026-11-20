//! The tests of a drawing in a file, apart from any format: how its string
//! reads, where the parser's places stand in the file, its bound, and how it
//! prints. How a bench's fixture reads, checks and prints its drawing, with
//! its elements, is its format's tests' (ledare/spec/format/tests.rs and
//! print_tests.rs).

use schematic_parser::PinNames;

use crate::{At, Drawing, MOST_CELLS, Refusal, Sheets, holds, lines, print, quotable, read};

/// The drawing that `source`, an expression, writes, or why it doesn't,
/// with the text that its range covers.
fn read_in(source: &str) -> Result<(String, String), (String, &'static str)> {
    let parsed = ruff_python_parser::parse_expression(source).expect("parses");
    match read(source, parsed.expr()) {
        Ok(written) => Ok((written.text.to_string(), source[written.range].to_string())),
        Err((range, why)) => Err((source[range].to_string(), why)),
    }
}

/// Where a drawing starts in its tests' file: line 3, column 15, byte 40.
const PLACE: At = At {
    line: 3,
    column: 15,
    start: 40,
    end: 60,
};

fn pins(entries: &[(&str, &[&str])]) -> PinNames {
    entries
        .iter()
        .map(|(name, pins)| {
            (
                name.to_string(),
                pins.iter().map(|pin| pin.to_string()).collect(),
            )
        })
        .collect()
}

#[test]
fn a_drawing_is_one_string_whose_text_is_its_value() {
    // Raw, and not raw where it holds no `\`: the text between the quotes,
    // which its range covers.
    assert_eq!(
        read_in("r\"\"\"\n [a]\\\n\"\"\""),
        Ok(("\n [a]\\\n".to_string(), "\n [a]\\\n".to_string()))
    );
    assert_eq!(
        read_in("\"\"\"\n [a]\n\"\"\""),
        Ok(("\n [a]\n".to_string(), "\n [a]\n".to_string()))
    );
    assert_eq!(read_in("r'x'"), Ok(("x".to_string(), "x".to_string())));
    // A `\` that isn't raw is refused at the string, as it would be read as
    // an escape; as is what isn't one string.
    assert_eq!(
        read_in("\"\"\" \\n \"\"\""),
        Err((
            "\"\"\" \\n \"\"\"".to_string(),
            "a drawing holds `\\`, which a string reads as an escape: write it raw, r\"\"\"...\"\"\""
        ))
    );
    assert_eq!(
        read_in("\"a\" \"b\""),
        Err((
            "\"a\" \"b\"".to_string(),
            "strings written side by side: a drawing is one string"
        ))
    );
    for other in ["f\"\"\"x\"\"\"", "b\"x\"", "drawing", "[\"x\"]"] {
        assert_eq!(
            read_in(other),
            Err((
                other.to_string(),
                "a drawing is a string, as \"\"\"...\"\"\" over its lines"
            )),
            "{other}"
        );
    }
}

#[test]
fn a_drawings_lines_end_as_a_files_do() {
    assert_eq!(lines("a\r\nb\rc\nd"), "a\nb\nc\nd");
}

#[test]
fn the_parsers_places_stand_in_the_file() {
    let drawing = Drawing {
        text: "ab\r\ncdé\rfg\nhi",
        place: Some(PLACE),
    };
    // On the first line, the column after the opening quotes'.
    assert_eq!(
        drawing.at(1, 2, 1),
        Some(At {
            line: 3,
            column: 16,
            start: 41,
            end: 42
        })
    );
    // On a later line, its own, after `\r\n`, `\r` and `\n`, in
    // characters, each range on characters' boundaries.
    assert_eq!(
        drawing.at(2, 3, 1),
        Some(At {
            line: 4,
            column: 3,
            start: 46,
            end: 48
        })
    );
    assert_eq!(
        drawing.at(3, 1, 2),
        Some(At {
            line: 5,
            column: 1,
            start: 49,
            end: 51
        })
    );
    assert_eq!(
        drawing.at(4, 2, 5).map(|at| (at.start, at.end)),
        Some((53, 54))
    );
    // No place, 0, is its first character.
    assert_eq!(drawing.at(0, 0, 1), Some(At { end: 41, ..PLACE }));
    // A model's drawing, read from no file, has none.
    let unplaced = Drawing {
        place: None,
        ..drawing
    };
    assert_eq!(unplaced.at(1, 1, 1), None);
}

#[test]
fn a_drawing_parses_with_its_errors_at_their_places() {
    // A character that the parser refuses, on a line after `\r\n`: at the
    // parser's place, one character wide.
    let drawing = Drawing {
        text: "\r\n [a]\r\n  é\r\n",
        place: Some(PLACE),
    };
    assert_eq!(
        drawing.parse(&PinNames::new()),
        Err(Refusal {
            at: Some(At {
                line: 5,
                column: 3,
                start: 50,
                end: 52
            }),
            message: "the drawing doesn't parse: non-ASCII character 'é'".to_string(),
        })
    );
    let parsed = Drawing {
        text: "\n [a]\n  |\n  p\n VIN\n  n\n  |\n [b]\n",
        place: Some(PLACE),
    };
    let connectivity = parsed
        .parse(&pins(&[("VIN", &["p", "n"])]))
        .expect("parses");
    assert_eq!(connectivity.labeled_nets, ["a", "b"]);
    let vin = &connectivity.elements[0];
    assert_eq!(
        parsed.element(vin),
        Some(At {
            line: 7,
            column: 2,
            start: 55,
            end: 58
        })
    );
}

#[test]
fn a_drawing_past_its_cells_is_refused_before_it_is_parsed() {
    let wide = "x".repeat(1000);
    let text = vec![wide.as_str(); MOST_CELLS / 1000 + 1].join("\n");
    let drawing = Drawing {
        text: &text,
        place: Some(PLACE),
    };
    assert_eq!(
        drawing.parse(&PinNames::new()),
        Err(Refusal {
            at: Some(At {
                end: 41,
                ..PLACE
            }),
            message: "a drawing is at most 100000 cells, its widest line's width times its lines, and this is 1000 by 101: draw it smaller".to_string(),
        })
    );
}

/// Where a second drawing starts in the tests' file: line 12, column 9, byte
/// 200.
const SECOND: At = At {
    line: 12,
    column: 9,
    start: 200,
    end: 230,
};

#[test]
fn sheets_join_with_an_empty_line_between_and_place_each_in_its_own() {
    // The first's lines end in `\r\n`, and the second's last line has no
    // end: each is on lines of its own, with an empty line between.
    let first = Drawing {
        text: "\r\n [a]\r\n  |\r\n  p\r\n VIN\r\n  n\r\n  |\r\n [b]\r\n",
        place: Some(PLACE),
    };
    let sheets = Sheets::new(vec![
        first,
        Drawing {
            text: " [b]\n  |\n  p\n R1\n  n\n  |\n [a]",
            place: Some(SECOND),
        },
    ]);
    assert_eq!(
        sheets.text(),
        "\n [a]\n  |\n  p\n VIN\n  n\n  |\n [b]\n\n\n [b]\n  |\n  p\n R1\n  n\n  |\n [a]"
    );
    // The first's nine lines, its last empty, the empty line between, and
    // the second's seven.
    assert_eq!(sheets.drawing_of(9), Some((0, 9)));
    assert_eq!(sheets.drawing_of(10), None);
    assert_eq!(sheets.drawing_of(11), Some((1, 1)));
    assert_eq!(sheets.drawing_of(17), Some((1, 7)));
    assert_eq!(sheets.drawing_of(18), None);
    // A net's label names one net across them, and each element's place
    // stands in its own drawing.
    let connectivity = sheets
        .parse(&pins(&[("VIN", &["p", "n"]), ("R1", &["p", "n"])]))
        .expect("parses");
    assert_eq!(connectivity.labeled_nets, ["a", "b"]);
    let element = |name: &str| {
        connectivity
            .elements
            .iter()
            .find(|element| element.name == name)
            .expect("drawn")
    };
    let nets = |name: &str| -> Vec<Option<String>> {
        element(name)
            .pins
            .iter()
            .map(|pin| pin.net.clone())
            .collect()
    };
    assert_eq!(nets("VIN"), [Some("a".into()), Some("b".into())]);
    assert_eq!(nets("R1"), [Some("b".into()), Some("a".into())]);
    assert_eq!(
        sheets.element(element("VIN")),
        Some(At {
            line: 7,
            column: 2,
            start: 59,
            end: 62
        })
    );
    assert_eq!(sheets.element(element("VIN")), first.at(5, 2, 3));
    assert_eq!(
        sheets.element(element("R1")),
        Some(At {
            line: 15,
            column: 2,
            start: 214,
            end: 216
        })
    );
    assert_eq!(sheets.at(0, 0, 1), Some(At { end: 41, ..PLACE }));
    assert_eq!(sheets.at(10, 1, 1), None);
    // An error stands at its character in the drawing that holds it.
    let refused = Sheets::new(vec![
        Drawing {
            text: "\n [a]\n",
            place: Some(PLACE),
        },
        Drawing {
            text: "\n  é\n",
            place: Some(SECOND),
        },
    ]);
    assert_eq!(
        refused.parse(&PinNames::new()),
        Err(Refusal {
            at: Some(At {
                line: 13,
                column: 3,
                start: 203,
                end: 205
            }),
            message: "the drawing doesn't parse: non-ASCII character 'é'".to_string(),
        })
    );
    // One drawing is itself.
    let one = Sheets::new(vec![Drawing {
        text: "a\r\nb",
        place: Some(PLACE),
    }]);
    assert_eq!(one.text(), "a\nb");
    assert_eq!(one.drawing_of(2), Some((0, 2)));
}

#[test]
fn a_drawing_prints_as_it_is_raw() {
    assert_eq!(print("\n [a]\\\n"), "r\"\"\"\n [a]\\\n\"\"\"");
    // In single quotes where it holds three double ones, or ends in one.
    assert_eq!(print("a\"\"\"b"), "r'''a\"\"\"b'''");
    assert_eq!(print("a\""), "r'''a\"'''");
    // A `\` escapes the quote after it, which ends nothing.
    assert!(holds("a\\\"\"\"b", '"'));
    // What neither holds no file can write.
    for unquotable in ["a\\", "\"\"\"'''", "a\"\"\"b'"] {
        assert!(!quotable(unquotable), "{unquotable}");
    }
    assert!(quotable("a\"\"\"b"));
}
