// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for the textproto lexer and parser (`textproto.rs`).

use super::*;

#[test]
fn parses_string_escapes_and_concatenation() {
    let text = r#"
target: "a" 'b' # comment
  "c"
known_violation {
  check: "drc"
  why: "\a\b\f\n\r\t\v\\\?\'\" \0 \7 \77 \303\251 \x41 \x9 \xc3\xa9 \u00e9 \uD83D\uDE00 \U0001F600"
  item { name: "M1.1" }
}
"#;
    let parsed = parse_exceptions(text).expect("valid escapes parse");
    assert_eq!(parsed.targets.len(), 1);
    assert_eq!(parsed.targets[0].value, "abc");
    assert_eq!(parsed.targets[0].line, 2);

    let why = &parsed.known_violations[0]
        .why
        .as_ref()
        .expect("why present")
        .value;
    let expected = "\x07\x08\x0c\n\r\t\x0b\\?'\" \0 \x07 \x3f \u{00e9} A \x09 \u{00e9} \u{00e9} \u{1f600} \u{1f600}";
    assert_eq!(why, expected);
}

#[test]
fn parses_split_utf8_bytes_across_adjacent_literals() {
    let text = "target: \"\\303\" \"\\251\"\n";
    let parsed = parse_exceptions(text).expect("split UTF-8 bytes concatenate before validation");
    assert_eq!(parsed.targets[0].value, "é");
}

#[test]
fn rejects_bad_string_escapes_and_invalid_utf8() {
    let cases = [
        ("target: \"line1\nline2\"\n", 1, "newline"),
        ("target: \"unterminated", 1, "unterminated"),
        ("target: \"\\z\"\n", 1, "invalid escape"),
        ("target: \"\\400\"\n", 1, "octal"),
        ("target: \"\\x\"\n", 1, "hex"),
        ("target: \"\\xZZ\"\n", 1, "hex"),
        ("target: \"\\u123\"\n", 1, "Unicode"),
        ("target: \"\\uD83D\"\n", 1, "high surrogate"),
        ("target: \"\\uD83D\\u0041\"\n", 1, "low surrogate"),
        ("target: \"\\uDE00\"\n", 1, "low surrogate"),
        ("target: \"\\U00110000\"\n", 1, "Unicode"),
        ("target: \"\\U0000D800\"\n", 1, "Unicode"),
        ("target: \"\\xff\"\n", 1, "UTF-8"),
    ];
    for (src, expected_line, expected_substr) in cases {
        let err = parse_exceptions(src).expect_err(&format!("expected error for {src:?}"));
        assert_eq!(err.line, expected_line, "src={src:?}, err={err}");
        assert!(
            err.message.contains(expected_substr),
            "src={src:?}, err={err}, expected {expected_substr:?}"
        );
    }
}

#[test]
fn parses_message_delimiters_separators_and_lists() {
    let text = r#"
target: [];
target: ["a", "b"],
known_violation: <
  check: "electromigration";
  pdk: ["p1"],
  why: "ok",
  item: [
    { name: "vdd: m1", at_most: 1.5f; },
    < name: "vss: m1"; at_most: .5e1F >
  ];
>
guideline_decline {
  guideline: "G1"
  why: "ok"
  output: [
    { name: "G1_a" count: 0x10 },
    { name: "G1_b" count: 010 },
    { name: "G1_c" count: -2147483648 },
    { name: "G1_d" count: 2147483647 }
  ]
}
"#;
    let parsed = parse_exceptions(text).expect("valid shorthand parses");
    assert_eq!(parsed.targets.len(), 2);
    let items = &parsed.known_violations[0].items;
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].at_most.as_ref().unwrap().value, 1.5);
    assert_eq!(
        items[0].at_most.as_ref().unwrap().raw.as_deref(),
        Some("1.5f")
    );
    assert_eq!(items[1].at_most.as_ref().unwrap().value, 5.0);
    assert_eq!(
        items[1].at_most.as_ref().unwrap().raw.as_deref(),
        Some(".5e1F")
    );

    let outputs = &parsed.guideline_declines[0].outputs;
    assert_eq!(outputs[0].count.as_ref().unwrap().value, 16);
    assert_eq!(outputs[1].count.as_ref().unwrap().value, 8);
    assert_eq!(outputs[2].count.as_ref().unwrap().value, i32::MIN);
    assert_eq!(outputs[3].count.as_ref().unwrap().value, i32::MAX);
}

