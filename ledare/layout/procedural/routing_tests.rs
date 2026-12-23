// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use crate::testing::{BOUND, ROWS, error, outcome, program};

/// The error of `routing`, on the rows that every test places, without its
/// place.
fn refusal(routing: &str) -> String {
    let shown = error(&program(&format!(
        "{BOUND}; rows = place_rows({ROWS})\n{routing}\n"
    )));
    shown
        .split_once(": ")
        .map_or(shown.clone(), |(_, message)| message.to_string())
}

/// What `routing` gives on the rows that every test places: its outputs'
/// lines from the graph's nodes on.
fn graph(routing: &str) -> String {
    let shown = outcome(&program(&format!(
        "{BOUND}; rows = place_rows({ROWS})\n{routing}\n"
    )));
    match shown.find("nodes:\n") {
        Some(at) => shown[at..].to_string(),
        None => shown,
    }
}

#[test]
fn the_routing_words_refuse_their_arguments_in_their_words() {
    for (routing, message) in [
        (
            "route_point(1, source = \"top.rail\")",
            "`name` is an int: the route point's name, a str",
        ),
        (
            "route_point(\"\", source = \"top.rail\")",
            "`name` is \"\": a route point's name is a str of one character or more",
        ),
        (
            "route_point(\"$t\", source = \"top.rail\")",
            "`name` is \"$t\": a name that begins with `$` is the lowering's own",
        ),
        (
            "route_point(\"t\")",
            "`route_point` takes `source = `, which is left out",
        ),
        (
            "route_point(\"t\", source = \"top.rial\")",
            "`source` is \"top.rial\", which is no pin of the placed rows: the nearest is \
             `top.rail`",
        ),
        (
            "route_point(\"t\", source = \"top.rail\", native_area = 1)",
            "`native_area` is 1: False, True or \"auto\"",
        ),
        (
            "contacts(\"pairs\", net(\"tail\"))",
            "`row` is the str \"pairs\": a row, as its word gave it; the rows that the script declares \
             are `top`, `loads`, `pair`, `tail` and `ground`",
        ),
        (
            "contacts(pair, net(\"vdd\"))",
            "the contacts of `pair` on \"vdd\" are none as the rows are placed",
        ),
        (
            "contacts(ground, net(\"vss\"))",
            "the contacts of `ground` on \"vss\" are none as the rows are placed: a route point of \
             its rail's pin, `ground.rail`, joins it",
        ),
        (
            "junction(\"j\", layer = \"m9\")",
            "`layer` is \"m9\": a metal of gf180mcuD's, `m1`, `m2`, `m3`, `m4` and `m5`",
        ),
        (
            "via(\"v\", bottom = \"m2\", top = \"m1\")",
            "`bottom` is m2 and `top` m1: a via rises, its top above its bottom",
        ),
        (
            "via(\"v\", bottom = \"m1\", top = \"m2\", cuts = \"one\")",
            "`cuts` is \"one\": a script's block states its single cuts in its parameters, as a \
             layout generator's does, so that its sign-off lists each with its reason",
        ),
        (
            "via(\"v\", bottom = \"m1\", top = \"m2\", cuts = \"two\")",
            "`cuts` is \"two\": \"two_x\" or \"two_y\", a via's room for two cuts side by side \
             or one above the other, or None for the lowering's choice",
        ),
        (
            "segment(\"s\", rows, rows, layer = \"m1\", direction = \"up\")",
            "`start` is a placed_rows: a point, a route point, a junction, a via or a boundary",
        ),
        (
            "j = junction(\"j\", layer = \"m1\")\nsegment(\"s\", j, j, layer = \"m1\", direction \
             = \"north\")",
            "`direction` is \"north\": \"right\", \"left\", \"up\" or \"down\", the way that the \
             segment runs",
        ),
        (
            "j = junction(\"j\", layer = \"m1\")\nsegment(\"s\", j, j, layer = \"m1\", direction \
             = \"up\", min_width = -5)",
            "`min_width` is -5: a segment's minimum width is a whole number of nm from 0, 0 for \
             its layer's least",
        ),
        (
            "j = junction(\"j\", layer = \"m1\")\njunction(\"j\", layer = \"m2\")",
            "the name `j` is given twice, first at line 3",
        ),
        (
            "[t] = contacts(tail, net(\"tail\"))\naccess(\"a\", t, layer = \"m1\", side = \"up\")",
            "`layer` is m1: an access rises from its route point's metal, m1, to a metal above it",
        ),
        (
            "[t] = contacts(tail, net(\"tail\"))\naccess(\"a\", t, layer = \"m2\", side = \"left\")",
            "`side` is \"left\": \"up\" or \"down\", the side that the escape leaves its \
             route point on",
        ),
        (
            "left_to_right(junction(\"j\", layer = \"m1\"))",
            "`left_to_right` orders two things or more, and is given 1",
        ),
    ] {
        assert_eq!(refusal(routing), message, "{routing}");
    }
}

