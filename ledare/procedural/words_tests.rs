// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::testing::{error, outcome};

/// The error of `script` without its place.
fn refusal(script: &str) -> String {
    let line = error(script);
    line.split_once(": ")
        .map_or(line.clone(), |(_, message)| message.to_string())
}

#[test]
fn lists_read_as_a_reader_reads_them() {
    assert_eq!(listed::<&str>(&[]), "");
    assert_eq!(listed(&["a"]), "`a`");
    assert_eq!(listed(&["a", "b"]), "`a` and `b`");
    assert_eq!(listed(&["a", "b", "c"]), "`a`, `b` and `c`");
}

#[test]
fn p_reads_the_parameters() {
    assert_eq!(
        outcome(
            "note(p())\nnote(p().count)\nnote(p().width)\nnote(p().gap)\n\
             note(p().inner.width)\nnote(p().reference_current)\nnote(dir(p().inner))\n\
             note(hasattr(p(), \"ratio\"))\n\
             note(p().flag)\nnote(p().flag_defaulted)\nnote(p().flag_unset)\n"
        ),
        "<message ledare.procedural_host_test.HostTestParameters>\n4\n2500\nNone\n800\n\
         <quantity 10 uA>\n[\"name\", \"units\", \"width\"]\nFalse\nTrue\nTrue\nFalse\n"
    );
}

#[test]
fn value_in_reads_a_quantity_in_a_unit() {
    assert_eq!(
        outcome("note(value_in(p().reference_current, \"mA\"))\n"),
        "0.01\n"
    );
}

#[test]
fn the_words_refuse_their_arguments_in_their_words() {
    for (script, message) in [
        ("p(x = 1)", "`p` takes no `x`: it takes no keywords"),
        (
            "value_in(p().reference_current, \"A\", y = 1)",
            "`value_in` takes no `y`: it takes no keywords",
        ),
        (
            "value_in(3, \"A\")",
            "`quantity` is an int: a quantity, as `p()` reads a `ledare.Quantity`",
        ),
        (
            "value_in(p().supply, \"V\")",
            "`quantity` is None: a quantity, as `p()` reads a `ledare.Quantity`",
        ),
        (
            "value_in(p().reference_current, 1)",
            "`unit` is an int: a unit, a str",
        ),
    ] {
        assert_eq!(refusal(&format!("{script}\n")), message, "{script}");
    }
    // The quantity's own refusal, in its words.
    assert!(
        refusal("value_in(p().reference_current, \"V\")\n").starts_with("`value_in`: "),
        "{}",
        refusal("value_in(p().reference_current, \"V\")\n")
    );
}

#[test]
fn a_words_unknown_keyword_names_those_that_it_takes() {
    for (script, message) in [
        (
            "takes([], x = 1)",
            "`takes` takes no `x`: it takes no keywords",
        ),
        (
            "takes([\"why\"], x = 1)",
            "`takes` takes no `x`: its keyword is `why`",
        ),
        (
            "takes([\"edge\", \"no_connect\"], x = 1)",
            "`takes` takes no `x`: its keywords are `edge` and `no_connect`",
        ),
        ("takes([1])", "`known` is an int: a keyword, a str"),
    ] {
        assert_eq!(refusal(&format!("{script}\n")), message, "{script}");
    }
    assert_eq!(outcome("takes([\"why\"], why = 1)\n"), "");
}

#[test]
fn a_bool_and_a_list_of_strs_are_refused_in_the_hosts_words() {
    assert_eq!(
        outcome("truth(True)\nnames([\"a\", \"b\"])\n"),
        "true\na b\n"
    );
    assert_eq!(refusal("truth(1)\n"), "`value` is an int: True or False");
    assert_eq!(
        refusal("names(\"a\")\n"),
        "`value` is a str: a list of names, each a str"
    );
    assert_eq!(
        refusal("names([\"a\", None])\n"),
        "`value` holds None: a list of names, each a str"
    );
}

#[test]
fn edits_count_single_characters() {
    assert_eq!(edits("top", "top"), 0);
    assert_eq!(edits("tpo", "top"), 2);
    assert_eq!(edits("vs", "vss"), 1);
    assert_eq!(edits("", "ab"), 2);
    assert_eq!(edits("µa", "a"), 1);
}

#[test]
fn the_nearest_name_is_within_two_edits_and_first_by_name() {
    let names = ["b1", "b2", "top", "vdd"];
    assert_eq!(nearest("b3", names.iter().copied()), Some("b1"));
    assert_eq!(nearest("tpo", names.iter().copied()), Some("top"));
    assert_eq!(nearest("substrate", names.iter().copied()), None);
    // Not the name itself.
    assert_eq!(nearest("vdd", ["vdd"].iter().copied()), None);
}