#[test]
fn parses_special_doubles_with_sign_and_whitespace() {
    let text = r#"
target: "t"
known_violation {
  check: "electromigration"
  why: "w"
  item { name: "a: m1" at_most: - inf }
  item { name: "b: m1" at_most: Infinity }
  item { name: "c: m1" at_most: NaN }
  item { name: "d: m1" at_most: 2. }
  item { name: "e: m1" at_most: .25 }
}
"#;
    let parsed = parse_exceptions(text).expect("special doubles parse");
    let items = &parsed.known_violations[0].items;
    assert!(items[0].at_most.as_ref().unwrap().value.is_infinite());
    assert!(items[0].at_most.as_ref().unwrap().value.is_sign_negative());
    assert_eq!(
        items[0].at_most.as_ref().unwrap().raw.as_deref(),
        Some("- inf")
    );
    assert!(items[1].at_most.as_ref().unwrap().value.is_infinite());
    assert!(items[1].at_most.as_ref().unwrap().value.is_sign_positive());
    assert!(items[2].at_most.as_ref().unwrap().value.is_nan());
    assert_eq!(items[3].at_most.as_ref().unwrap().value, 2.0);
    assert_eq!(items[4].at_most.as_ref().unwrap().value, 0.25);
}

#[test]
fn rejects_int32_overflow_and_bad_numbers() {
    let bad_counts = [
        ("2147483648", "32-bit signed range"),
        ("-2147483649", "32-bit signed range"),
        ("08", "invalid integer"),
        ("1.0", "invalid integer"),
        ("1e2", "invalid integer"),
        ("0x", "invalid integer"),
    ];
    for (val, expected) in bad_counts {
        let text = format!(
            "target: \"t\"\nguideline_decline {{\n  guideline: \"G1\"\n  why: \"w\"\n  output {{ name: \"G1_a\" count: {val} }}\n}}\n"
        );
        let err = parse_exceptions(&text).expect_err(&format!("expected error for count {val}"));
        assert_eq!(err.line, 5, "val={val}, err={err}");
        assert!(err.message.contains(expected), "val={val}, err={err}");
    }

    let bad_doubles = ["1.2.3", "1e", "0x10", "bogus"];
    for val in bad_doubles {
        let text = format!(
            "target: \"t\"\nknown_violation {{\n  check: \"electromigration\"\n  why: \"w\"\n  item {{ name: \"vdd: m1\" at_most: {val} }}\n}}\n"
        );
        let err = parse_exceptions(&text).expect_err(&format!("expected error for at_most {val}"));
        assert_eq!(err.line, 5, "val={val}, err={err}");
    }
}