#[test]
fn a_word_that_reads_the_placed_rows_is_refused_before_them() {
    for word in [
        "route_point(\"t\", source = \"top.rail\")",
        "contacts(pair, net(\"tail\"))",
        "gate(pair, net(\"inp\"))",
        "bound(pair)",
    ] {
        let shown = error(&program(&format!("{BOUND}\n{word}")));
        assert!(
            shown.ends_with("reads the placed rows: call `place_rows` first"),
            "{shown}"
        );
    }
}

#[test]
fn a_contact_is_one_terminal_however_many_calls_name_it() {
    // Equal handles, which key a dict as one.
    let shown = error(&program(&format!(
        "{BOUND}; place_rows({ROWS})\na = contacts(pair, net(\"tail\"))\n\
         b = contacts(pair, net(\"tail\"))\n\
         fail(str(a == b and len({{t: 1 for t in a + b}}) == len(a)))\n"
    )));
    assert!(shown.ends_with(": True"), "{shown}");
}

#[test]
fn a_collectors_parts_are_named_after_it_in_designs_order() {
    let shown = graph(
        "c = collect(\"c\", contacts(pair, net(\"tail\")), layer = \"m2\", side = \"up\", \
         spine = None)\nreturn interface(exports = [expose(port(\"vss\"), c.buses[0])])",
    );
    let nodes: Vec<&str> = shown
        .lines()
        .skip_while(|l| *l != "nodes:")
        .skip(1)
        .take_while(|l| l.starts_with("  "))
        .filter(|l| l.starts_with("  via"))
        .collect();
    assert_eq!(
        nodes,
        [
            "  via c.via0 m1 to m2",
            "  via c.via1 m1 to m2",
            "  via c.via2 m1 to m2",
        ]
    );
    let segments: Vec<&str> = shown
        .lines()
        .skip_while(|l| *l != "segments:")
        .skip(1)
        .take_while(|l| l.starts_with("  "))
        .map(|l| l.split(" on ").next().unwrap_or_default())
        .collect();
    assert_eq!(
        segments,
        [
            "  c.escape0",
            "  c.escape1",
            "  c.escape2",
            "  c.bus0",
            "  c.bus1"
        ]
    );
}

#[test]
fn a_keyword_written_none_is_left_out() {
    // Each optional keyword, None, as at its default.
    let shown = graph(
        "[bias] = gate(tail, net(\"bias\"))\n\
         t = route_point(\"t\", source = \"top.rail\", native_area = None)\n\
         j = junction(\"j\", layer = \"m2\", reaching = None)\n\
         v = via(\"v\", bottom = \"m1\", top = \"m2\", at = t, cuts = None)\n\
         s = segment(\"s\", j, v, layer = \"m2\", direction = \"up\", min_width = None, continues = None)\n\
         a = access(\"a\", bias, layer = \"m2\", side = \"up\", cuts = None)\n\
         left_to_right(j, v, layers = None, name = None)\n\
         return interface(exports = [expose(port(\"vss\"), s)])",
    );
    for line in [
        "  pin t source top.rail native_area off",
        "  junction j on m2",
        "  via v m1 to m2 at t",
        "  s on m2: j up to v",
        "  vss at s",
        "  left_to_right(j, v): j left of v, labelled ",
    ] {
        assert!(shown.lines().any(|l| l == line), "{line}\n{shown}");
    }
    assert!(!shown.contains("statements:"), "{shown}");
}

