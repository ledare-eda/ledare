// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use crate::MAX_STEPS;
use crate::testing::{error, outcome, parameters, run};

#[test]
fn a_reference_shows_its_kind_and_gives_its_name() {
    assert_eq!(
        outcome("note(net(\"M1.d\"))\nnote(term(\"M1.d\").name)\nnote(dir(net(\"a\")))\n"),
        "net(\"M1.d\")\n\"M1.d\"\n[\"name\", \"port_group\"]\n"
    );
}

#[test]
fn references_are_equal_by_kind_and_name() {
    assert_eq!(
        outcome(
            "note(net(\"a\") == net(\"a\"))\nnote(net(\"a\") != net(\"b\"))\n\
             note(net(\"M1.d\") == term(\"M1.d\"))\nnote(net(\"a\") == None)\n\
             note(net(\"a\") in [net(\"b\"), net(\"a\")])\nnote(net(\"a\") not in (net(\"b\"),))\n"
        ),
        "True\nTrue\nFalse\nFalse\nTrue\nTrue\n"
    );
}

#[test]
fn a_dict_keys_by_kind_and_name() {
    assert_eq!(
        outcome(
            "d = {net(\"M1.d\"): 1, term(\"M1.d\"): 2}\nnote(d[net(\"M1.d\")])\n\
             note(d[term(\"M1.d\")])\nnote(net(\"M1.d\") in d)\nnote(net(\"tail\") in d)\n\
             note(d.get(net(\"tail\")))\n"
        ),
        "1\n2\nTrue\nFalse\nNone\n"
    );
    // A dict of strs has no reference among its keys.
    assert!(
        error("x = {\"tail\": 1}[net(\"tail\")]\n").contains("Key `net(\"tail\")` was not found")
    );
}

#[test]
fn a_reference_beside_a_str_is_refused_in_every_comparison() {
    let refused = "`net(\"vdd\")` is a net, which no str equals: compare it with a reference, \
                   `net(\"vdd\")`, or its `.name` with the str";
    for comparison in [
        "net(\"vdd\") == \"vdd\"",
        "\"vdd\" == net(\"vdd\")",
        "net(\"vdd\") != \"vdd\"",
        "\"vdd\" != net(\"vdd\")",
        "net(\"vdd\") in [\"vdd\"]",
        "net(\"vdd\") in (\"vdd\",)",
        "net(\"vdd\") in {\"vdd\": 1}",
        "net(\"vdd\") not in [\"vdd\"]",
        "\"vdd\" in [net(\"vdd\")]",
        "\"vdd\" in {net(\"vdd\"): 1}",
        "[net(\"vdd\")] == [\"vdd\"]",
        "(1, net(\"vdd\")) in [(1, \"vdd\")]",
        // Whether or not the reference is among the members too.
        "net(\"vdd\") in [net(\"vdd\"), \"vdd\"]",
    ] {
        // A tuple's place starts within its parenthesis.
        let column = if comparison.starts_with('(') { 6 } else { 5 };
        assert_eq!(
            error(&format!("x = {comparison}\n")),
            format!("test.star:1:{column}: {refused}"),
            "{comparison}"
        );
    }
    // Within a function, a lambda, a comprehension and a default.
    for script in [
        "def f(x):\n    return x == \"vdd\"\nf(net(\"vdd\"))\n",
        "f = lambda x: x == \"vdd\"\nf(net(\"vdd\"))\n",
        "x = [k for k in [net(\"vdd\")] if k == \"vdd\"]\n",
        "def f(x = net(\"vdd\") == \"vdd\"):\n    pass\n",
        "if not (True and net(\"vdd\") == \"vdd\"):\n    pass\n",
    ] {
        assert!(
            error(script).ends_with(refused),
            "{script}: {}",
            error(script)
        );
    }
}

#[test]
fn other_comparisons_are_the_operators_own() {
    assert_eq!(
        outcome(
            "note(1 == 1.0)\nnote(\"a\" == 1)\nnote([1, [2]] == [1, [2]])\nnote((1,) == [1])\n\
             note(\"b\" in \"abc\")\nnote(2 in range(3))\nnote(\"a\" in {\"a\": 1})\n\
             note([net(\"a\")] == [\"a\", \"b\"])\nnote(1 not in [2])\n"
        ),
        "True\nFalse\nTrue\nFalse\nTrue\nTrue\nTrue\nFalse\nTrue\n"
    );
    assert_eq!(
        error("note(1)\nx = 1 in 2\n"),
        "test.star:2:5: Operation `in` not supported for types `int` and `int`"
    );
}

#[test]
fn a_misspelt_name_is_told_no_operator() {
    let shown = error("note(inp)\n");
    assert!(
        shown.starts_with("test.star:1:6: Variable `inp` not found") && !shown.contains("`in`"),
        "{shown}"
    );
    assert!(!shown.contains("operator"), "{shown}");
}

#[test]
fn a_list_that_holds_itself_is_compared_as_starlark_compares_it() {
    assert_eq!(outcome("a = []\na.append(a)\nnote(a == a)\n"), "True\n");
    let shown = error("a = []\na.append(a)\nb = []\nb.append(b)\nnote(a == b)\n");
    assert!(shown.starts_with("test.star:"), "{shown}");
}

#[test]
fn an_operand_is_evaluated_once_from_the_left() {
    assert_eq!(
        outcome("def f(x):\n    note(x)\n    return x\nnote(f(1) == f(2))\nnote(f(3) in [f(4)])\n"),
        "1\n2\nFalse\n3\n4\nFalse\n"
    );
}

#[test]
fn a_comparison_is_a_step() {
    let steps = |text: &str| run(text, parameters(), MAX_STEPS).1;
    assert_eq!(steps("x = 1 < 2\n"), 0);
    assert_eq!(steps("x = 1 == 2\ny = 1 in [2]\n"), 2);
}

#[test]
fn a_kinds_word_takes_a_name_of_its_form() {
    assert_eq!(
        error("net(1)\n"),
        "test.star:1:1: `net` takes a name, a str, and is given an int"
    );
    assert_eq!(
        error("net(net(\"a\"))\n"),
        "test.star:1:1: `net` takes a name, a str, and is given a net, which needs no word \
         around it"
    );
    assert_eq!(
        error("net(term(\"M1.d\"))\n"),
        "test.star:1:1: `net` takes a name, a str, and is given a terminal"
    );
    assert_eq!(
        error("term(\"M1\")\n"),
        "test.star:1:1: `term(\"M1\")` names no terminal: a terminal is its device, a dot and \
         its name, `M1.d`"
    );
    assert_eq!(
        error("net(\"a\", why = 1)\n"),
        "test.star:1:1: `net` takes no `why`: it takes no keywords"
    );
}

#[test]
fn a_word_takes_references_of_its_kinds() {
    assert_eq!(outcome("wired([net(\"a\"), net(\"b\")])\n"), "a b\n");
    assert_eq!(
        error("wired(net(\"a\"))\n"),
        "test.star:1:1: `nets` takes a list of nets, not a net"
    );
    assert_eq!(
        error("wired([\"a\"])\n"),
        "test.star:1:1: `nets` takes a net, not a string: write `net(\"a\")`"
    );
    assert_eq!(
        error("wired([term(\"M1.d\")])\n"),
        "test.star:1:1: `nets` takes a net, and `term(\"M1.d\")` is a terminal"
    );
    assert_eq!(
        error("wired([None])\n"),
        "test.star:1:1: `nets` takes a net, not None: write `net(\"tail\")`"
    );
}
