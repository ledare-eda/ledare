// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use crate::testing::{BOUND, ROWS, error, program};

/// The error of `routing`, after the rows that every test places and the
/// pair's input gates, `inp` and `inn`, without its place.
fn refusal(routing: &str) -> String {
    let shown = error(&program(&format!(
        "{BOUND}; place_rows({ROWS})\n[inp] = gate(pair, net(\"inp\"))\n[inn] = gate(pair, net(\"inn\"))\n\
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
            "`attach` is a list: a dict of each route point of the things to its image, a route point",
        ),
        (
            "image(\"i\", [stub], kind = \"mirror_x\", attach = {}, about = inp)",
            "`about` is a route point: two route points, a tuple, the centre of whose windows the \
             image is about",
        ),
        (
            "image(\"i\", [stub], kind = \"half_turn\", attach = {}, about = (inp, inn), free \
             = [\"x\", \"x\"])",
            "`free` holds \"x\" twice",
        ),
        (
            "image(\"i\", [bound(pair)], kind = \"mirror_x\", attach = {}, about = (inp, \
             inn))",
            "`things` holds the bound `row.pair`: a list of things that the image copies: \
             nodes, segments, accesses, reaches and collectors, and a row's bound is the rows', which \
             stays where they place it",
        ),
        (
            "i = image(\"i\", [stub], kind = \"mirror_x\", attach = {}, about = (inp, inn))\n\
             i.counterpart(inp)",
            "the route point `pair.inp.gate.1` is no thing that the image `i` copies, nor a part \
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
        "{BOUND}; place_rows({ROWS})\n[outn] = contacts(pair, net(\"outn\"))\n\
         [outp] = contacts(pair, net(\"outp\"))\n\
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

#[test]
fn image_records_cell_pin_pairs_from_attach_not_about() {
    use crate::run;
    use crate::testing::dac_inputs;
    let text = program(
        "comparator = cell(\"comparator\", part(\"XC\")); \
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = \
         [part(\"XP\")]); place_rows([comparator, arrays])\n\
         [inp] = contacts(comparator, net(\"topp\"))\n\
         [inn] = contacts(comparator, net(\"topn\"))\n\
         lp = land(\"lp\", inp, top = \"m4\")\n\
         ln = land(\"ln\", inn, top = \"m4\")\n\
         segment(\"sp\", lp, junction(\"jp\", layer = \"m4\"), layer = \"m4\", direction = \"up\")\n\
         segment(\"sn\", ln, junction(\"jn\", layer = \"m4\"), layer = \"m4\", direction = \"up\")\n\
         [vssp, vssn] = contacts(arrays, net(\"vss\"))\n\
         vp = land(\"vp\", vssp, top = \"m2\")\n\
         j = junction(\"j\", layer = \"m2\")\n\
         s = segment(\"s\", vp, j, layer = \"m2\", direction = \"down\")\n\
         image(\"vss_img\", [vp, j, s], kind = \"mirror_x\", attach = {vssp: vssn}, about = (inp, \
         inn))\n",
    );
    let outputs = run(&dac_inputs(&text)).expect("image expands cleanly");
    let got: Vec<(&str, Vec<(&str, &str)>)> = outputs
        .expanded
        .cell_pin_pairs
        .iter()
        .map(|g| {
            (
                g.name.as_str(),
                g.pins
                    .iter()
                    .map(|p| (p.first.as_str(), p.second.as_str()))
                    .collect(),
            )
        })
        .collect();
    assert_eq!(
        got,
        vec![("vss_img", vec![("arrays.XP.vss", "arrays.XN.vss")])],
        "`about` (inp, inn) must NOT be recorded as a cell pin pair"
    );
}

#[test]
fn image_attach_checks_continues_parity_on_paired_terminals() {
    use crate::run;
    use crate::testing::inputs;

    // Pairing a `continues = True` rail route point with a `continues = False` route point must fail!
    let mismatch = program(&format!(
        "{BOUND}; place_rows({ROWS})\n\
         t_left = route_point(\"t_left\", source = \"ground.rail\", continues = True)\n\
         t_right = route_point(\"t_right\", source = \"ground.rail\", continues = False)\n\
         w = boundary(\"w\", layer = \"m1\", side = \"left\")\n\
         s = segment(\"s\", t_left, w, layer = \"m1\", direction = \"left\")\n\
         image(\"img\", [s, w], kind = \"mirror_x\", attach = {{t_left: t_right}}, about = (t_left, t_right))\n"
    ));
    let err = error(&mismatch);
    assert!(
        err.contains("paired route points must agree on `continues`")
            && err.contains("t_left")
            && err.contains("t_right"),
        "{err}"
    );

    // Matching `continues = True` on both paired route points reflects cleanly!
    let matched = mismatch.replace("continues = False", "continues = True");
    let out = run(&inputs(&matched)).expect("matching continues = True route points must reflect");
    let graph = out.expanded.graph.as_option().expect("graph");
    assert!(
        graph
            .segments
            .iter()
            .any(|s| s.name == "img.s" && s.start == "t_right")
    );
}