#[test]
fn rejects_structural_and_duplicate_and_oneof_errors_at_exact_line() {
    // Mismatched delimiters
    let err = parse_exceptions("target: \"t\"\nknown_violation {\n  check: \"drc\"\n>\n")
        .expect_err("mismatched delimiter");
    assert_eq!(err.line, 4);

    // Trailing comma in list
    let err = parse_exceptions("target: [\"a\",]\n").expect_err("trailing comma in list");
    assert_eq!(err.line, 1);

    // Missing colon on scalar
    let err = parse_exceptions("target \"t\"\n").expect_err("missing colon");
    assert_eq!(err.line, 1);

    // Duplicate singular fields
    let err =
        parse_exceptions("target: \"t\"\nknown_violation {\n  check: \"a\"\n  check: \"b\"\n}\n")
            .expect_err("duplicate check");
    assert_eq!(err.line, 4);
    assert!(err.message.contains("check"));

    let err = parse_exceptions(
        "target: \"t\"\nguideline_decline {\n  guideline: \"G1\"\n  check: \"a\"\n}\n",
    )
    .expect_err("oneof reverse order");
    assert_eq!(err.line, 4);
    assert!(err.message.contains("subject"));

    // Duplicate item.name and item.at_most
    let err = parse_exceptions(
        "target: \"t\"\nknown_violation {\n  check: \"drc\"\n  why: \"w\"\n  item {\n    name: \"a\"\n    name: \"b\"\n  }\n}\n",
    )
    .expect_err("duplicate item name");
    assert_eq!(err.line, 7);
    assert!(err.message.contains("name"));

    let err = parse_exceptions(
        "target: \"t\"\nknown_violation {\n  check: \"electromigration\"\n  why: \"w\"\n  item {\n    name: \"vdd: m1\"\n    at_most: 1.2\n    at_most: 1.5\n  }\n}\n",
    )
    .expect_err("duplicate item at_most");
    assert_eq!(err.line, 8);
    assert!(err.message.contains("at_most"));

    // Duplicate unchecked.check and unchecked.why
    let err = parse_exceptions(
        "target: \"t\"\nunchecked {\n  check: \"drops\"\n  check: \"voltages\"\n  why: \"w\"\n}\n",
    )
    .expect_err("duplicate unchecked check");
    assert_eq!(err.line, 4);

    // Unknown field at top-level, entry, item, output, unchecked
    let err = parse_exceptions("bogus: \"x\"\n").expect_err("unknown top field");
    assert_eq!(err.line, 1);
    assert!(err.message.contains("bogus"));

    let err = parse_exceptions("target: \"t\"\nunchecked {\n  pdk: \"a\"\n}\n")
        .expect_err("pdk on unchecked");
    assert_eq!(err.line, 3);
    assert!(err.message.contains("pdk"));
}

#[test]
fn rejects_leading_zero_floats_and_preserves_raw_sign_span() {
    for bad in [
        "012", "004", "08", "012f", "012.5", "012e0", "00.5", "1_000",
    ] {
        let text = format!(
            "target: \"t\"\nknown_violation {{\n  check: \"electromigration\"\n  why: \"w\"\n  item {{ name: \"vdd: m1\" at_most: {bad} }}\n}}\n"
        );
        let err = parse_exceptions(&text).expect_err(&format!("expected error for at_most {bad}"));
        assert_eq!(err.line, 5, "bad={bad}, err={err}");
    }

    // Valid single-zero floats and unary-plus compatibility extension parse cleanly.
    for (lit, expected) in [
        ("0", 0.0),
        ("0.5", 0.5),
        ("0e1", 0.0),
        ("0.0", 0.0),
        ("+2.5", 2.5),
    ] {
        let text = format!(
            "target: \"t\"\nknown_violation {{\n  check: \"electromigration\"\n  why: \"w\"\n  item {{ name: \"vdd: m1\" at_most: {lit} }}\n}}\n"
        );
        let parsed = parse_exceptions(&text).unwrap_or_else(|e| panic!("lit={lit}: {e}"));
        let at_most = parsed.known_violations[0].items[0]
            .at_most
            .as_ref()
            .unwrap();
        assert_eq!(at_most.value, expected);
        assert_eq!(at_most.raw.as_deref(), Some(lit));
    }

    // Python-only octal `0o77` and underscore `1_000` rejected on int32 too.
    for bad in ["0o77", "1_000"] {
        let text = format!(
            "target: \"t\"\nguideline_decline {{\n  guideline: \"G1\"\n  why: \"w\"\n  output {{ name: \"G1_a\" count: {bad} }}\n}}\n"
        );
        let err = parse_exceptions(&text).expect_err(&format!("expected error for count {bad}"));
        assert_eq!(err.line, 5, "bad={bad}, err={err}");
    }

    // Sign separated from number by whitespace or a comment keeps the exact raw
    // source slice rather than synthesizing "+4".
    let text = "target: \"t\"\nguideline_decline {\n  check: \"redundant_cuts\"\n  why: \"w\"\n  item { name: \"vdd: via1\" at_most: + # comment\n    4 }\n}\n";
    let parsed = parse_exceptions(text).expect("parses as double with raw span");
    let at_most = parsed.guideline_declines[0].items[0]
        .at_most
        .as_ref()
        .unwrap();
    assert_eq!(at_most.value, 4.0);
    assert_eq!(at_most.raw.as_deref(), Some("+ # comment\n    4"));
}

