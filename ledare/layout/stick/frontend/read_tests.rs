// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of reading, on stick_test.proto's parameters: what types a formula,
//! what a test of None narrows, and how strings and names read. Each rule of
//! reading's diagnostic is fixtures_test's, in fixtures_golden.commented.txt.
//! The schema and the diagnostics are the crate `formulas`' and its tests'.

use crate::tests::fixtures::{file, messages, schema};
use crate::*;

#[test]
fn formulas_type() {
    let typed = [
        "x = p().count + 1 > 0\n",
        "x = p().unit.fingers * p().unit.multiplier % 2 == 1\n",
        "x = p().crossing == \"four_tracks\"\n",
        "x = {\"four_tracks\": 1, \"three_levels\": 2}[p().crossing] > 0\n",
        "x = pdk() == \"sky130A\" or p().doubled\n",
        "x = not p().doubled and -p().gap < 0\n",
        "x = p().label == \"a\"\n",
        "x = p().width == None\n",
    ];
    for formulas in typed {
        let text = file(formulas, "        require(x, why = \"w\"),\n");
        assert_eq!(messages(&text), Vec::<String>::new(), "{formulas}");
    }
}

#[test]
fn a_test_of_none_narrows() {
    let narrowed = [
        "p().width == None or p().width > 0",
        "p().width != None and p().width > 0",
        "not (p().width == None) and p().width > 0",
        "p().width > 0 if p().width != None else True",
        "True if p().width == None else p().width > 0",
    ];
    for test in narrowed {
        let text = file("", &format!("        require({test}, why = \"w\"),\n"));
        assert_eq!(messages(&text), Vec::<String>::new(), "{test}");
    }
    let not_narrowed = [
        "p().width == None and p().width > 0",
        "p().width > 0 or p().width == None",
        "p().width != None or p().width > 0",
    ];
    for test in not_narrowed {
        let text = file("", &format!("        require({test}, why = \"w\"),\n"));
        assert_eq!(messages(&text).len(), 1, "{test}");
    }
}

#[test]
fn string_escapes_decode_hex_octal_and_unicode_values() {
    let text = file(
        "",
        "        require(True, why = \"\\ufffd \\u00e9 \\\\ud800\"),\n        \
         require(True, why = r\"\\ud800\"),\n",
    );
    let document = read(&text, &schema()).unwrap();
    let why: Vec<&str> = document
        .layout
        .statements
        .iter()
        .map(|statement| statement.entry.why.as_ref().unwrap().value.as_str())
        .collect();
    assert_eq!(why, ["\u{fffd} \u{e9} \\ud800", "\\ud800"]);
}

#[test]
fn a_test_of_an_optional_message_narrows_its_formula_and_a_when_narrows_nothing() {
    // A formula tests whether the message is set, and reads its fields on
    // the right of an `and` that tests it.
    let text = file(
        "set = p().spare != None\nmany = p().spare != None and p().spare.fingers > 1\n",
        "        require(many, why = \"a\", when = set),\n",
    );
    assert!(read(&text, &schema()).is_ok());
    // A diagram's `when` says nothing of what its entry reads.
    let text = file(
        "set = p().spare != None\n",
        "        require(p().spare.fingers > 1, why = \"a\", when = set),\n",
    );
    let messages: Vec<String> = read(&text, &schema())
        .unwrap_err()
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect();
    assert_eq!(
        messages,
        [
            "`p().spare` may be unset, and a `T?` has no fields: a formula reads a field of it \
             where a test says that it is set, as on the right of `p().spare != None and ...`"
        ]
    );
}

#[test]
fn a_name_of_file_formats_is_one_that_the_reader_reads_as_itself() {
    // `file_format::is_name`, which a front end without Ruff's parser reads
    // a name by (a procedural layout's row's), holds a text a name where
    // the reader, by Ruff's parser, reads it as that very name: no other
    // text, and none that it normalizes to another.
    for text in [
        "pair",
        "_spare",
        "row2",
        "R",
        "rés",
        "Ω1",
        "über_tail",
        "match",
        "case",
        "type",
        "_",
        "",
        "2rows",
        "pair.a",
        "load-side",
        "a b",
        " pair",
        "if",
        "None",
        "True",
        "lambda",
        "await",
        "ﬁx",
        "R²",
        "Å",
        "Å",
        "x\u{300}",
        "\u{300}x",
        "ǅ",
        "ℌ",
        "℘",
        "·x",
        "x·",
    ] {
        let read = crate::read::name(text);
        assert_eq!(
            file_format::is_name(text),
            read.as_deref() == Some(text),
            "{text:?} reads as {read:?}"
        );
    }
}
