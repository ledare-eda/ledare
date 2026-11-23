//! The tests of prose (prose.rs): how the reader reads a `"""` block of a
//! doc or a reason, and refuses one where it holds `\`, is raw, or stands
//! where no prose does; when the printer writes a prose string as a block,
//! and how; and that a block that the printer writes reads back as its
//! string, held to a literal read-back of the text, not to the predicate.

use crate::model::Spec;
use crate::print_tests::{round_trips_bench, round_trips_spec};
use crate::prose::{self, wrap_safe};
use crate::{File, format, print_bench, print_spec, read_bench, read_spec};

/// A spec of `no_activity = reason` and of one test, whose one
/// expectation's doc is `doc`, each written as it is.
fn spec_of(reason: &str, doc: &str) -> String {
    format!(
        "spec(\n    no_activity = {reason},\n    tests = {{\n        \"t\": test(\n            expect = [at_most(q(\"1 V\"), q(\"1 V\"), label = \"x\", doc = {doc})],\n        ),\n    }},\n)\n"
    )
}

/// The reason's and the doc's values of [`spec_of`]'s text.
fn read_of(text: &str) -> (String, String) {
    let spec = read_spec(text).unwrap_or_else(|errors| panic!("{errors:?}\n{text}"));
    (
        spec.no_activity.why.clone(),
        spec.tests[0].expectations[0].doc.clone(),
    )
}

/// The value that `written`, a doc's string as a file writes it, reads as,
/// as a reason's too.
fn value_of(written: &str) -> String {
    let (reason, doc) = read_of(&spec_of(written, written));
    assert_eq!(reason, doc, "a reason reads as a doc does: {written:?}");
    doc
}