#[test]
fn handles_cr_only_line_endings_for_comments_and_line_numbers() {
    // A `#` comment in a CR-only file must end at `\r` so subsequent lines are
    // parsed and receive accurate 1-based line numbers.
    let text = "# header comment\rtarget: \"t\"\r# second comment\runchecked {\r  check: \"drops\"\r  why: \"w\"\r}\r";
    let parsed = parse_exceptions(text).expect("CR-only file parses");
    assert_eq!(parsed.targets.len(), 1);
    assert_eq!(parsed.targets[0].line, 2);
    assert_eq!(parsed.unchecked.len(), 1);
    assert_eq!(parsed.unchecked[0].line, 4);
    assert_eq!(parsed.unchecked[0].check.as_ref().unwrap().line, 5);
    assert_eq!(parsed.unchecked[0].why.as_ref().unwrap().line, 6);

    // Mixed CRLF and CR line breaks must not double-count `\r\n`.
    let mixed = "target: \"t\"\r\n# c\runchecked {\r\n  check: \"drops\"\r\n  why: \"w\"\r\n}\r\n";
    let parsed_mixed = parse_exceptions(mixed).expect("mixed CRLF/CR parses");
    assert_eq!(parsed_mixed.targets[0].line, 1);
    assert_eq!(parsed_mixed.unchecked[0].line, 3);
    assert_eq!(parsed_mixed.unchecked[0].check.as_ref().unwrap().line, 4);
}

#[test]
fn decodes_protobuf_spec_and_compatibility_escapes_consistently() {
    // Standard `\?` plus documented compatibility extensions `\XHH` and UTF-16
    // surrogate pairs.
    let text =
        "target: \"t\"\nunchecked {\n  check: \"drops\"\n  why: \"\\? \\X41 \\uD83D\\uDE00\"\n}\n";
    let parsed = parse_exceptions(text).expect("spec and compatibility escapes parse");
    assert_eq!(parsed.unchecked[0].why.as_ref().unwrap().value, "? A 😀");
}

#[test]
fn parses_transient_figure_entries_and_rejects_bad_fields() {
    let text = r#"
target: "t"
transient_figure {
  pdk: "gf180mcuD"
  pdk: "sky130A"
  target: "t"
  device_class: "core"
  peak: 1.05
  duty: 0.05
  why: "brief switching excursion"
}
"#;
    let parsed = parse_exceptions(text).expect("transient_figure parses");
    assert_eq!(parsed.transient_figures.len(), 1);
    let tf = &parsed.transient_figures[0];
    assert_eq!(tf.line, 3);
    assert_eq!(tf.pdks.len(), 2);
    assert_eq!(tf.targets.len(), 1);
    assert_eq!(tf.device_class.as_ref().unwrap().value, "core");
    assert_eq!(tf.peak.as_ref().unwrap().value, 1.05);
    assert_eq!(tf.duty.as_ref().unwrap().value, 0.05);
    assert_eq!(tf.why.as_ref().unwrap().value, "brief switching excursion");

    for (case, bad) in [
        (
            "unknown field",
            "target: \"t\"\ntransient_figure { at_most: 1.1 }\n",
        ),
        (
            "duplicate device_class",
            "target: \"t\"\ntransient_figure { device_class: \"a\" device_class: \"b\" }\n",
        ),
        (
            "duplicate peak",
            "target: \"t\"\ntransient_figure { peak: 1.1 peak: 1.2 }\n",
        ),
        (
            "duplicate duty",
            "target: \"t\"\ntransient_figure { duty: 0.05 duty: 0.1 }\n",
        ),
        (
            "duplicate why",
            "target: \"t\"\ntransient_figure { why: \"a\" why: \"b\" }\n",
        ),
    ] {
        assert!(
            parse_exceptions(bad).is_err(),
            "expected parse error for {case}"
        );
    }
}

