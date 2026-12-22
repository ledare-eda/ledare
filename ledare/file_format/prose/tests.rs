// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The tests of the rule itself, which both formats' readers and printers
//! apply: how a block's text reads, which strings are wrap-safe, and how a
//! block is laid out, each held to a literal read-back of the block's text.
//! How each format reads a block where it stands, and refuses one, is its
//! own tests' (ledare/spec/format/prose_tests.rs, and Stick's in
//! ledare/layout/stick/frontend/print_tests.rs).

use crate::{Lines, read, untidy, wrap_safe};

/// The lines of benches, specs and stick diagrams.
const LINES: Lines = Lines {
    width: 100,
    step: "    ",
};

/// The text between the quotes of a block, `lines` joined as a file joins
/// them: after its first triple quote and before its last.
fn between(lines: &[String]) -> String {
    let text = lines.join("\n");
    let quotes = if text.contains("\"\"\"") {
        "\"\"\""
    } else {
        "'''"
    };
    let start = text.find(quotes).expect("an opening") + 3;
    let end = text.rfind(quotes).expect("a closing");
    text[start..end].to_string()
}

/// What the block that [`Lines::block`] writes of `value` reads as, at
/// `indent`.
fn read_back(value: &str, indent: &str) -> String {
    read(&between(&LINES.block(value, indent, "why = ", ",")))
}

#[test]
fn a_block_reads_as_its_words() {
    let long = "w".repeat(150);
    let cases: &[(&str, &str)] = &[
        (
            "\n                The text\n                goes on.\n            ",
            "The text goes on.",
        ),
        ("The text\n  goes on.", "The text goes on."),
        ("\nThe text goes on.", "The text goes on."),
        (
            "\n The   text \t\n\t\t goes\ton.   \n          ",
            "The text goes on.",
        ),
        (
            "\n\n   \n  One.\n\n\n \t \n\n  Two\n  three.\n\n",
            "One.\n\nTwo three.",
        ),
        (&format!("\n    a {long} b\n"), &format!("a {long} b")),
        ("\n    é 😀 ✓ Ω\n    μV\u{a0}rms\n", "é 😀 ✓ Ω μV\u{a0}rms"),
        (
            "\n\u{3000}indented by U+3000\n  a\u{2028}b \u{c} c\n",
            "\u{3000}indented by U+3000 a\u{2028}b \u{c} c",
        ),
        ("\r\n  One\r\n  line.\r\n\r\n  Two.\r", "One line.\n\nTwo."),
        ("  \n\t\n", ""),
    ];
    for (written, value) in cases {
        assert_eq!(&read(written), value, "{written:?}");
    }
}

/// Strings that no block writes exactly, each of a kind, and whether its
/// block reads back as another string (`true`), or keeps it but for a
/// character that a `"..."` string shows, a space that isn't ASCII's or a
/// control character (`false`).
fn unsafe_kinds(head: &str, tail: &str) -> Vec<(&'static str, String, bool)> {
    let words = format!("{head} {tail}");
    vec![
        ("leading space", format!(" {words}"), true),
        ("trailing space", format!("{words} "), true),
        ("trailing paragraph break", format!("{words}\n\n"), true),
        ("two spaces", format!("{head}  {tail}"), true),
        ("a tab", format!("{head}\t{tail}"), true),
        ("one line break", format!("{head}\n{tail}"), true),
        ("a carriage return", format!("{head}\r{tail}"), true),
        ("three line breaks", format!("{head}\n\n\n{tail}"), true),
        ("no-break space", format!("{head}\u{a0}{tail}"), false),
        ("line separator", format!("{head}\u{2028}{tail}"), false),
        ("a control character", format!("{head}\u{1}{tail}"), false),
    ]
}

#[test]
fn a_wrap_safe_string_reads_back_from_its_block_at_every_indent() {
    let long = "word ".repeat(60);
    let safe = [
        "One.",
        "The text goes on.",
        long.trim_end(),
        "One.\n\nTwo.\n\nThree, and four.",
        "é 😀 ✓ Ω μV ''' \"q\" x\"\"y (a) [b] {c} # it's",
        "\"Quoted.\"",
        &"w".repeat(150),
    ];
    for indent in ["", "    ", "            ", &" ".repeat(40)] {
        for value in safe {
            assert!(wrap_safe(value), "{value:?}");
            assert_eq!(read_back(value, indent), value, "{value:?} at {indent:?}");
        }
        for (kind, value, lost) in unsafe_kinds("The text", "goes on.") {
            assert!(!wrap_safe(&value), "{kind}");
            if lost {
                assert_ne!(read_back(&value, indent), value, "{kind}: lost");
            } else {
                assert_eq!(read_back(&value, indent), value, "{kind}: kept");
            }
        }
    }
    // What a block refuses or can't hold.
    for value in ["a \\ b", "a\\nb", "a \"\"\" b", "", " ", "\n\n"] {
        assert!(!wrap_safe(value), "{value:?}");
    }
}

#[test]
fn a_block_is_wrapped_greedily_at_its_width() {
    // At 12 columns its text stands at 16, so 84 characters to a line.
    let (a, b) = ("a".repeat(41), "b".repeat(42));
    let value = format!("{a} {b} c");
    assert_eq!(
        LINES.block(&value, "            ", "why = ", ","),
        [
            "            why = \"\"\"".to_string(),
            format!("                {a} {b}"),
            "                c".to_string(),
            "            \"\"\",".to_string(),
        ]
    );
    let b = "b".repeat(43);
    let value = format!("{a} {b} c");
    assert_eq!(
        LINES.block(&value, "            ", "why = ", ",")[1..3],
        [
            format!("                {a}"),
            format!("                {b} c")
        ]
    );
    // A word longer than a line alone on its line, and paragraphs apart by
    // a blank line.
    let long = "w".repeat(120);
    assert_eq!(
        LINES.block(&format!("a {long} b\n\nTwo."), "", "why = ", ","),
        [
            "why = \"\"\"".to_string(),
            "    a".to_string(),
            format!("    {long}"),
            "    b".to_string(),
            String::new(),
            "    Two.".to_string(),
            "\"\"\",".to_string(),
        ]
    );
    // Another width and step.
    let narrow = Lines {
        width: 20,
        step: "  ",
    };
    assert_eq!(
        narrow.block("one two three four five", "  ", "d = ", ""),
        [
            "  d = \"\"\"",
            "    one two three",
            "    four five",
            "  \"\"\""
        ]
    );
}

#[test]
fn an_untidy_block_reads_as_its_value() {
    let long = "word ".repeat(60);
    for value in [
        "One.",
        long.trim_end(),
        "One.\n\nTwo.\n\nThree, and four.",
        "\"Quoted.\"",
        "'Quoted.'",
    ] {
        for indent in ["", "        "] {
            let lines = untidy(value, indent, "why = ", ",");
            assert_eq!(read(&between(&lines)), value, "{lines:?}");
        }
    }
}
