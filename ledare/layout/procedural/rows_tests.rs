// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use crate::testing::{BOUND, ROWS, error, outcome, program};

#[test]
fn a_rows_name_is_a_stick_diagrams_label() {
    // A name as Python reads one, Unicode's included, as a label of a
    // diagram's; neither a text of no name nor one that Python reads as
    // another, nor a keyword.
    let declared = |name: &str| {
        error(&program(&format!(
            "row(\"{name}\", \"M1 M2\", sd = \"up\")"
        )))
    };
    for name in ["pair", "_spare", "rés", "Ω1"] {
        assert!(declared(name).contains("is in no `place_rows"), "{name}");
    }
    for name in ["", "2rows", "pair.a", "ﬁx", "if"] {
        assert!(declared(name).contains("a row's name is a name"), "{name}");
    }
}

#[test]
fn a_rect_reads_its_centre_rounded_down() {
    // Starlark's `//` rounds down, as Python's does.
    let text = program(&format!(
        "{BOUND}; rows = place_rows({ROWS})\n\
         fail(str(all([p.rect.cx == (p.rect.x0 + p.rect.x1) // 2 and \
         p.rect.cy == (p.rect.y0 + p.rect.y1) // 2 for p in rows.contacts.values()])))\n"
    ));
    assert!(error(&text).ends_with(": True"), "{}", error(&text));
}

#[test]
fn each_rows_source_is_the_scripts_file_and_its_words_line() {
    let shown = outcome(&program(&format!("\n\n{BOUND}; place_rows({ROWS})")));
    let pair = shown
        .lines()
        .find(|line| line.contains("M1 M2"))
        .unwrap_or_default();
    assert!(pair.ends_with(" at test.stk.star:4"), "{shown}");
}