#[test]
fn a_via_lands_between_two_vias_or_on_one_alone() {
    // A landing on the track between the outputs' vias, and one on the
    // track of one via alone, as Stick's expansion lands a column among the
    // sets in its brackets (graph.proto's `Via.on`).
    let shown = graph(
        "[outn] = contacts(pair, net(\"outn\"))\n\
         [outp] = contacts(pair, net(\"outp\"))\n\
         n = access(\"n\", outn, layer = \"m2\", side = \"up\")\n\
         p = access(\"p\", outp, layer = \"m2\", side = \"up\")\n\
         segment(\"w\", n.landing, p.landing, layer = \"m2\", direction = \"right\")\n\
         via(\"lift\", bottom = \"m2\", top = \"m3\", on = (n.landing, p.landing))\n\
         via(\"alone\", bottom = \"m2\", top = \"m3\", on = [n.landing, n.landing])",
    );
    for line in [
        "  via lift m2 to m3 on n.via p.via",
        "  via alone m2 to m3 on n.via n.via",
        "  lift: test.stk.star:8:5: the via `lift`, m2 to m3, landing on the track between \
         `n.via` and `p.via`",
        "  alone: test.stk.star:9:5: the via `alone`, m2 to m3, landing on the track of `n.via` \
         alone",
    ] {
        assert!(shown.lines().any(|l| l == line), "{line}\n{shown}");
    }
}

#[test]
fn a_landing_refuses_its_track_in_its_words() {
    let before = "[outn] = contacts(pair, net(\"outn\"))\n\
                  n = access(\"n\", outn, layer = \"m2\", side = \"up\")\n\
                  j = junction(\"j\", layer = \"m2\")\n\
                  high = via(\"high\", bottom = \"m3\", top = \"m4\")\n";
    for (routing, message) in [
        (
            "via(\"v\", bottom = \"m2\", top = \"m3\", on = n.landing)",
            "`on` is a via: two vias, a tuple, the ends of the track that the via lands on, one \
             via twice for a track of one",
        ),
        (
            "via(\"v\", bottom = \"m2\", top = \"m3\", on = (n.landing, j))",
            "`on` is the junction `j`: two vias, a tuple, the ends of the track that the via \
             lands on, one via twice for a track of one",
        ),
        (
            "via(\"v\", bottom = \"m2\", top = \"m3\", on = (n.landing, high))",
            "`on` holds the via `high`, m3 to m4, which doesn't reach m2, the track's metal, \
             the landing's bottom: the ends of a landing's track are vias on its metal",
        ),
        (
            "via(\"v\", bottom = \"m2\", top = \"m3\", at = j, on = (n.landing, n.landing))",
            "`via` is given `at` and `on`: a landing stands on a track between two of its vias, \
             at no node, so give one or the other",
        ),
    ] {
        assert_eq!(refusal(&format!("{before}{routing}")), message, "{routing}");
    }
}

#[test]
fn two_accesses_share_one_landing() {
    // The loads' outn contact, escaping down, and the pair's, escaping up,
    // which face each other, on one via, the upper one's, as Stick's
    // expansion lands two facing gate straps; the lower one's lane shared
    // with the landing (`envelope`).
    let shown = graph(
        "lo = contacts(loads, net(\"outn\"))[0]\n\
         po = contacts(pair, net(\"outn\"))[0]\n\
         down = access(\"down\", lo, layer = \"m2\", side = \"down\")\n\
         up = access(\"up\", po, side = \"up\", landing = down.landing, envelope = \
         [down.landing])\n\
         fail(up.landing == down.landing)",
    );
    assert!(shown.contains(": fail: True"), "{shown}");
    let shown = graph(
        "lo = contacts(loads, net(\"outn\"))[0]\n\
         po = contacts(pair, net(\"outn\"))[0]\n\
         down = access(\"down\", lo, layer = \"m2\", side = \"down\")\n\
         up = access(\"up\", po, side = \"up\", landing = down.landing, envelope = \
         [down.landing])",
    );
    for line in [
        "  down of loads.outn.sd.2 at down.via down, envelope []",
        "  up of pair.outn.sd.2 at down.via up, envelope [down.via]",
        "  up.escape on m1: pair.outn.sd.2 up to down.via",
        "  up: test.stk.star:6:10: the access `up` of `pair.outn.sd.2`, up to the via \
         `down.via`",
    ] {
        assert!(shown.lines().any(|l| l == line), "{line}\n{shown}");
    }
    assert!(!shown.contains("up.via"), "{shown}");
}