#[test]
fn parses_estimate_entries_and_rejects_bad_fields() {
    let text = r#"
target: "t"
estimate_decline {
  pdk: "gf180mcuD"
  target: "t"
  estimate: "estimated_resistor_mismatch"
  why: "a decline"
}
estimate_override {
  pdk: "sky130A"
  estimate: "estimated_gate_body_voltage"
  figure {
    name: "core: pmos"
    value: 2.45
  }
  figure < name: "core: nmos" value: 1.9 >
  why: "an override"
}
estimate_override { estimate: "estimated_tap_contacts" value: 5 why: "one figure" }
"#;
    let parsed = parse_exceptions(text).expect("estimate entries parse");
    assert_eq!(parsed.estimate_declines.len(), 1);
    let decline = &parsed.estimate_declines[0];
    assert_eq!(decline.line, 3);
    assert_eq!(decline.pdks.len(), 1);
    assert_eq!(decline.targets.len(), 1);
    assert_eq!(
        decline.estimate.as_ref().unwrap().value,
        "estimated_resistor_mismatch"
    );
    assert_eq!(decline.why.as_ref().unwrap().line, 7);
    assert_eq!(parsed.estimate_overrides.len(), 2);
    let figures = &parsed.estimate_overrides[0];
    assert_eq!(figures.line, 9);
    assert!(figures.value.is_none());
    assert_eq!(figures.figures.len(), 2);
    assert_eq!(figures.figures[0].line, 12);
    assert_eq!(
        figures.figures[0].name.as_ref().unwrap().value,
        "core: pmos"
    );
    assert_eq!(figures.figures[0].value.as_ref().unwrap().value, 2.45);
    assert_eq!(
        figures.figures[1].name.as_ref().unwrap().value,
        "core: nmos"
    );
    let one = &parsed.estimate_overrides[1];
    assert_eq!(one.value.as_ref().unwrap().value, 5.0);
    assert!(one.figures.is_empty());

    for (case, bad) in [
        (
            "unknown field of a decline",
            "target: \"t\"\nestimate_decline { value: 1 }\n",
        ),
        (
            "duplicate estimate",
            "target: \"t\"\nestimate_decline { estimate: \"a\" estimate: \"b\" }\n",
        ),
        (
            "duplicate why",
            "target: \"t\"\nestimate_override { why: \"a\" why: \"b\" }\n",
        ),
        (
            "duplicate value",
            "target: \"t\"\nestimate_override { value: 1 value: 2 }\n",
        ),
        (
            "unknown field of a figure",
            "target: \"t\"\nestimate_override { figure { why: \"a\" } }\n",
        ),
        (
            "duplicate name of a figure",
            "target: \"t\"\nestimate_override { figure { name: \"a\" name: \"b\" } }\n",
        ),
        (
            "a string value",
            "target: \"t\"\nestimate_override { value: \"2.5\" }\n",
        ),
    ] {
        assert!(
            parse_exceptions(bad).is_err(),
            "expected parse error for {case}"
        );
    }
}
