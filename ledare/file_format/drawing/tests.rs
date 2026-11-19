//! The tests of a drawing in a file, apart from any format: how its string
//! reads, where the parser's places stand in the file, its bound, and how it
//! prints. How a bench's fixture reads, checks and prints its drawing, with
//! its elements, is its format's tests' (ledare/spec/format/tests.rs and
//! print_tests.rs).

use schematic_parser::PinNames;

use crate::{At, Drawing, MOST_CELLS, Refusal, holds, lines, print, quotable, read};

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