#[test]
fn an_access_refuses_its_landing_and_envelope_in_its_words() {
    let before = "[outn] = contacts(pair, net(\"outn\"))\n\
                  [outp] = contacts(pair, net(\"outp\"))\n\
                  n = access(\"n\", outn, layer = \"m2\", side = \"up\")\n\
                  j = junction(\"j\", layer = \"m2\")\n\
                  high = via(\"high\", bottom = \"m2\", top = \"m3\")\n";
    for (routing, message) in [
        (
            "access(\"p\", outp, side = \"up\", landing = n.landing, layer = \"m2\")",
            "`access` is given `landing` and `layer`: a landing given is a via of its own word, \
             which states its top and its cuts",
        ),
        (
            "access(\"p\", outp, side = \"up\", landing = n.landing, cuts = \"two_x\")",
            "`access` is given `landing` and `cuts`: a landing given is a via of its own word, \
             which states its top and its cuts",
        ),
        (
            "access(\"p\", outp, side = \"up\", landing = j)",
            "`landing` is the junction `j`: a via, of `via(...)` or another access's `landing`, \
             that the access's escape ends at",
        ),
        (
            "access(\"p\", outp, side = \"up\", landing = high)",
            "`landing` is the via `high`, m2 to m3, and the route point `pair.outp.sd.3` is on m1: \
             an access's escape runs on its route point's metal to its landing, a via from that \
             metal",
        ),
        (
            "access(\"p\", outp, layer = \"m2\", side = \"up\", envelope = n.landing)",
            "`envelope` is a via: a list of vias whose landings share the access's lane, as a \
             collector's accesses share their track's",
        ),
        (
            "access(\"p\", outp, layer = \"m2\", side = \"up\", envelope = [n.landing, j])",
            "`envelope` holds the junction `j`: a list of vias whose landings share the \
             access's lane, as a collector's accesses share their track's",
        ),
        (
            "access(\"p\", outp, layer = \"m2\", side = \"up\", envelope = [n.landing, \
             n.landing])",
            "`envelope` holds the via `n.via` twice",
        ),
        (
            "via(\"p.escape\", bottom = \"m1\", top = \"m2\")\n\
             access(\"p\", outp, side = \"up\", landing = n.landing)",
            "the name `p.escape`, the access `p`'s escape, is given twice, first at line 8",
        ),
    ] {
        assert_eq!(refusal(&format!("{before}{routing}")), message, "{routing}");
    }
}

#[test]
fn a_row_that_place_rows_didnt_take_is_refused_where_it_is_used() {
    for (routing, message) in [
        (
            "contacts(spare, net(\"vss\"))",
            "`row` is the row `spare`, which `place_rows` didn't take: the rows that it took are \
             `top`, `loads`, `pair`, `tail` and `ground`",
        ),
        (
            "bound(spare)",
            "`row` is the row `spare`, which `place_rows` didn't take: the rows that it took are \
             `top`, `loads`, `pair`, `tail` and `ground`",
        ),
        (
            "keep_clear(pair, through = spare)",
            "`through` is the row `spare`, which `place_rows` didn't take",
        ),
    ] {
        let shown = error(&program(&format!(
            "spare = rail(\"spare\", net(\"vss\")); {BOUND}; place_rows({ROWS})\n{routing}\n"
        )));
        assert!(
            shown.ends_with(&format!(": {message}")),
            "{routing}: {shown}"
        );
    }
}
