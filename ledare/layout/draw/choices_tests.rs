// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// An origin of `text` at `written`, its first occurrence.
fn origin(text: &str, written: &str) -> Origin {
    let start = text.find(written).expect("written in text") as u32;
    Origin {
        start,
        end: start + written.len() as u32,
        ..Default::default()
    }
}

#[test]
fn a_call_is_written_on_one_line_as_diagram_choices_py_writes_it() {
    assert_eq!(
        one_line("contacts(\n    m1,\n    \"d\",\n)"),
        "contacts(m1, \"d\")"
    );
    assert_eq!(one_line("via( [a,  b ] )"), "via([a, b])");
    assert_eq!(one_line("gate(m1,\t\"g\")"), "gate(m1, \"g\")");
}

#[test]
fn a_join_is_written_with_its_cuts_or_not_at_all() {
    let cuts = "cuts = \"two_x\"";
    let text =
        "d_col := column(\"d\")\nhead := contacts(m1, \"d\")\ngate(m1, \"g\", cuts = \"one\")\n";
    // A column's label, in a via of its own.
    assert_eq!(
        join(text.as_bytes(), Some(&origin(text, "d_col")), cuts).expect("decodes"),
        "via(d_col, cuts = \"two_x\")"
    );
    // A labelled call, the keyword after its arguments.
    assert_eq!(
        join(
            text.as_bytes(),
            Some(&origin(text, "head := contacts(m1, \"d\")")),
            cuts
        )
        .expect("decodes"),
        "head := contacts(m1, \"d\", cuts = \"two_x\")"
    );
    // A call that writes its cuts already, and no origin.
    assert_eq!(
        join(
            text.as_bytes(),
            Some(&origin(text, "gate(m1, \"g\", cuts = \"one\")")),
            cuts
        )
        .expect("decodes"),
        ""
    );
    assert_eq!(join(text.as_bytes(), None, cuts), Ok(String::new()));
}

#[test]
fn a_label_is_read_by_pythons_classes_of_characters() {
    // Python's `\w` and `\d`, not Rust's: a numeral that is no decimal
    // digit starts a label, and a combining mark ends a word, so that a
    // `Ⅻ` (Nl, alphanumeric, not ASCII digit, valid XID_Start) and `कि`
    // (Devanagari combining vowel sign, alphanumeric and XID_Continue) both
    // match as labelled joins; `²` is not an identifier; `cuts` written within
    // a word isn't the keyword.
    let cuts = "cuts = \"two_x\"";
    let joined = |written: &str| {
        join(written.as_bytes(), Some(&origin(written, written)), cuts).expect("decodes")
    };
    assert_eq!(joined("Ⅻx := via(a)"), "Ⅻx := via(a, cuts = \"two_x\")");
    assert_eq!(joined("कि := via(a)"), "कि := via(a, cuts = \"two_x\")");
    assert_eq!(joined("²x := via(a)"), "");
    assert_eq!(
        joined("via(a, xcuts = 1)"),
        "via(a, xcuts = 1, cuts = \"two_x\")"
    );
}

#[test]
fn a_place_is_its_line_and_its_column_in_characters() {
    let text = "ab\nçd e".as_bytes();
    // The byte offset of `e`, after `ç`'s two bytes.
    assert_eq!(line_column(text, 7), Ok((2, 4)));
    assert_eq!(line_column(text, 0), Ok((1, 1)));
}

#[test]
fn a_place_within_a_character_is_refused_with_rust_utf8_error() {
    // `Ᲊ`'s three bytes from byte 5, a place after the first: the line's
    // text before it ends the character unfinished, and a join's text that
    // starts within it starts with no character, each refused in Rust's
    // `Utf8Error` wording.
    let text = "x := \u{1c89}\n".as_bytes();
    assert_eq!(
        line_column(text, 6),
        Err(Undecoded(
            "incomplete utf-8 byte sequence from index 5".into()
        ))
    );
    let within = Origin {
        start: 6,
        end: 8,
        ..Default::default()
    };
    assert_eq!(
        join(text, Some(&within), "cuts = \"one\""),
        Err(Undecoded(
            "invalid utf-8 sequence of 1 bytes from index 0".into()
        ))
    );
}

#[test]
fn a_join_uses_unicode_identifiers() {
    // `file_format::is_identifier` uses `unicode_ident`'s Unicode tables, so
    // `Ᲊ` (U+1C89, `XID_Start`) is accepted as an identifier.
    let cuts = "cuts = \"two_x\"";
    let joined = |written: &str| {
        join(written.as_bytes(), Some(&origin(written, written)), cuts).expect("decodes")
    };
    assert_eq!(joined("d_col"), "via(d_col, cuts = \"two_x\")");
    assert_eq!(joined("ström"), "via(ström, cuts = \"two_x\")");
    assert_eq!(joined("\u{1c89}"), "via(\u{1c89}, cuts = \"two_x\")");
    assert_eq!(
        joined("\u{1c89} := via(a)"),
        "\u{1c89} := via(a, cuts = \"two_x\")"
    );
    assert_eq!(joined("2d"), "");
}

#[test]
fn the_choices_are_written_after_their_header() {
    let found = DiagramChoices {
        source: "block.stk".into(),
        ..Default::default()
    };
    assert_eq!(
        text_of(&found),
        "# proto-file: ledare/layout/stick/choices.proto\n\
         # proto-message: ledare.stick.DiagramChoices\n\
         source: \"block.stk\"\n"
    );
}
