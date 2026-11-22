use crate::testing::{ROWS, error, outcome, program};

/// The error of `routing`, on the rows that every test places, without its
/// place.
fn refusal(routing: &str) -> String {
    let shown = error(&program(&format!("rows = place_rows({ROWS})\n{routing}\n")));
    shown
        .split_once(": ")
        .map_or(shown.clone(), |(_, message)| message.to_string())
}

/// What `routing` gives on the rows that every test places: its outputs'
/// lines from the graph's nodes on.
fn graph(routing: &str) -> String {
    let shown = outcome(&program(&format!("rows = place_rows({ROWS})\n{routing}\n")));
    match shown.find("nodes:\n") {
        Some(at) => shown[at..].to_string(),
        None => shown,
    }
}

#[test]
fn the_routing_words_refuse_their_arguments_in_their_words() {
    for (routing, message) in [
        (
            "terminal(1, source = \"top.rail\")",
            "`name` is an int: the terminal's name, a str",
        ),
        (
            "terminal(\"\", source = \"top.rail\")",
            "`name` is \"\": a terminal's name is a str of one character or more",
        ),
        (
            "terminal(\"$t\", source = \"top.rail\")",
            "`name` is \"$t\": a name that begins with `$` is the lowering's own",
        ),
        (
            "terminal(\"t\")",
            "`terminal` takes `source = `, which is left out",
        ),
        (
            "terminal(\"t\", source = \"top.rial\")",
            "`source` is \"top.rial\", which is no pin of the placed rows: the nearest is \
             `top.rail`",
        ),
        (
            "terminal(\"t\", source = \"top.rail\", native_area = 1)",
            "`native_area` is 1: False, True or \"auto\"",
        ),
        (
            "contacts(\"pairs\", \"tail\")",
            "`row` is \"pairs\", which is no row of the placed rows: the nearest is `pair`",
        ),
        (
            "contacts(\"pair\", \"vdd\")",
            "the contacts of `pair` on \"vdd\" are none as the rows are placed",
        ),
        (
            "contacts(\"ground\", \"vss\")",
            "the contacts of `ground` on \"vss\" are none as the rows are placed: a terminal of \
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
            "`start` is a struct: a point, a terminal, a junction, a via or a boundary",
        ),
        (
            "j = junction(\"j\", layer = \"m1\")\nsegment(\"s\", j, j, layer = \"m1\", direction \
             = \"north\")",
            "`direction` is \"north\": \"right\", \"left\", \"up\" or \"down\", the way that the \
             segment runs",
        ),
        (
            "j = junction(\"j\", layer = \"m1\")\nsegment(\"s\", j, j, layer = \"m1\", direction \
             = \"up\", width = -5)",
            "`width` is -5: a segment's width is a whole number of nm from 0, 0 for its layer's \
             least",
        ),
        (
            "j = junction(\"j\", layer = \"m1\")\njunction(\"j\", layer = \"m2\")",
            "the name `j` is given twice, first at line 3",
        ),
        (
            "[t] = contacts(\"tail\", \"tail\")\naccess(\"a\", t, layer = \"m1\", side = \"up\")",
            "`layer` is m1: an access rises from its terminal's metal, m1, to a metal above it",
        ),
        (
            "[t] = contacts(\"tail\", \"tail\")\naccess(\"a\", t, layer = \"m2\", side = \"left\")",
            "`side` is \"left\": \"up\" or \"down\", the side that the escape leaves its \
             terminal on",
        ),
        (
            "left_of(junction(\"j\", layer = \"m1\"))",
            "`left_of` orders two things or more, and is given 1",
        ),
        (
            "export(\"vss\", junction(\"j\", layer = \"m1\"))",
            "`thing` is the junction `j`: a segment or a terminal, the port's pin",
        ),
    ] {
        assert_eq!(refusal(routing), message, "{routing}");
    }
}

#[test]
fn a_word_that_reads_the_placed_rows_is_refused_before_them() {
    for word in [
        "terminal(\"t\", source = \"top.rail\")",
        "contacts(\"pair\", \"tail\")",
        "gate(\"pair\", \"inp\")",
        "bound(\"pair\")",
    ] {
        let shown = error(&program(word));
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
        "place_rows({ROWS})\na = contacts(\"pair\", \"tail\")\n\
         b = contacts(\"pair\", \"tail\")\n\
         fail(str(a == b and len({{t: 1 for t in a + b}}) == len(a)))\n"
    )));
    assert!(shown.ends_with(": True"), "{shown}");
}

#[test]
fn a_collectors_parts_are_named_after_it_in_designs_order() {
    let shown = graph(
        "c = collect(\"c\", contacts(\"pair\", \"tail\"), layer = \"m2\", side = \"up\", \
         spine = None)\nexport(\"vss\", c.buses[0])",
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
        "[bias] = gate(\"tail\", \"bias\")\n\
         t = terminal(\"t\", source = \"top.rail\", native_area = None)\n\
         j = junction(\"j\", layer = \"m2\", reaching = None)\n\
         v = via(\"v\", bottom = \"m1\", top = \"m2\", at = t, cuts = None)\n\
         s = segment(\"s\", j, v, layer = \"m2\", direction = \"up\", width = None, continues = None)\n\
         a = access(\"a\", bias, layer = \"m2\", side = \"up\", cuts = None)\n\
         export(\"vss\", s, run = None)\n\
         left_of(j, v, layers = None, name = None)",
    );
    for line in [
        "  pin t source top.rail native_area off",
        "  junction j on m2",
        "  via v m1 to m2 at t",
        "  s on m2: j up to v",
        "  vss at s",
        "  left_of(j, v): j left of v, labelled ",
    ] {
        assert!(shown.lines().any(|l| l == line), "{line}\n{shown}");
    }
    assert!(!shown.contains("statements:"), "{shown}");
}