#[test]
fn the_rows_words_refuse_their_arguments_in_their_words() {
    for (script, message) in [
        (
            "row(1, \"M1\", sd = \"up\")",
            "`name` is an int: a row's name, a str",
        ),
        (
            "row(\"pair\", [\"M1\"], sd = \"up\")",
            "`pattern` is a list: a row's devices, a str, as \"M1 M2 | M2 M1\"",
        ),
        (
            "row(\"pair\", \"M1\", sd = \"up\", dummies = \"1\")",
            "`dummies` is a str: the dummy fingers at each of the row's ends, an int",
        ),
        (
            "row(\"pair\", \"M1\", sd = \"up\", butted = 1)",
            "`butted` is an int: True or False",
        ),
        (
            "rail(\"ground\", net(1))",
            "`net` takes a name, a str, and is given an int",
        ),
        (
            "rail(\"ground\", net(\"vss\"), contact_rows = 99999999999999999999)",
            "`contact_rows` is 99999999999999999999, beyond the 64 bits that the host holds",
        ),
        (
            "rail(\"ground\", net(\"vss\"), ring = 1)",
            "`ring` is an int: the guard ring's top rail, as `rail(...)` gave it, or None",
        ),
        (
            "resistors(\"divider\", \"R0\")",
            "`resistors` takes `tap = `, which is left out: write `tap = \"down\"` (tap below) or \
             `tap = \"up\"` (tap above)",
        ),
        (
            "resistors(\"divider\", \"R0\", tap = 1)",
            "`tap` is an int: the side of the resistors where their substrate tap stands, \
             \"down\" or \"up\"",
        ),
        (
            "resistors(\"divider\", \"R0\", tap = \"left\")",
            "resistors('R0', name='divider', tap='left'): tap is 'left'; its substrate tap stands \
             \"down\" (below the resistors) or \"up\" (above them)",
        ),
        (
            "resistors(\"divider\", \"R0\", tap = \"down\", turned = \"R0\")",
            "`turned` is a str: a list of the members turned a half, or a dict of each and its \
             counterclockwise turn, 90, 180 or 270",
        ),
        (
            "resistors(\"divider\", \"R0\", tap = \"down\", turned = {part(\"R0\"): None})",
            "`turned[part(\"R0\")]` is None: R0's counterclockwise turn, an int, 90, 180 or 270",
        ),
        (
            "resistors(\"divider\", \"R0\", tap = \"down\", turned = {1: 180})",
            "a key of `resistors`'s `turned` takes a part, not an int: write `part(\"M1\")`",
        ),
        (
            "resistors(\"divider\", \"R0 R1\", tap = \"down\", turned = [part(\"R1\"), part(\"R0\"), part(\"R1\")])",
            "`resistors`' `turned` turns R1 twice; name each unit once",
        ),
        (
            "resistors(\"divider\", \"R0\", tap = \"down\", turned = {part(\"R0\"): 45})",
            "`resistors`' `turned` turns R0 45 degrees; a turn is counterclockwise, 90, 180 or 270",
        ),
        (
            "resistors(\"divider\", \"R0\", tap = \"down\", turned = {part(\"R1\"): 90})",
            "resistors('R0', name='divider', tap='down', turned={'R1': 90}): turns R1, which it \
             doesn't name",
        ),
        (
            "resistors(\"divider\", \"R0 | R1\", tap = \"down\", turned = {part(\"R0\"): 90})",
            "resistors('R0 | R1', name='divider', tap='down', turned={'R0': 90}): turns R0 a \
             quarter, but not R1, its mirror image; turn both of a pair alike",
        ),
        (
            "capacitors(\"cap\", \"C0\", contacts = 1)",
            "`contacts` is an int: \"left\" or \"right\", the side of the top plates that the \
             bottom plate's cuts stand on",
        ),
        (
            "capacitors(\"cap\", \"C0\", side = \"left\")",
            "`capacitors` takes no `side`: its keywords are `contacts` and `turned`",
        ),
        (
            "capacitors(\"cap\", \"C0\", contacts = \"left\", turned = {part(\"R0\"): 90})",
            "capacitors('C0', name='cap', contacts='left', turned={'R0': 90}): turns R0, which it \
             doesn't name",
        ),
        (
            "capacitors(\"cap\", \"C0\", contacts = \"left\", turned = {part(\"C0\"): 45})",
            "capacitors('C0', name='cap', contacts='left', turned={'C0': 45}): turns C0 45 \
             degrees; a turn is counterclockwise, 90, 180 or 270",
        ),
        // A keyword given None is as if left out, as a diagram reads it.
        (
            "capacitors(\"cap\", \"C0\", contacts = None)",
            "`capacitors` takes `contacts = `, which is left out",
        ),
        (
            "diodes(\"guard\", 1)",
            "`pattern` is an int: a row's diode, a str, as \"D1\"",
        ),
        (
            "diodes(\"guard\", \"D0\", turned = [\"D0\"])",
            "`diodes` takes no `turned`: it takes no keywords",
        ),
        (
            "diodes(\"guard\", \"D0 | D1\")",
            "diodes('D0 | D1', name='guard'): its pattern holds '|'; a row draws one diode, so it \
             has no axis or marks",
        ),
        (
            "diodes(\"guard\", \"D0 D1\")",
            "diodes('D0 D1', name='guard'): it names 2 diodes; a row draws one diode, with its own \
             tap: put each in a row of its own",
        ),
        (
            "least_gap(1, 2, 1, why = \"x\")",
            "`least_gap` takes no `why`: it takes no keywords",
        ),
        (
            "exact_gap(rail(\"a\", net(\"vdd\")), rail(\"b\", net(\"vss\")), 1.5)",
            "`nm` is a float: a gap, an int of nm, or None for none",
        ),
        (
            "a = rail(\"a\", net(\"vdd\")); exact_gap(a, frame(\"b\", [a]), 0)",
            "`exact_gap` takes a frame and a row: a gap is between two rows or between two frames",
        ),
        (
            "a = rail(\"a\", net(\"vdd\")); least_gap(a, \"a\", 0)",
            "`b` is the str \"a\", a row's name: pass the row itself, the value that the call which \
             names it gave",
        ),
        (
            "place_rows([], spacing = 1)",
            "`place_rows` takes no `spacing`: its keywords are `gaps`, `align` and `images`",
        ),
        (
            "place_rows([row(\"pair\", \"M1\", sd = \"up\")], gaps = 1)",
            "`gaps` is an int: a list of gaps, each of `least_gap(...)` or `exact_gap(...)`",
        ),
    ] {
        let shown = error(&program(script));
        let message_of = shown
            .split_once(": ")
            .map_or(shown.as_str(), |(_, message)| message);
        assert_eq!(message_of, message, "{script}");
    }
}

/// A row's and a frame's value: its `name`, for names built from it, and
/// its identity, so that it keys a dict and equals no other row's.
#[test]
fn a_rows_value_gives_its_name_and_keys_a_dict() {
    let shown = error(&program(
        "a = rail(\"a\", net(\"vdd\")); b = rail(\"b\", net(\"vdd\")); f = frame(\"f\", [a])\n\
         held = {a: 1, b: 2}\n\
         fail(a.name + \".x\", f.name, held[b], a == b, [a] == [a], a in [b])",
    ));
    assert!(shown.ends_with("a.x f 2 False True False"), "{shown}");
}