/// The diagnostics of reading `text`, a spec, each `line:column: message`.
fn refusals(text: &str) -> Vec<String> {
    read_spec(text)
        .expect_err("refused")
        .into_iter()
        .map(|d| {
            let at = d.at.expect("a place");
            format!("{}:{}: {}", at.line, at.column, d.message)
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Reading.
// ---------------------------------------------------------------------------

#[test]
fn a_block_reads_as_its_words() {
    let long = "w".repeat(150);
    let cases: &[(&str, &str)] = &[
        // As the printer writes it.
        (
            "\"\"\"\n                The text\n                goes on.\n            \"\"\"",
            "The text goes on.",
        ),
        // Its text on the opening line, and the closing quotes after it.
        ("\"\"\"The text\n  goes on.\"\"\"", "The text goes on."),
        ("\"\"\"The text goes on.\"\"\"", "The text goes on."),
        ("\"\"\"\nThe text goes on.\"\"\"", "The text goes on."),
        // Indented anyhow, by spaces and tabs, with blanks after its lines,
        // and runs of blanks within them.
        (
            "\"\"\"\n The   text \t\n\t\t goes\ton.   \n          \"\"\"",
            "The text goes on.",
        ),
        // Blank lines before and after it, some of blanks, are dropped; one
        // or several between paragraphs part them.
        (
            "\"\"\"\n\n   \n  One.\n\n\n \t \n\n  Two\n  three.\n\n\"\"\"",
            "One.\n\nTwo three.",
        ),
        (
            "\"\"\"One.\n\nTwo.\n\nThree.\"\"\"",
            "One.\n\nTwo.\n\nThree.",
        ),
        // A word longer than a line, as it is.
        (
            &format!("\"\"\"\n    a {long} b\n\"\"\""),
            &format!("a {long} b"),
        ),
        // Unicode as it is; a space that isn't ASCII's is a word's.
        (
            "\"\"\"\n    é 😀 ✓ Ω\n    μV\u{a0}rms\n\"\"\"",
            "é 😀 ✓ Ω μV\u{a0}rms",
        ),
        (
            "\"\"\"\n\u{3000}indented by U+3000\n  a\u{2028}b \u{c} c\n\"\"\"",
            "\u{3000}indented by U+3000 a\u{2028}b \u{c} c",
        ),
        // Quotes, brackets and a `#` are a word's.
        (
            "\"\"\"\"Quoted\" (a [b] {c}) '' # x\"\"y\n\"\"\"",
            "\"Quoted\" (a [b] {c}) '' # x\"\"y",
        ),
        // Lines ended by `\r\n` and by a `\r` alone.
        (
            "\"\"\"\r\n  One\r\n  line.\r\n\r\n  Two.\r\"\"\"",
            "One line.\n\nTwo.",
        ),
        // Python's other triple quotes, and a `u`, read alike.
        ("'''\n    The \"\"\" text.\n'''", "The \"\"\" text."),
        ("u\"\"\"\n    The text.\n\"\"\"", "The text."),
    ];
    for (written, value) in cases {
        assert_eq!(&value_of(written), value, "{written:?}");
    }
    // A `"..."` string is its value, its whitespace exact.
    assert_eq!(value_of("\" a  b\\n\\tc \""), " a  b\n\tc ");
    assert_eq!(value_of("'a\\\\b'"), "a\\b");
}

#[test]
fn a_block_of_blanks_is_blank() {
    let text = spec_of("\"x\"", "\"\"\"\n   \n\t\n\"\"\"");
    assert_eq!(
        refusals(&text),
        [
            "5:70: a blank doc: a doc describes its entry, which a reader of the file, or a GUI that edits it, shows beside it: write it, or leave doc out"
        ]
    );
    let text = spec_of("\"\"\"  \"\"\"", "\"x\"");
    assert_eq!(refusals(&text), ["2:19: no_activity says why: it is empty"]);
}

#[test]
fn a_block_holds_no_escape() {
    // Refused at its `\`, with what to write.
    let text = spec_of("\"x\"", "\"\"\"\n    a \\ b\n\"\"\"");
    assert_eq!(
        refusals(&text),
        [format!("6:7: {}", prose::escaped("a doc"))]
    );
    assert!(prose::escaped("a doc").contains("write a doc as \"...\""));
    // A line's `\` at its end too, which would join it to the next.
    let text = spec_of("\"\"\"\n    a\\\n    b\n\"\"\"", "\"x\"");
    assert_eq!(
        refusals(&text),
        [format!("3:6: {}", prose::escaped("no_activity"))]
    );
    // The `"..."` string of it reads.
    assert_eq!(value_of("\"a \\\\ b\""), "a \\ b");
}

#[test]
fn a_raw_block_is_no_prose() {
    for (reason, doc, refused) in [
        ("\"\"\"x\"\"\"", "r\"\"\"\n    x\n\"\"\"", ("5:70", "a doc")),
        ("R'''x'''", "\"x\"", ("2:19", "no_activity")),
        ("\"x\"", "rb\"\"\"x\"\"\"", ("5:70", "")),
    ] {
        let text = spec_of(reason, doc);
        let found = refusals(&text);
        if refused.1.is_empty() {
            // Bytes are no string at all.
            assert_eq!(found, ["5:70: a doc is a string, as \"...\""]);
            continue;
        }
        assert_eq!(found, [format!("{}: {}", refused.0, prose::raw(refused.1))]);
    }
    assert!(prose::raw("a doc").contains("write \"\"\"...\"\"\""));
}

#[test]
fn a_block_stands_where_prose_does_alone() {
    let not = |what: &str| prose::not_prose(what);
    // A label, as a block and as `'''`.
    let text = spec_of("\"x\"", "\"x\"").replace("label = \"x\"", "label = \"\"\"x\"\"\"");
    assert_eq!(refusals(&text), [format!("5:59: {}", not("a label"))]);
    let text = spec_of("\"x\"", "\"x\"").replace("label = \"x\"", "label = '''x'''");
    assert_eq!(refusals(&text), [format!("5:59: {}", not("a label"))]);
    // A test's name, a corner and a measure's name.
    let text = spec_of("\"x\"", "\"x\"").replace("\"t\": test(", "\"\"\"t\"\"\": test(");
    assert_eq!(refusals(&text), [format!("4:9: {}", not("a name"))]);
    let text = spec_of("\"x\"", "\"x\"").replace(
        "expect = [",
        "conditions = corners(\"\"\"tt\"\"\"),\n            expect = [",
    );
    assert_eq!(refusals(&text), [format!("5:34: {}", not("a corner"))]);
    // A string of an expression: a quantity's, a unit's, a map's key.
    for (expression, column) in [
        ("q(\"\"\"1 V\"\"\")", 33),
        ("to(q(\"1 V\"), '''V''')", 44),
        ("m.currents[\"\"\"VDD\"\"\"]", 42),
    ] {
        let text = spec_of("\"x\"", "\"x\"").replacen("q(\"1 V\")", expression, 1);
        let found = refusals(&text);
        assert_eq!(
            found,
            [format!("5:{column}: {}", not("a string of an expression"))],
            "{expression}"
        );
    }
    // A bench's ground, a fixture's parameter's dimension, an element's
    // name, a net that a measurement binds and a list of them.
    let bench = |ground: &str, dimension: &str, element: &str, net: &str| {
        format!(
            "f = fixture(\n    parameters = [x := parameter({dimension})],\n    drawing = r\"\"\"\n [a]\n\"\"\",\n    ground = {ground},\n    elements = {{{element}: dut()}},\n)\n\nbench(\n    measurements = {{\n        \"m\": t(f, inp = {net}, nets = [{net}]),\n    }},\n)\n"
        )
    };
    let refused = |text: String| -> Vec<String> {
        read_bench(&text)
            .expect_err("refused")
            .into_iter()
            .map(|d| d.message)
            .collect()
    };
    let tidy = bench("\"a\"", "\"V\"", "\"DUT\"", "\"a\"");
    round_trips_bench(&read_bench(&tidy).expect("reads"));
    assert_eq!(
        refused(bench("\"\"\"a\"\"\"", "\"V\"", "\"DUT\"", "\"a\"")),
        [not("ground, a net of the drawing,")]
    );
    assert_eq!(
        refused(bench("\"a\"", "\"\"\"V\"\"\"", "\"DUT\"", "\"a\"")),
        [not("a parameter's dimension")]
    );
    assert_eq!(
        refused(bench("\"a\"", "\"V\"", "'''DUT'''", "\"a\"")),
        [not("a name")]
    );
    assert_eq!(
        refused(bench("\"a\"", "\"V\"", "\"DUT\"", "\"\"\"a\"\"\"")),
        [not("inp"), not("each of nets")]
    );
    // A drawing is no prose, and stands as it is, raw or not.
    let drawn = tidy.replace("r\"\"\"\n [a]\n\"\"\"", "\"\"\"\n [a]  \n\"\"\"");
    let model = read_bench(&drawn).expect("reads");
    assert_eq!(model.fixtures[0].drawing.text, "\n [a]  \n");
}

// ---------------------------------------------------------------------------
// Printing.
// ---------------------------------------------------------------------------

/// A spec whose test's doc and `no_steering` are `value`, read from a tidy
/// text and set, as a GUI sets them.
fn spec_with(value: &str) -> Spec {
    let mut spec = read_spec(&spec_of("\"x\"", "\"x\"")).expect("reads");
    spec.tests[0].doc = value.to_string();
    spec.no_steering.get_or_insert_default().why = value.to_string();
    spec
}

/// That each block of prose in `text` is wrapped greedily: each line within
/// [`crate::WIDTH`] but a word alone, and none that the next line's first
/// word would fit after.
pub(crate) fn greedy(text: &str) {
    let lines: Vec<&str> = text.lines().collect();
    let mut at = 0;
    while at < lines.len() {
        if !lines[at].ends_with(" = \"\"\"") {
            at += 1;
            continue;
        }
        let close = (at + 1..lines.len())
            .find(|&end| lines[end].trim_start() == "\"\"\",")
            .expect("a block closes");
        for index in at + 1..close {
            let line = lines[index];
            let width = line.chars().count();
            assert!(
                width <= crate::WIDTH || !line.trim_start().contains(' '),
                "{line:?} is within the width, or one word"
            );
            let next = lines[index + 1];
            if index + 1 < close && !line.is_empty() && !next.is_empty() {
                let word = next.trim_start().split(' ').next().expect("a word");
                assert!(
                    width + 1 + word.chars().count() > crate::WIDTH,
                    "{line:?} would take {word:?}"
                );
            }
        }
        at = close + 1;
    }
}

/// What `print_spec` writes of [`spec_with`]`(value)`, which round-trips.
fn printed(value: &str) -> String {
    let spec = spec_with(value);
    let text = round_trips_spec(&spec);
    greedy(&text);
    let again = read_spec(&text).expect("reads");
    assert_eq!(again.tests[0].doc, value, "the doc reads back:\n{text}");
    assert_eq!(
        again.no_steering.why, value,
        "the reason reads back:\n{text}"
    );
    text
}

#[test]
fn a_prose_string_that_fits_stays_on_its_line() {
    let text = printed("The text.");
    assert!(
        text.contains("\n    no_steering = \"The text.\",\n"),
        "{text}"
    );
    assert!(
        text.contains("\n            doc = \"The text.\",\n"),
        "{text}"
    );
}

#[test]
fn a_long_prose_string_is_a_block_wrapped_at_its_words() {
    // The OTA's transfer curve's doc, at its indentation in the OTA's bench
    // and at a reason's, each line as many words as fit in 100 columns:
    // the first of the doc's is 99.
    let value = "The output range over which the open-loop gain is at least half its peak, inp swept 200 mV either way of half the supply, so that the output reaches where the gain falls to half at the lowest gains that the OTA is sized for, ota_fast's about 30 dB, in steps of 0.1 mV, 3 to 36 mV of output at 30 to 51 dB.";
    let text = printed(value);
    let expected = r#"spec(
    no_activity = "x",
    no_steering = """
        The output range over which the open-loop gain is at least half its peak, inp swept 200 mV
        either way of half the supply, so that the output reaches where the gain falls to half at
        the lowest gains that the OTA is sized for, ota_fast's about 30 dB, in steps of 0.1 mV, 3 to
        36 mV of output at 30 to 51 dB.
    """,
    tests = {
        "t": test(
            expect = [at_most(q("1 V"), q("1 V"), label = "x", doc = "x")],
            doc = """
                The output range over which the open-loop gain is at least half its peak, inp swept
                200 mV either way of half the supply, so that the output reaches where the gain
                falls to half at the lowest gains that the OTA is sized for, ota_fast's about 30 dB,
                in steps of 0.1 mV, 3 to 36 mV of output at 30 to 51 dB.
            """,
        ),
    },
)
"#;
    assert_eq!(text, expected);
    for line in text.lines() {
        assert!(line.chars().count() <= crate::WIDTH, "{line:?}");
    }
}

#[test]
fn a_short_prose_string_of_paragraphs_is_a_block() {
    let text = printed("One.\n\nTwo, and three.");
    assert!(
        text.contains(
            "\n    no_steering = \"\"\"\n        One.\n\n        Two, and three.\n    \"\"\",\n"
        ),
        "{text}"
    );
    // A call that holds one is broken, as it would fit on its line.
    let mut spec = read_spec(&spec_of("\"x\"", "\"x\"")).expect("reads");
    spec.tests[0].expectations[0].doc = "One.\n\nTwo.".to_string();
    let text = round_trips_spec(&spec);
    assert!(
        text.contains(
            "            expect = [\n                at_most(\n                    q(\"1 V\"),\n                    q(\"1 V\"),\n                    label = \"x\",\n                    doc = \"\"\"\n                        One.\n\n                        Two.\n                    \"\"\",\n                ),\n            ],\n"
        ),
        "{text}"
    );
}

#[test]
fn a_block_is_written_at_the_line_s_width() {
    // `            doc = "...",` is 21 characters and the string's: 79 fit in
    // 100, and 80 don't.
    let words = |length: usize| {
        let mut text = "ab ".repeat(length / 3);
        text.truncate(length);
        text.trim_end().to_string() + &"c".repeat(length - text.trim_end().len())
    };
    for (length, block) in [(79, false), (80, true)] {
        let value = words(length);
        assert_eq!(value.chars().count(), length);
        assert!(wrap_safe(&value), "{value:?}");
        let text = printed(&value);
        let line = format!("            doc = \"{value}\",");
        assert_eq!(text.contains(&format!("\n{line}\n")), !block, "{text}");
        assert_eq!(line.chars().count(), 21 + length);
        assert_eq!(text.contains("doc = \"\"\"\n"), block, "{text}");
    }
    // Within a block, its text at 16 columns, a line of 84 characters
    // ends at the 100th column, and a word more is the next line's.
    let (a, b) = ("a".repeat(41), "b".repeat(42));
    let text = printed(&format!("{a} {b} c"));
    assert!(
        text.contains(&format!(
            "            doc = \"\"\"\n                {a} {b}\n                c\n            \"\"\",\n"
        )),
        "{text}"
    );
    let b = "b".repeat(43);
    let text = printed(&format!("{a} {b} c"));
    assert!(
        text.contains(&format!(
            "            doc = \"\"\"\n                {a}\n                {b} c\n            \"\"\",\n"
        )),
        "{text}"
    );
    // A word longer than the line stands on a line of its own.
    let long = "w".repeat(120);
    let text = printed(&format!("a {long} b"));
    assert!(
        text.contains(&format!(
            "            doc = \"\"\"\n                a\n                {long}\n                b\n            \"\"\",\n"
        )),
        "{text}"
    );
    // So does one alone, whose `"..."` doesn't fit either.
    let text = printed(&long);
    assert!(
        text.contains(&format!(
            "            doc = \"\"\"\n                {long}\n            \"\"\",\n"
        )),
        "{text}"
    );
}

/// Strings that no block writes exactly, each of a kind, and whether its
/// block would read back as another string or be refused (`true`), or
/// would keep it but for a character that a `"..."` string shows, a space
/// that isn't ASCII's or a control character (`false`).
fn unsafe_kinds(words: &str) -> Vec<(&'static str, String, bool)> {
    let (head, tail) = words.split_at(words.find(' ').expect("two words"));
    let tail = &tail[1..];
    vec![
        ("leading space", format!(" {words}"), true),
        ("trailing space", format!("{words} "), true),
        ("leading line break", format!("\n{words}"), true),
        ("trailing paragraph break", format!("{words}\n\n"), true),
        ("two spaces", format!("{head}  {tail}"), true),
        ("a tab", format!("{head}\t{tail}"), true),
        ("a tab in a word", format!("{head}x\ty {tail}"), true),
        ("one line break", format!("{head}\n{tail}"), true),
        ("a carriage return", format!("{head}\r{tail}"), true),
        ("three line breaks", format!("{head}\n\n\n{tail}"), true),
        ("four line breaks", format!("{head}\n\n\n\n{tail}"), true),
        (
            "a blank line of a space",
            format!("{head}\n \n{tail}"),
            true,
        ),
        ("a backslash", format!("{head} \\ {tail}"), true),
        ("an escape", format!("{head}\\n{tail}"), true),
        ("three quotes", format!("{head} \"\"\" {tail}"), true),
        ("no-break space", format!("{head}\u{a0}{tail}"), false),
        ("ideographic space", format!("{head}\u{3000}{tail}"), false),
        ("line separator", format!("{head}\u{2028}{tail}"), false),
        ("form feed", format!("{head}\u{c}{tail}"), false),
        ("next line", format!("{head}\u{85}{tail}"), false),
        ("a control character", format!("{head}\u{1}{tail}"), false),
        ("delete", format!("{head}\u{7f}{tail}"), false),
    ]
}

#[test]
fn a_string_that_no_block_writes_exactly_stays_on_one_line_however_long() {
    for words in ["The text goes on.".to_string(), "word ".repeat(60)] {
        let words = words.trim_end();
        assert!(wrap_safe(words));
        for (kind, value, _) in unsafe_kinds(words) {
            assert!(!wrap_safe(&value), "{kind}");
            let text = printed(&value);
            let quoted = crate::print::quote(&value);
            assert!(
                text.contains(&format!("\n            doc = {quoted},\n"))
                    && text.contains(&format!("\n    no_steering = {quoted},\n")),
                "{kind} stays a \"...\" string:\n{text}"
            );
            assert!(!text.contains("\"\"\"\n"), "{kind}:\n{text}");
        }
    }
}

#[test]
fn a_model_s_prose_is_refused_for_no_whitespace() {
    // A GUI's doc and reason of stray whitespace: the structure takes them,
    // and the printer writes them as they are.
    for (kind, value, _) in unsafe_kinds("Its doc, untidy.") {
        let spec = spec_with(&value);
        assert_eq!(crate::structure::spec(&spec), Vec::new(), "{kind}");
        printed(&value);
    }
}

/// Reads `value` back from the block that [`prose::block`] writes of it,
/// as a spec's doc and its reason, through the reader's text: the value
/// that both read as, or none where the text is refused.
fn read_back(value: &str) -> Option<String> {
    let indent = "            ";
    let doc = prose::block(value, indent, "doc = ", ",").join("\n");
    let reason = prose::block(value, "    ", "no_activity = ", ",").join("\n");
    let text = format!(
        "spec(\n{reason}\n    tests = {{\n        \"t\": test(\n            expect = [at_most(q(\"1 V\"), q(\"1 V\"), label = \"x\")],\n{doc}\n        ),\n    }},\n)\n"
    );
    let spec = read_spec(&text).ok()?;
    assert_eq!(spec.no_activity.why, spec.tests[0].doc, "{text}");
    Some(spec.tests[0].doc.clone())
}

#[test]
fn a_wrap_safe_string_reads_back_from_its_block() {
    // Of each kind: what is wrap-safe reads back from its block exactly,
    // and what isn't doesn't, or keeps a character that a `"..."` string
    // shows and a block would hold unseen.
    let long = "word ".repeat(60);
    let safe = [
        "One.",
        "The text goes on.",
        long.trim_end(),
        "One.\n\nTwo.\n\nThree, and four.",
        "é 😀 ✓ Ω μV ''' \"q\" x\"\"y (a) [b] {c} # it's",
        "\"Quoted.\"",
        "'Quoted.'",
        &"w".repeat(150),
    ];
    for value in safe {
        assert!(wrap_safe(value), "{value:?}");
        assert_eq!(read_back(value).as_deref(), Some(value), "{value:?}");
    }
    for words in ["The text goes on.", long.trim_end()] {
        for (kind, value, lost) in unsafe_kinds(words) {
            assert!(!wrap_safe(&value), "{kind}");
            let back = read_back(&value);
            if lost {
                assert_ne!(back.as_deref(), Some(value.as_str()), "{kind}: lost");
            } else {
                assert_eq!(back.as_deref(), Some(value.as_str()), "{kind}: kept");
            }
        }
    }
    // Nothing that is blank.
    for blank in ["", " ", "\n\n"] {
        assert!(!wrap_safe(blank), "{blank:?}");
    }
}

#[test]
fn every_prose_string_of_a_bench_is_printed_alike() {
    let long = "The buffer's doc, which is longer than its line, so that the printer writes it as a block.";
    let text = |doc: &str| {
        format!(
            "f = fixture(\n    drawing = r\"\"\"\n [a]\n\"\"\",\n    ground = \"a\",\n    elements = {{\"DUT\": dut(doc = {doc})}},\n    doc = {doc},\n)\n\nbench(\n    measurements = {{\n        \"m\": t(f, inp = \"a\", doc = {doc}),\n    }},\n)\n"
        )
    };
    let model = read_bench(&text(&format!("\"{long}\""))).expect("reads");
    let printed = round_trips_bench(&model);
    let expected = r#"f = fixture(
    drawing = r"""
 [a]
""",
    ground = "a",
    elements = {
        "DUT": dut(
            doc = """
                The buffer's doc, which is longer than its line, so that the printer writes it as a
                block.
            """,
        ),
    },
    doc = """
        The buffer's doc, which is longer than its line, so that the printer writes it as a block.
    """,
)

bench(
    measurements = {
        "m": t(
            f,
            inp = "a",
            doc = """
                The buffer's doc, which is longer than its line, so that the printer writes it as a
                block.
            """,
        ),
    },
)
"#;
    assert_eq!(printed, expected);
    assert_eq!(print_bench(&read_bench(expected).expect("reads")), expected);
}

// ---------------------------------------------------------------------------
// Formatting what a hand wrote.
// ---------------------------------------------------------------------------

#[test]
fn a_hand_written_block_formats_as_its_canonical_text() {
    let untidy = &r#"spec(no_activity="""biased at DC:
    an amplifier whose supply current
       is its bias.""", no_steering = '''

TABA follower:   its inputs are balanced but while it slews, both ways in turn, which on average puts its balanced current through each side.


  And no use states how often it slews.
          ''',
    tests={"t":test(expect=[at_most(q("1 V"),q("1 V"),label="x",doc="""One line.""")],
        doc = u"""
The text,   untidy.   """)})
"#
    .replace("TAB", "\t");
    let canonical = r#"spec(
    no_activity = "biased at DC: an amplifier whose supply current is its bias.",
    no_steering = """
        A follower: its inputs are balanced but while it slews, both ways in turn, which on average
        puts its balanced current through each side.

        And no use states how often it slews.
    """,
    tests = {
        "t": test(
            expect = [at_most(q("1 V"), q("1 V"), label = "x", doc = "One line.")],
            doc = "The text, untidy.",
        ),
    },
)
"#;
    assert_eq!(format(untidy, File::Spec), Ok(canonical.to_string()));
    assert_eq!(format(canonical, File::Spec), Ok(canonical.to_string()));
    let (a, b) = (
        read_spec(untidy).expect("reads"),
        read_spec(canonical).expect("reads"),
    );
    assert_eq!(a.no_activity.why, b.no_activity.why);
    assert_eq!(a.no_steering.why, b.no_steering.why);
    assert_eq!(a.tests[0].doc, b.tests[0].doc);
    assert_eq!(
        b.no_steering.why,
        "A follower: its inputs are balanced but while it slews, both ways in turn, which on average puts its balanced current through each side.\n\nAnd no use states how often it slews."
    );
    // With `\r\n` line ends, which the canonical text ends with `\n`.
    let crlf = untidy.replace('\n', "\r\n");
    assert_eq!(format(&crlf, File::Spec), Ok(canonical.to_string()));
}

// ---------------------------------------------------------------------------
// The guards, which the canonical text's blocks are held to.
// ---------------------------------------------------------------------------

/// A spec whose one expectation's doc is `words` words of four letters.
fn spec_of_words(words: usize) -> String {
    spec_of("\"x\"", &format!("\"{}\"", vec!["abcd"; words].join(" ")))
}

#[test]
fn a_file_is_bounded_by_its_blocks_as_the_format_writes_them() {
    // A block indents each of its lines, so its file grows by a third at
    // an expectation's doc, 24 columns deep: the most words whose canonical
    // text is within 256 KiB format, and one line more is refused, where
    // the text as written is a quarter shorter.
    let length = |words: usize| print_spec(&read_spec(&spec_of_words(words)).expect("reads")).len();
    // As many words as a block's line holds, at 24 columns, 15.
    let printed = print_spec(&read_spec(&spec_of_words(100)).expect("reads"));
    let first = printed
        .lines()
        .skip_while(|line| !line.ends_with("doc = \"\"\""))
        .nth(1)
        .expect("a block");
    let per_line = first.split(' ').filter(|word| !word.is_empty()).count();
    assert_eq!(per_line, 15, "{first:?}");
    let line = length(2 * per_line) - length(per_line);
    let most = per_line * ((crate::MOST_LENGTH - (length(per_line) - line)) / line);
    let within = spec_of_words(most);
    let formatted = format(&within, File::Spec).expect("the most that fits formats");
    assert!(formatted.len() <= crate::MOST_LENGTH);
    assert!(formatted.len() > crate::MOST_LENGTH - line);
    let past = spec_of_words(most + per_line);
    assert!(past.len() < crate::MOST_LENGTH * 4 / 5, "its text is short");
    let refused = read_spec(&past).expect_err("one line more is refused");
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].message.starts_with(&format!(
            "a file is at most {} bytes long, as it is written and as the format writes it, and this is {}",
            crate::MOST_LENGTH,
            length(most) + line
        )),
        "{refused:?}"
    );
    let refused = format(&past, File::Spec).expect_err("refused");
    assert!(
        !refused[0]
            .message
            .contains("a fault of the format's printer")
    );
}

#[test]
fn a_bracket_in_a_block_is_no_bracket() {
    // A block is one token of the lexer's, which nests and charges nothing,
    // over its lines too: brackets past the file's 64, and as many
    // operators past the charge.
    let doc = format!(
        "\"\"\"\n{}\n\"\"\"",
        vec!["(((( [[[[ {{{{ ---- ++++ **** //// ...."; 30].join("\n")
    );
    let text = spec_of(&doc, &doc);
    let formatted = format(&text, File::Spec).expect("formats");
    assert_eq!(format(&formatted, File::Spec), Ok(formatted.clone()));
    assert!(formatted.contains("doc = \"\"\"\n"), "{formatted}");
}
