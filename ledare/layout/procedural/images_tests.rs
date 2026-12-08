// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use crate::testing::{ROWS, error, program};

/// The error of `routing`, after the rows that every test places and the
/// pair's input gates, `inp` and `inn`, without its place.
fn refusal(routing: &str) -> String {
    let shown = error(&program(&format!(
        "place_rows({ROWS})\n[inp] = gate(\"pair\", \"inp\")\n[inn] = gate(\"pair\", \"inn\")\n\
         stub = segment(\"stub\", junction(\"a\", layer = \"m3\"), junction(\"b\", layer = \
         \"m3\"), layer = \"m3\", direction = \"right\")\n{routing}\n"
    )));
    shown
        .split_once(": ")
        .map_or(shown.clone(), |(_, message)| message.to_string())
}

#[test]
fn an_image_refuses_its_arguments_in_its_words() {
    for (routing, message) in [
        (
            "image(\"i\", [], kind = \"mirror_x\", attach = {}, about = (inp, inn))",
            "`things` holds none: a list of things that the image copies: nodes, segments, \
             accesses, reaches and collectors",
        ),
        (
            "image(\"i\", [stub], kind = \"turn\", attach = {}, about = (inp, inn))",
            "`kind` is \"turn\": \"mirror_x\", \"mirror_y\" or \"half_turn\", Stick's words for \
             symmetry",
        ),
        (
            "image(\"i\", [stub], kind = \"mirror_x\", attach = [], about = (inp, inn))",
            "`attach` is a list: a dict of each terminal of the things to its image, a terminal",
        ),
        (
            "image(\"i\", [stub], kind = \"mirror_x\", attach = {}, about = inp)",
            "`about` is a terminal: two terminals, a tuple, the centre of whose windows the \
             image is about",
        ),
        (
            "image(\"i\", [stub], kind = \"half_turn\", attach = {}, about = (inp, inn), free \
             = [\"x\", \"x\"])",
            "`free` holds \"x\" twice",
        ),
        (
            "image(\"i\", [bound(\"pair\")], kind = \"mirror_x\", attach = {}, about = (inp, \
             inn))",
            "`things` holds the bound `row.pair`: a list of things that the image copies: \
             nodes, segments, accesses, reaches and collectors, and a row's bound is the rows', which \
             stays where they place it",
        ),
        (
            "i = image(\"i\", [stub], kind = \"mirror_x\", attach = {}, about = (inp, inn))\n\
             i.counterpart(inp)",
            "the terminal `pair.inp.gate.1` is no thing that the image `i` copies, nor a part \
             of one",
        ),
        (
            "i = image(\"i\", [stub], kind = \"mirror_x\", attach = {}, about = (inp, inn))\n\
             image(\"j\", [i], kind = \"mirror_y\", attach = {}, about = (inp, inn))",
            "`things` holds the image `i`: a list of things that the image copies: nodes, \
             segments, accesses, reaches and collectors, and an image's copies are its `counterpart`s",
        ),
        (
            "junction(\"i.a\", layer = \"m3\")\n\
             image(\"i\", [stub], kind = \"mirror_x\", attach = {}, about = (inp, inn))",
            "the name `i.a`, the image `i`'s copy of `a`, is given twice, first at line 6",
        ),
    ] {
        assert_eq!(refusal(routing), message, "{routing}");
    }
}

#[test]
fn a_counterpart_is_the_copy_and_an_attached_terminal_its_image() {
    let shown = error(&program(&format!(
        "place_rows({ROWS})\n[outn] = contacts(\"pair\", \"outn\")\n\
         [outp] = contacts(\"pair\", \"outp\")\n\
         reach = access(\"reach\", outn, layer = \"m2\", side = \"up\")\n\
         i = image(\"i\", [reach], kind = \"mirror_x\", attach = {{outn: outp}}, about = (outn, \
         outp))\n\
         fail(i.counterpart(reach).name, i.counterpart(reach.landing).name, \
         i.counterpart(outn) == outp, i.counterpart(reach).side, i.kind)\n"
    )));
    assert!(
        shown.ends_with(": i.reach i.reach.via True up mirror_x"),
        "{shown}"
    );
}
