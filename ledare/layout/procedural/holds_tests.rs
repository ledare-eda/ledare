// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use crate::testing::{BOUND, ROWS, dac_outcome, error, outcome, program};

/// The error of `holds`, on the rows that every test places, without its
/// place.
fn refusal(holds: &str) -> String {
    let shown = error(&program(&format!(
        "{BOUND}; rows = place_rows({ROWS})\n{holds}\n"
    )));
    shown
        .split_once(": ")
        .map_or(shown.clone(), |(_, message)| message.to_string())
}

/// What `holds` gives on the rows that every test places: its outputs'
/// lines from the graph's nodes on.
fn graph(holds: &str) -> String {
    let shown = outcome(&program(&format!(
        "{BOUND}; rows = place_rows({ROWS})\n{holds}\n"
    )));
    match shown.find("nodes:\n") {
        Some(at) => shown[at..].to_string(),
        None => shown,
    }
}

/// A column on m3 from a via over `pair`'s outn contact up to the cell's
/// top edge, as a script draws one, and the via: `column` and `foot`.
const COLUMN: &str = "\
[outn] = contacts(pair, net(\"outn\"))
reach = access(\"reach\", outn, layer = \"m2\", side = \"up\")
foot = via(\"foot\", bottom = \"m2\", top = \"m3\", at = reach.landing)
edge = boundary(\"edge\", layer = \"m3\", side = \"top\")
column = segment(\"column\", foot, edge, layer = \"m3\", direction = \"up\")";

/// A strap on m2 from the ground rail's right end, `landing`, to a column
/// beyond it.
const STRAP: &str = "\
pin = route_point(\"strap.pin\", source = \"ground.rail\")
landing = via(\"strap_ground\", bottom = \"m1\", top = \"m2\", at = pin)
beyond = junction(\"beyond\", layer = \"m2\")
segment(\"strap\", landing, beyond, layer = \"m2\", direction = \"right\")";

#[test]
fn the_holds_refuse_their_arguments_in_their_words() {
    for (holds, message) in [
        (
            format!("{COLUMN}\nwithin(outn, bound(loads))"),
            "`item` is the route point `pair.outn.sd.2`: a via or a segment, whose shapes a within \
             holds, or with `points = True` a junction too, whose point it holds",
        ),
        (
            format!("{COLUMN}\nwithin(column, foot)"),
            "`object` is the via `foot`: a rows' object, `bound(row)`, `rail_bound(row)` or \
             `support(pin)`",
        ),
        (
            format!("{STRAP}\nwithin(beyond, bound(ground))"),
            "`item` is the junction `beyond`, which only a within by its points holds, as its \
             shapes are those of the vias and the wires' ends that stand at it: give `points = \
             True`",
        ),
        (
            format!("{COLUMN}\nwithin(column, bound(loads), end = \"top\")"),
            "`end` is \"top\": \"left\" or \"right\", the object's edge that it stands flush with, \
             or None for neither",
        ),
        (
            format!("{COLUMN}\nwithin(column, bound(loads), points = True, end = \"left\")"),
            "`end` is \"left\" and `points` True: a within by its points takes no end, as a point \
             flush with the object's left edge would put half of its item past it",
        ),
        (
            format!("{COLUMN}\nwithin(column, bound(loads), points = True, layers = [\"m3\"])"),
            "`layers` names `m3` and `points` is True: a within by its points names no layers, as \
             it holds no shape whose layer they would choose",
        ),
        (
            format!("{STRAP}\nwithin(landing, rail_bound(ground), layers = [\"m3\"])"),
            "`layers` names m3, where the via `strap_ground` has no shape, its own being on `m1` \
             and `m2`: a within holds an item's own shapes on its layers",
        ),
        (
            format!("{STRAP}\nwithin(landing, rail_bound(ground), layers = [\"m1\", \"m1\"])"),
            "`layers` names m1 twice: each layer once",
        ),
        (
            format!("{STRAP}\nwithin(landing, rail_bound(ground), layers = [\"m9\"])"),
            "`layers` is \"m9\": a metal of gf180mcuD's, `m1`, `m2`, `m3`, `m4` and `m5`",
        ),
        (
            format!(
                "{COLUMN}\nwithin(column, bound(loads), points = True)\nwithin(column, \
                 bound(loads), points = True)"
            ),
            "the name `within(\"column\", \"row.loads\", points = True)`, a within's by its text, \
             is given twice, first at line 8",
        ),
        (
            "rail_bound(pair)".to_string(),
            "the rows place `pair` with no rail: a tap row's rail, of `rail(...)`, or a row of \
             resistors' or of a diode's body has one",
        ),
        (
            "rail_bound(\"pairs\")".to_string(),
            "`row` is the str \"pairs\": a row, as its word gave it; the rows that the script declares \
             are `top`, `loads`, `pair`, `tail` and `ground`",
        ),
        (
            "support(1)".to_string(),
            "`pin` is an int: a pin of the placed rows by its name, a str, or a route point, of \
             `route_point(...)`, `contacts(...)` or `gate(...)`",
        ),
        (
            "support(\"pair.outn.sd.9\")".to_string(),
            "`pin` is \"pair.outn.sd.9\", which is no pin of the placed rows: the nearest is \
             `pair.outn.sd.2`",
        ),
        (
            "support(route_point(\"g\", source = \"ground.rail\"))".to_string(),
            "the rows place no support of the pin `ground.rail`: a tap row's rail stands for \
             itself, `rail_bound(ground)`",
        ),
        (
            "mirrored_fill()\nmirrored_fill()".to_string(),
            "`mirrored_fill` is stated twice, first at line 3",
        ),
        (
            "mirrored_fill(why = \"\")".to_string(),
            "`mirrored_fill` takes no `why`: its keyword is `axis`",
        ),
        (
            "alike([(loads, pair), (pair, tail)])".to_string(),
            "`alike` takes `why = `, which is left out",
        ),
        (
            "alike([\"loads\"], why = \"x\")".to_string(),
            "`gaps` holds a str: a list of gaps, each a tuple of the row above it and the row \
             below it",
        ),
        (
            "alike([(loads, pair)], why = \"x\")".to_string(),
            "alike(('loads', 'pair'), why='x'): name two gaps or more, each by its two rows",
        ),
        (
            "alike([(loads, pair), (loads, tail)], why = \"x\")".to_string(),
            "fixture: alike(('loads', 'pair'), ('loads', 'tail'), why='x'): loads and tail aren't \
             two adjacent rows of one frame, the first above the second",
        ),
        (
            format!("{COLUMN}\nleft_to_right(column, bound(loads), own = 1)"),
            "`own` is an int: True or False",
        ),
        (
            format!("{COLUMN}\nleft_to_right(column, bound(loads), label = \"\")"),
            "`label` is \"\": how the lowering's reasons name the order, a str of one character \
             or more, or None for its name",
        ),
    ] {
        assert_eq!(refusal(&holds), message, "{holds}");
    }
}

#[test]
fn alike_is_refused_before_the_rows_are_placed() {
    let shown = error(&program(&format!(
        "{BOUND}\nalike([(loads, pair), (pair, tail)], why = \"x\")"
    )));
    assert_eq!(
        shown,
        "test.stk.star:3:5: `alike` reads the placed rows: call `place_rows` first"
    );
}

#[test]
fn alike_refuses_a_gap_wider_than_a_pinned_one_that_it_holds_alike() {
    let script = program(&format!(
        "{BOUND}; place_rows({ROWS}, gaps = [exact_gap(loads, pair, 0), least_gap(pair, \
         tail, 3000)])\nalike([(loads, pair), (pair, tail)], why = \"x\")"
    ));
    let shown = error(&script);
    assert!(
        shown.contains("the rows place the gap between `pair` and `tail` 3000 nm apart"),
        "{shown}"
    );
    assert!(
        shown.contains(
            "wider than the gap between `loads` and `pair`, which `alike` holds it alike with, \
             by this call and those that share a gap with it, and the layout pins at"
        ),
        "{shown}"
    );
}

#[test]
fn alike_checks_the_gaps_that_its_calls_join_as_one_set() {
    // A, top to loads, and C, pair to tail, pinned at unlike widths, and B,
    // loads to pair, free and narrower than either: each call alone holds
    // a pinned gap alike with one that can widen to it, but the two hold A
    // and C alike through B, which the lowering can't.
    let rows = format!(
        "{BOUND}; place_rows({ROWS}, gaps = [exact_gap(top, loads, 2000), exact_gap(pair, \
         tail, 3000)])"
    );
    let a_b = "alike([(top, loads), (loads, pair)], why = \"x\")";
    let b_c = "alike([(loads, pair), (pair, tail)], why = \"x\")";
    for alone in [a_b, b_c] {
        let shown = outcome(&program(&format!("{rows}\n{alone}")));
        assert!(shown.starts_with("declarations:"), "{alone}: {shown}");
    }
    let shown = error(&program(&format!("{rows}\n{a_b}\n{b_c}")));
    assert!(
        shown.starts_with(
            "test.stk.star:4:5: `alike` holds the gap between `top` and `loads` and the gap \
             between `pair` and `tail` alike, by this call and those that share a gap with it, \
             but the rows place them 2000 nm and 3000 nm apart, which the layout pins: state \
             both 3000 nm, or each at least that"
        ),
        "{shown}"
    );
}

#[test]
fn a_column_is_held_within_a_rows_bound_by_its_points_and_a_landing_at_a_rails_end() {
    let shown = graph(&format!(
        "{COLUMN}\nwithin(column, bound(loads), points = True)\n{STRAP}\nwithin(landing, \
         rail_bound(ground), end = \"right\", layers = [\"m1\"])"
    ));
    let withins = &shown[shown.find("withins:\n").expect("withins")..];
    assert!(
        withins.starts_with(
            "withins:\n  within(\"column\", \"row.loads\", points = True): column within \
             row.loads, by its points, labelled within(\"column\", \"row.loads\", points = \
             True)\n  within(\"strap_ground\", \"native.ground.rail\", end = \"right\", layers = \
             [\"m1\"]): strap_ground within native.ground.rail, at its right end on m1, \
             labelled within(\"strap_ground\", \"native.ground.rail\", end = \"right\", layers = \
             [\"m1\"])\n"
        ),
        "{withins}"
    );
    // Each within's provenance among the graph's, before the rows'
    // objects that they name, each once.
    for line in [
        "  within(\"column\", \"row.loads\", points = True): test.stk.star:8:5: the hold of \
         `column` within `row.loads`, by its points, as `within` states it\n",
        "  within(\"strap_ground\", \"native.ground.rail\", end = \"right\", layers = [\"m1\"]): \
         test.stk.star:13:5: the hold of `strap_ground` within `native.ground.rail` on m1, \
         flush with its right edge, as `within` states it\n",
        "  row.loads: test.stk.star:2:44: the bound of the row `loads`, as the rows place it\n",
        "  native.ground.rail: test.stk.star:2:166: the rail of the row `ground`, as the rows \
         place it\n",
    ] {
        assert!(shown.contains(line), "{line}\n{shown}");
    }
}

#[test]
fn an_order_of_their_own_shapes_names_a_contacts_support() {
    let shown = graph(&format!(
        "{COLUMN}\nleft_to_right(column, support(\"pair.outp.sd.3\"), own = True)\n\
         top_to_bottom(column, support(\"pair.outp.sd.3\"), layers = [\"m3\"])"
    ));
    for line in [
        "  left_to_right(column, native.pair.outp.sd.3, own = True): column left of \
         native.pair.outp.sd.3, own, labelled \n",
        "  top_to_bottom(column, native.pair.outp.sd.3, layers = [m3]): column above \
         native.pair.outp.sd.3 on m3, labelled \n",
        "  native.pair.outp.sd.3: test.stk.star:2:87: the support of the rows' pin \
         `pair.outp.sd.3`, as the rows place it\n",
    ] {
        assert!(shown.contains(line), "{line}\n{shown}");
    }
}

#[test]
fn an_order_carries_the_label_that_the_script_gives_it_else_none() {
    let shown = graph(&format!(
        "{COLUMN}\nleft_to_right(column, bound(loads), label = \"left_to_right(col, loads)\")\n\
         top_to_bottom(column, bound(tail))"
    ));
    for line in [
        "  left_to_right(column, row.loads): column left of row.loads, labelled \
         left_to_right(col, loads)\n",
        "  top_to_bottom(column, row.tail): column above row.tail, labelled \n",
    ] {
        assert!(shown.contains(line), "{line}\n{shown}");
    }
}

#[test]
fn mirrored_fill_asks_for_fill_mirrored_across_the_middle() {
    assert!(
        graph("mirrored_fill()")
            .contains("top to bottom: asks for fill mirrored across the middle row\n")
    );
    assert!(!graph("").contains("top to bottom"));
}

#[test]
fn alike_is_stated_after_the_vias_cuts() {
    let shown = graph(&format!(
        "alike([(loads, pair), (pair, tail)], why = \"the pair's gaps\")\n\
         {COLUMN}\nvia(\"double\", bottom = \"m3\", top = \"m4\", at = edge, cuts = \"two_x\")"
    ));
    let statements = &shown[shown.find("statements:\n").expect("statements")..];
    assert!(
        statements.starts_with(
            "statements:\n  two cuts along x at [double]\n  alike loads-pair, pair-tail: the \
             pair's gaps\n"
        ),
        "{statements}"
    );
}

/// The DAC's comparator above its arrays, abutting, each array's top
/// plate's pin meeting the comparator's input, and a script's `body` after
/// `place_rows`.
fn dac(body: &str) -> String {
    let mut text = String::from(
        "def layout():\n    comparator = cell(\"comparator\", part(\"XC\"))\n    arrays = \
         cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n    meet(contact_set(comparator, \
         net(\"topp\")), contact_set(left(arrays), net(\"topp\")))\n    \
         meet(contact_set(comparator, net(\"topn\")), contact_set(right(arrays), net(\"topn\")))\n    \
         place_rows([comparator, arrays], gaps = [exact_gap(comparator, arrays, 0)])\n",
    );
    for line in body.lines() {
        text.push_str("    ");
        text.push_str(line);
        text.push('\n');
    }
    text
}

#[test]
fn an_order_names_a_cell_pin_that_only_interface_takes_by_its_support() {
    let pins = "pins = contacts(comparator, net(\"vdd\"))\nj = junction(\"j\", layer = \"m3\")";
    let ret = "return interface(exports = [expose(port(\"vdd\"), pins[0])])";
    let refused = dac_outcome(&dac(&format!("{pins}\nleft_to_right(j, pins[0])\n{ret}")));
    assert!(
        refused.contains(
            "the order `left_to_right(j, comparator.XC.vdd)` names the route point \
             `comparator.XC.vdd`, at the cell's pin `comparator.XC.vdd`, which nothing of the graph meets, so that it is \
             no node of the graph: name the pin's support, `support(\"comparator.XC.vdd\")`, \
             which stands for its route point as the rows place it"
        ),
        "{refused}"
    );
    let shown = dac_outcome(&dac(&format!(
        "{pins}\nleft_to_right(j, support(pins[0]), own = True)\n{ret}"
    )));
    assert!(
        shown.contains(
            "  left_to_right(j, native.comparator.XC.vdd, own = True): j left of \
             native.comparator.XC.vdd, own, labelled \n"
        ),
        "{shown}"
    );
}

#[test]
fn a_distance_of_a_cell_pin_that_only_interface_takes_is_refused_saying_to_route_to_it() {
    let pins = "pins = contacts(comparator, net(\"vdd\"))\nj = junction(\"j\", layer = \"m3\")";
    let ret = "return interface(exports = [expose(port(\"vdd\"), pins[0])])";
    let refused = dac_outcome(&dac(&format!(
        "{pins}\nmax_centre_distance(pins[0], j, 100)\n{ret}"
    )));
    assert!(
        refused.contains(
            "the distance `max_centre_distance(\"comparator.XC.vdd\", \"j\", 100)` holds the route point \
             `comparator.XC.vdd`, at the cell's pin `comparator.XC.vdd`, which nothing of the \
             graph meets, so that it is no node of the graph, and has no point that a distance \
             holds: route to the pin, a segment that ends at it or a via that stands at it, and \
             bound that or the pin"
        ),
        "{refused}"
    );
    // A via that stands at the pin puts it in the graph, which holds it.
    let routed = dac_outcome(&dac(&format!(
        "{pins}\nland(\"vdd_land\", pins[0], top = \"m4\")\nmax_centre_distance(pins[0], j, 100)\n{ret}"
    )));
    assert!(
        routed.contains("comparator.XC.vdd and j at most 100 nm apart"),
        "{routed}"
    );
}
