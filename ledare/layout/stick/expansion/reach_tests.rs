// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of two rows' gate straps, and two rows' contacts, that reach one
//! via (reach.rs) on small diagrams of the fixtures' block, expanded as
//! expand_tests.rs expands them, each row's straps and contacts moved
//! across on the placed rows: which pairs the rule takes, which join keeps
//! the via, and what the graph holds of a pair that reaches; and of
//! contacts, the pairs that the rule excepts, by the block's intents. Each
//! strap's and contact's window is one escape wide, 230 nm on gf180mcuD's
//! m1, where its place is given. The lowering cases draw the pairs on real
//! rows (draw/lowering_cases' reaching_tests.rs and
//! reaching_contacts_tests.rs).

use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing::{Graph, Junction, Segment, node, segment};
use placed_rust_proto::ledare::rows::{Rows, Uncontacted, contact::Kind};
use statements_rust_proto::ledare::{statement, two_cuts};

use super::tests::{closed, expanded_on_edited_facts, expanded_on_edited_rows};

/// A layout of one frame whose columns between the bands' ends are
/// `columns` and whose rows are `rows`: `upper`, the fixtures' MA, over
/// `lower`, its M0, each of whose one gate strap is of "bias", with a tap
/// rail of "vss" below.
fn layout(columns: &str, rows: &str) -> String {
    format!(
        "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower, ground),
{columns}                right_end(upper, lower, ground),
            ],
            rows = [
                upper := row(\"MA\", sd = \"up\"),
{rows}                lower := row(\"M0\", sd = \"down\"),
                ground := rail(\"vss\"),
            ],
        ),
    ],
)
"
    )
}

/// The column of "bias" to the top edge, its pin.
const COLUMN: &str = "                c := column(\"bias\", to = \"top\", pin = True),\n";

/// The track of the wire `wire`.
fn track(wire: &str) -> String {
    format!("                t_bias := track({wire}),\n")
}

/// The upper strap and the lower one, by their names in the placed rows.
const UPPER: &str = "upper.bias.gate.0";
const LOWER: &str = "lower.bias.gate.0";

/// `rows`, with each of the contacts that `at` names, by its name in the
/// placed rows, its window's left edge moved to its place, and where it is
/// a gate strap, its window 230 nm wide, one escape.
fn moved(rows: &mut Rows, at: &[(&str, i64)]) {
    for c in rows.rows.iter_mut().flat_map(|r| r.contacts.iter_mut()) {
        let Some(&(_, x0)) = at.iter().find(|(name, _)| *name == c.name) else {
            continue;
        };
        let gate = c.kind.as_known() == Some(Kind::GATE);
        let rect = c.shape.get_or_insert_default().rect.get_or_insert_default();
        let width = if gate { 230 } else { rect.x1 - rect.x0 };
        rect.x0 = x0;
        rect.x1 = x0 + width;
    }
}

/// `text` expanded with the contacts that `at` names moved ([`moved`]).
fn expanded_at(text: &str, at: &[(&str, i64)]) -> Result<Expanded, Vec<String>> {
    expanded_on_edited_rows(text, |rows| moved(rows, at)).map(|(expanded, _)| expanded)
}

fn graph(expanded: &Expanded) -> &Graph {
    expanded.graph.as_option().expect("a graph")
}

/// The junction named `name` of `graph`, if any.
fn junction<'a>(graph: &'a Graph, name: &str) -> Option<&'a Junction> {
    graph.nodes.iter().find_map(|n| match &n.kind {
        Some(node::Kind::Junction(j)) if j.name == name => Some(&**j),
        _ => None,
    })
}

/// The segment named `name` of `graph`.
fn segment<'a>(graph: &'a Graph, name: &str) -> &'a Segment {
    graph
        .segments
        .iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("no segment {name}"))
}

/// The vias that `graph`'s accesses land on, by their pins.
fn landings(graph: &Graph) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = graph
        .accesses
        .iter()
        .map(|a| (a.pin.clone(), a.landing.clone()))
        .collect();
    found.sort();
    found
}

/// The names of `graph`'s joints' turns.
fn turns(graph: &Graph) -> Vec<String> {
    graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(node::Kind::Junction(j)) if j.joint => Some(j.name.clone()),
            _ => None,
        })
        .collect()
}

/// That `expanded` joins `reaching`'s strap to `keeping`'s via on the wire
/// `wire` by a reach, its escape leaving the strap `up` or down and its
/// piece running right where `right`: the turn marked, the escape to it,
/// the piece from it to the kept via, the keeping strap's access alone on
/// the via, and the reaching one's none.
fn assert_reaches(
    expanded: &Expanded,
    wire: &str,
    keeping: &str,
    reaching: &str,
    up: bool,
    right: bool,
) {
    closed(expanded);
    let graph = graph(expanded);
    let via = format!("{wire}/{keeping}.via");
    let turn = format!("{wire}/{reaching}.turn");
    assert!(
        junction(graph, &turn).is_some_and(|j| j.joint && j.layer == "m1"),
        "the turn {turn} among {:?}",
        turns(graph)
    );
    let escape = segment(graph, &format!("{wire}/{reaching}.escape"));
    let way = |up: bool| {
        if up {
            segment::Direction::UP
        } else {
            segment::Direction::DOWN
        }
    };
    assert_eq!(
        (
            escape.start.as_str(),
            escape.end.as_str(),
            escape.layer.as_str(),
            escape.direction.as_known(),
        ),
        (reaching, turn.as_str(), "m1", Some(way(up)))
    );
    let piece = segment(graph, &format!("{wire}/{reaching}.piece"));
    let along = if right {
        segment::Direction::RIGHT
    } else {
        segment::Direction::LEFT
    };
    assert_eq!(
        (
            piece.start.as_str(),
            piece.end.as_str(),
            piece.layer.as_str(),
            piece.direction.as_known(),
        ),
        (turn.as_str(), via.as_str(), "m1", Some(along))
    );
    let accessed: Vec<(String, String)> = landings(graph)
        .into_iter()
        .filter(|(pin, _)| pin == keeping || pin == reaching)
        .collect();
    assert_eq!(accessed, [(keeping.to_string(), via)]);
    assert!(expanded.apart.is_empty(), "{:?}", expanded.apart);
}

/// The refusal of two straps `most` nm apart across on gf180mcuD's m1,
/// each unmarked, by the wire of "bias" on `t_bias`, which today's rule
/// says.
fn too_near(most: i64, overlap: &str) -> String {
    format!(
        "one of `upper`'s gate straps of \"bias\" and one of `lower`'s gate straps of \
         \"bias\", which the wire of \"bias\" on `t_bias` takes, stand too near across for a \
         via each and not aligned for one via that both share: their vias can stand at most \
         {most} nm apart across, and two vias need 520 nm, as their via1 cuts are 260 nm with \
         260 nm between them; and one via that both share needs their windows to overlap \
         across by 230 nm, the width of its escapes on m1, and {overlap}: put each row's gate \
         straps on a track of its own, and join the two tracks' wires of \"bias\" by the \
         net's column"
    )
}

/// The names of `graph`'s segments on `layer`, in its order.
fn on_layer<'a>(graph: &'a Graph, layer: &str) -> Vec<&'a str> {
    graph
        .segments
        .iter()
        .filter(|s| s.layer == layer)
        .map(|s| s.name.as_str())
        .collect()
}

/// That `expanded`'s run of `wire` keeps `reaching`'s stop, a junction that
/// a distance of 0 holds at its turn, and no order of the turn's; and,
/// where `tail`, ends past it at a tail, else stops there.
fn assert_stop(expanded: &Expanded, wire: &str, reaching: &str, tail: bool) {
    let graph = graph(expanded);
    let stop = format!("{wire}/{reaching}.stop");
    let turn = format!("{wire}/{reaching}.turn");
    assert!(
        junction(graph, &stop).is_some_and(|j| !j.joint && j.layer == "m2"),
        "the stop {stop}"
    );
    let held: Vec<(&str, &str, i64)> = graph
        .distances
        .iter()
        .map(|d| (d.first.as_str(), d.second.as_str(), d.most))
        .collect();
    assert_eq!(held, [(stop.as_str(), turn.as_str(), 0)]);
    assert!(
        graph
            .orders
            .iter()
            .all(|o| !o.items.iter().any(|i| i.ends_with(".turn"))),
        "{:?}",
        graph.orders
    );
    let end = format!("{wire}/{reaching}.tail");
    assert_eq!(junction(graph, &end).is_some(), tail, "the tail {end}");
}

#[test]
fn the_join_that_is_the_wires_last_stop_reaches_the_other_ones_via() {
    // The latch's wire: a column, then both rows' gate straps, 300 nm apart
    // across, under the 520 nm that two vias need. The strap farther from
    // the column, the wire's last stop, reaches the via of the strap nearer
    // it, which keeps its via; the run keeps a stop at the reaching strap,
    // held at its turn, and ends past it at a tail.
    let text = layout(
        COLUMN,
        &track("wire(\"bias\", c, gate(upper, \"bias\"), gate(lower, \"bias\"))"),
    );
    // The lower strap right of the upper one: it reaches up and left.
    let found = expanded_at(&text, &[(UPPER, 0), (LOWER, 300)]).unwrap();
    assert_reaches(&found, "t_bias.bias", UPPER, LOWER, true, false);
    assert_stop(&found, "t_bias.bias", LOWER, true);
    // The run: the column's piece to the kept via, the piece to the stop
    // over the reaching strap, and the piece to the tail past it.
    assert_eq!(
        on_layer(graph(&found), "m2"),
        [
            "t_bias.bias/c-upper.bias.gate.0",
            "t_bias.bias/upper.bias.gate.0-lower.bias.gate.0",
            "t_bias.bias/lower.bias.gate.0-lower.bias.gate.0.tail",
        ]
    );
    // The upper strap right of the lower one: it reaches down and left.
    let found = expanded_at(&text, &[(UPPER, 300), (LOWER, 0)]).unwrap();
    assert_reaches(&found, "t_bias.bias", LOWER, UPPER, false, false);
    assert_stop(&found, "t_bias.bias", UPPER, true);
}

#[test]
fn where_neither_join_is_the_wires_end_the_upper_one_keeps_the_via() {
    // A column on each side of the pair: the wire's run passes over both
    // whichever keeps the via, and the upper one keeps it, as an aligned
    // via is the upper one's.
    let columns = format!("{COLUMN}                d := column(\"bias\", to = \"top\"),\n");
    let text = layout(
        &columns,
        &track("wire(\"bias\", c, gate(upper, \"bias\"), gate(lower, \"bias\"), d)"),
    );
    for (upper, lower, right) in [(0, 300, false), (300, 0, true)] {
        let found = expanded_at(&text, &[(UPPER, upper), (LOWER, lower)]).unwrap();
        assert_reaches(&found, "t_bias.bias", UPPER, LOWER, true, right);
    }
}

#[test]
fn a_wire_of_the_two_joins_alone_reaches_and_its_run_ends_past_the_lower_join() {
    // Both straps are the wire's first and last stops, so the lower one
    // reaches the upper one's via, and the run, from the kept via to the
    // stop over the lower strap, ends past it at a tail: plain, with its pin
    // and with a width of its net, each taken.
    let wire = "wire(\"bias\", gate(upper, \"bias\"), gate(lower, \"bias\")";
    for (options, statements) in [("", ""), (", pin = True", ""), ("", "width")] {
        let mut text = layout("", &track(&format!("{wire}{options})")));
        if statements == "width" {
            text = text.replace(
                "    ],\n)\n",
                "    ],\n    statements = [\n        width([\"bias\"], 400),\n    ],\n)\n",
            );
        }
        for (upper, lower, right) in [(0, 300, false), (300, 0, true)] {
            let found = expanded_at(&text, &[(UPPER, upper), (LOWER, lower)])
                .unwrap_or_else(|e| panic!("{options}{statements}: {e:?}"));
            assert_reaches(&found, "t_bias.bias", UPPER, LOWER, true, right);
            assert_stop(&found, "t_bias.bias", LOWER, true);
            assert_eq!(
                on_layer(graph(&found), "m2").len(),
                2,
                "{options}{statements}: the run"
            );
        }
    }
}

#[test]
fn a_refused_pair_names_a_region_without_a_contact_of_its_rows() {
    // A pair that the rule doesn't take, as two joins whose `cuts` differ
    // aren't, is refused as today, and the refusal names a region that the
    // lower row draws without a contact, with the `.` that keeps it: the
    // region written into the placed rows that the expansion reads
    // (placed.proto's `Row.uncontacted`), as these rows draw none.
    let text = layout(
        "",
        &track(
            "wire(\"bias\", gate(upper, \"bias\", cuts = \"two_x\"), gate(lower, \"bias\", \
             cuts = \"two_y\"))",
        ),
    );
    let refused = expanded_on_edited_rows(&text, |rows| {
        moved(rows, &[(UPPER, 0), (LOWER, 300)]);
        let lower = rows.rows.iter_mut().find(|r| r.name == "lower").unwrap();
        lower.uncontacted.push(Uncontacted {
            net: "x".to_string(),
            left: "M0".to_string(),
            right: "M9".to_string(),
            ..Default::default()
        });
    })
    .err()
    .unwrap_or_default();
    let message = format!(
        "{}; or, as the row `lower` draws a region without a contact, between M0 and M9, of \
         x, which stands its gates nearer: write \".\" there, on it, to draw the row with its \
         contacts and its gates where they were",
        too_near(300, "they don't overlap")
    );
    assert_eq!(refused, [message.as_str(); 2]);
}

#[test]
fn a_wire_to_an_edge_reaches_from_the_join_farther_from_the_edge() {
    // The wire's left end at the cell's edge, its pin there: the stops are
    // the edge and the two straps, so the strap farther from the edge, the
    // wire's last stop, reaches the via of the one nearer it, and the pin is
    // the piece from the edge to that via. The run ends past the reaching
    // strap at a tail.
    let text = layout(
        "",
        &track(
            "wire(\"bias\", gate(upper, \"bias\"), gate(lower, \"bias\"), to = [\"left\"], \
             pin = \"left\")",
        ),
    );
    let found = expanded_at(&text, &[(UPPER, 0), (LOWER, 300)]).unwrap();
    assert_reaches(&found, "t_bias.bias", UPPER, LOWER, true, false);
    assert_stop(&found, "t_bias.bias", LOWER, true);
    let exports: Vec<&str> = graph(&found)
        .exports
        .iter()
        .map(|e| e.segment.as_str())
        .collect();
    assert_eq!(exports, ["t_bias.bias/left-upper.bias.gate.0"]);
}

/// The contacts of `net` of `rows`' row `row`, by their names.
fn contacts_of(rows: &Rows, row: &str, net: &str) -> Vec<String> {
    rows.rows
        .iter()
        .filter(|r| r.name == row)
        .flat_map(|r| &r.contacts)
        .filter(|c| c.kind.as_known() == Some(Kind::SD))
        .filter(|c| c.shape.as_option().is_some_and(|s| s.net == net))
        .map(|c| c.name.clone())
        .collect()
}

#[test]
fn a_contact_of_the_wires_net_between_the_two_keeps_todays_rule() {
    // The fixtures' M3 is diode-connected on "outn", M4's gate is "outn":
    // a wire of "outn" takes both rows' gate straps and M3's drain, whose
    // via and pad on m1 stand where the piece would run between the two.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower, rail_vdd),
                c := column(\"outn\", to = \"top\", pin = True),
                right_end(upper, lower, rail_vdd),
            ],
            rows = [
                upper := row(\"M3\", sd = \"up\"),
                t_outn := track(wire(\"outn\", c, contacts(upper, \"outn\"), gate(upper, \"outn\"), gate(lower, \"outn\"))),
                lower := row(\"M4\", sd = \"down\"),
                rail_vdd := rail(\"vdd\"),
            ],
        ),
    ],
)
";
    let (upper, lower) = ("upper.outn.gate.0", "lower.outn.gate.0");
    let expand = |contact: i64| {
        expanded_on_edited_rows(text, |rows| {
            let drains = contacts_of(rows, "upper", "outn");
            let mut at: Vec<(&str, i64)> = vec![(upper, 0), (lower, 400)];
            at.extend(drains.iter().map(|d| (d.as_str(), contact)));
            moved(rows, &at);
        })
    };
    // The drain between the two straps across: refused at both, as today.
    let refused = expand(200).err().unwrap_or_default();
    let message = "one of `upper`'s gate straps of \"outn\" and one of `lower`'s gate straps of \
                   \"outn\", which the wire of \"outn\" on `t_outn` takes, stand too near \
                   across for a via each and not aligned for one via that both share: their \
                   vias can stand at most 400 nm apart across, and two vias need 520 nm, as \
                   their via1 cuts are 260 nm with 260 nm between them; and one via that both \
                   share needs their windows to overlap across by 230 nm, the width of its \
                   escapes on m1, and they don't overlap: put each row's gate straps on a \
                   track of its own, and join the two tracks' wires of \"outn\" by the net's \
                   column";
    assert_eq!(refused, [message, message], "{refused:#?}");
    // Beyond the pair, the drain is the wire's last stop, and the lower
    // strap, next to the column, is neither end: the upper one keeps.
    let (found, _) = expand(2000).unwrap();
    assert_reaches(&found, "t_outn.outn", upper, lower, true, false);
}

#[test]
fn several_lower_joins_near_one_upper_keep_todays_rule() {
    // Two straps of the row below 300 nm either side of the upper one:
    // each is a candidate of the upper one, which has two, so neither pair
    // reaches, and they are refused at both joins, as today, once for the
    // two written joins.
    let text = layout(
        COLUMN,
        &track("wire(\"bias\", c, gate(upper, \"bias\"), gate(lower, \"bias\"))"),
    );
    let refused = expanded_on_edited_rows(&text, |rows| {
        copies(
            rows,
            &[("upper", 0, 1000), ("lower", 0, 700), ("lower", 1, 1300)],
        );
    })
    .err()
    .unwrap_or_default();
    let message = too_near(300, "they don't overlap");
    assert_eq!(refused, [message.as_str(); 2], "{refused:#?}");
}

/// `rows` with each row's gate strap of "bias" those of `straps`, each its
/// row, its index and its window's left edge, 230 nm wide, each a copy of
/// the row's own strap as placed, as expand_tests' `gates_at` makes them.
fn copies(rows: &mut Rows, straps: &[(&str, usize, i64)]) {
    for row in &mut rows.rows {
        let name = format!("{}.bias.gate.0", row.name);
        let Some(at) = row.contacts.iter().position(|c| c.name == name) else {
            continue;
        };
        let strap = row.contacts.remove(at);
        for &(_, k, x0) in straps.iter().filter(|(r, ..)| *r == row.name) {
            let mut copy = strap.clone();
            copy.name = format!("{}.bias.gate.{k}", row.name);
            let rect = copy
                .shape
                .get_or_insert_default()
                .rect
                .get_or_insert_default();
            rect.x0 = x0;
            rect.x1 = x0 + 230;
            row.contacts.insert(at + k, copy);
        }
    }
}

#[test]
fn a_third_join_beside_a_shared_via_takes_its_own_and_is_neither_refused_nor_recorded() {
    let text = layout(
        COLUMN,
        &track("wire(\"bias\", c, gate(upper, \"bias\"), gate(lower, \"bias\"))"),
    );
    // Two aligned, and a third of the row below 300 nm from them: no
    // candidate of the upper one, whose via the aligned one shares, so it
    // takes a via of its own, as today, which nothing refuses or records.
    let (found, _) = expanded_on_edited_rows(&text, |rows| {
        copies(
            rows,
            &[("upper", 0, 1000), ("lower", 0, 1000), ("lower", 1, 1300)],
        );
    })
    .unwrap();
    closed(&found);
    assert!(turns(graph(&found)).is_empty());
    assert_eq!(
        landings(graph(&found)),
        [
            (
                "lower.bias.gate.0".into(),
                "t_bias.bias/upper.bias.gate.0.via".into()
            ),
            (
                "lower.bias.gate.1".into(),
                "t_bias.bias/lower.bias.gate.1.via".into()
            ),
            (
                "upper.bias.gate.0".into(),
                "t_bias.bias/upper.bias.gate.0.via".into()
            ),
        ]
    );
    assert!(found.apart.is_empty(), "{:?}", found.apart);
    // None aligned: two of the row above, the lower strap 300 nm from the
    // nearer and 700 nm from the farther, past what two vias need and under
    // the hand-off's 750 nm. It reaches the nearer in the first pass,
    // neither of them the wire's end, so the lower one reaches; the second finds no
    // candidate of the farther, as the lower one is taken, and its pair with
    // the farther is neither refused nor recorded, as a pair of a join that
    // shares a via with a third. One pass with the hand-off would give the
    // lower strap two candidates, and refuse both pairs.
    let (found, _) = expanded_on_edited_rows(&text, |rows| {
        copies(
            rows,
            &[("upper", 0, 1000), ("upper", 1, 2000), ("lower", 0, 1300)],
        );
    })
    .unwrap();
    assert_reaches(
        &found,
        "t_bias.bias",
        "upper.bias.gate.0",
        "lower.bias.gate.0",
        true,
        false,
    );
    assert_eq!(
        landings(graph(&found)),
        [
            (
                "upper.bias.gate.0".into(),
                "t_bias.bias/upper.bias.gate.0.via".into()
            ),
            (
                "upper.bias.gate.1".into(),
                "t_bias.bias/upper.bias.gate.1.via".into()
            ),
        ]
    );
    // The run keeps a stop over the lower strap, held at its turn, which
    // holds the farther one, the wire's next stop, beyond it; no tail, as
    // the stop is no end of the wire.
    assert_stop(&found, "t_bias.bias", "lower.bias.gate.0", false);
}

#[test]
fn a_reaching_join_with_a_third_of_the_keeping_ones_row_is_neither_refused_nor_recorded() {
    // The third strap on the keeping strap's row: two of the row above, one
    // 300 nm left of the lower strap and one 3300 nm left of it, past what
    // two vias need. The lower strap, the wire's last stop, reaches the via
    // of the nearer upper one, which keeps it; the reaching strap's pair
    // with the farther, which takes a via of its own, is neither refused nor
    // recorded, as a pair of a join that reaches.
    let text = layout(
        COLUMN,
        &track("wire(\"bias\", c, gate(upper, \"bias\"), gate(lower, \"bias\"))"),
    );
    let (found, _) = expanded_on_edited_rows(&text, |rows| {
        copies(
            rows,
            &[("upper", 0, -2000), ("upper", 1, 1000), ("lower", 0, 1300)],
        );
    })
    .unwrap();
    assert_reaches(
        &found,
        "t_bias.bias",
        "upper.bias.gate.1",
        "lower.bias.gate.0",
        true,
        false,
    );
    assert_eq!(
        landings(graph(&found)),
        [
            (
                "upper.bias.gate.0".into(),
                "t_bias.bias/upper.bias.gate.0.via".into()
            ),
            (
                "upper.bias.gate.1".into(),
                "t_bias.bias/upper.bias.gate.1.via".into()
            ),
        ]
    );
    // The reaching strap is the wire's last stop: its stop, held at its
    // turn, and a tail past it.
    assert_stop(&found, "t_bias.bias", "lower.bias.gate.0", true);
}

#[test]
fn a_column_between_the_joins_or_in_their_brackets_keeps_todays_rule() {
    // Between the two: two groups, which nothing judges as a pair, each
    // with a via of its own, as today.
    let between = layout(
        COLUMN,
        &track("wire(\"bias\", gate(upper, \"bias\"), c, gate(lower, \"bias\"))"),
    );
    let found = expanded_at(&between, &[(UPPER, 0), (LOWER, 300)]).unwrap();
    closed(&found);
    assert!(turns(graph(&found)).is_empty());
    assert_eq!(landings(graph(&found)).len(), 2);
    // In brackets with them: where the column would stand with one via for
    // two isn't said, so refused at both joins, as today.
    let bracketed = layout(
        COLUMN,
        &track("wire(\"bias\", [gate(upper, \"bias\"), gate(lower, \"bias\"), c])"),
    );
    let refused = expanded_at(&bracketed, &[(UPPER, 0), (LOWER, 300)])
        .err()
        .unwrap_or_default();
    let message = too_near(300, "they don't overlap");
    assert_eq!(refused, [message.as_str(); 2]);
}

/// The vias that `expanded`'s statements of two cuts name, with their
/// axis.
fn two_cuts(expanded: &Expanded) -> Vec<(Vec<String>, two_cuts::Axis)> {
    expanded
        .statements
        .iter()
        .filter_map(|s| match &s.kind {
            Some(statement::Kind::TwoCuts(t)) => {
                Some((t.at.clone(), t.along.as_known().expect("an axis")))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn the_shared_via_takes_the_cuts_that_its_joins_state_where_they_agree() {
    let expand = |upper: &str, lower: &str| {
        let text = layout(
            COLUMN,
            &track(&format!(
                "wire(\"bias\", c, gate(upper, \"bias\"{upper}), gate(lower, \"bias\"{lower}))"
            )),
        );
        expanded_at(&text, &[(UPPER, 0), (LOWER, 300)])
    };
    // The lower strap, the wire's last stop, reaches the upper one's via
    // whichever states the cuts, which the kept via takes.
    let kept = "t_bias.bias/upper.bias.gate.0.via".to_string();
    // None states one.
    let found = expand("", "").unwrap();
    assert_reaches(&found, "t_bias.bias", UPPER, LOWER, true, false);
    assert!(two_cuts(&found).is_empty());
    // The reaching join states one, which the kept via takes.
    let found = expand("", ", cuts = \"two_y\"").unwrap();
    assert_reaches(&found, "t_bias.bias", UPPER, LOWER, true, false);
    assert_eq!(two_cuts(&found), [(vec![kept.clone()], two_cuts::Axis::Y)]);
    // The keeping join states one.
    let found = expand(", cuts = \"two_y\"", "").unwrap();
    assert_reaches(&found, "t_bias.bias", UPPER, LOWER, true, false);
    assert_eq!(two_cuts(&found), [(vec![kept.clone()], two_cuts::Axis::Y)]);
    // Both state the same.
    let found = expand(", cuts = \"two_x\"", ", cuts = \"two_x\"").unwrap();
    assert_reaches(&found, "t_bias.bias", UPPER, LOWER, true, false);
    assert_eq!(two_cuts(&found), [(vec![kept], two_cuts::Axis::X)]);
    // They differ: today's refusal at both joins, not one via stated two
    // ways.
    let refused = expand(", cuts = \"two_x\"", ", cuts = \"two_y\"")
        .err()
        .unwrap_or_default();
    let message = too_near(300, "they don't overlap");
    assert_eq!(refused, [message.as_str(); 2]);
}

#[test]
fn joins_on_two_layers_are_no_candidates() {
    // The lower strap on m2 under a wire on m3: no candidate of the upper
    // one, whose escape is on m1, as one via can't stand on two layers'
    // escapes; each takes a via of its own, which nothing judges, as today.
    let text = layout(
        COLUMN,
        &track("wire(\"bias\", c, gate(upper, \"bias\"), gate(lower, \"bias\"), layer = \"m3\")"),
    );
    let (found, _) = expanded_on_edited_rows(&text, |rows| {
        moved(rows, &[(UPPER, 0), (LOWER, 300)]);
        for c in rows.rows.iter_mut().flat_map(|r| r.contacts.iter_mut()) {
            if c.name == LOWER {
                c.shape.get_or_insert_default().layer = "m2".to_string();
            }
        }
    })
    .unwrap();
    closed(&found);
    assert!(turns(graph(&found)).is_empty());
    assert_eq!(landings(graph(&found)).len(), 2);
    assert!(found.apart.is_empty(), "{:?}", found.apart);
}

#[test]
fn a_wider_window_or_a_wire_two_metals_up_keeps_todays_rule() {
    let wire = |options: &str| {
        layout(
            COLUMN,
            &track(&format!(
                "wire(\"bias\", c, gate(upper, \"bias\"), gate(lower, \"bias\"){options})"
            )),
        )
    };
    // The lower strap's window 300 nm wide, more than an escape: its via
    // has more than one place across, which the lowering doesn't choose
    // for a reach. Its points stand 485 - 115 = 370 nm apart at most.
    let refused = expanded_on_edited_rows(&wire(""), |rows| {
        moved(rows, &[(UPPER, 0), (LOWER, 300)]);
        for c in rows.rows.iter_mut().flat_map(|r| r.contacts.iter_mut()) {
            if c.name == LOWER {
                let rect = c.shape.get_or_insert_default().rect.get_or_insert_default();
                rect.x1 = rect.x0 + 300;
            }
        }
    })
    .err()
    .unwrap_or_default();
    let message = too_near(370, "they don't overlap");
    assert_eq!(refused, [message.as_str(); 2], "{refused:#?}");
    // The wire on m3, two metals above the escapes' m1: refused, as today.
    let refused = expanded_at(&wire(", layer = \"m3\""), &[(UPPER, 0), (LOWER, 300)])
        .err()
        .unwrap_or_default();
    assert_eq!(refused.len(), 2, "{refused:#?}");
    assert!(
        refused.iter().all(|r| r.contains("stand too near across")),
        "{refused:#?}"
    );
}

#[test]
fn another_nets_escape_across_the_piece_is_refused_naming_it() {
    // MA's drain of "outp", in the upper row, taken by a wire on a track
    // between the wire of "bias" and the lower row: its escape crosses the
    // track of "bias". Where it stands between the two straps across, it
    // meets the piece by which the lower strap, the wire's last stop,
    // reaches the upper one's via.
    let rows = format!(
        "{}                t_out := track(wire(\"outp\", contacts(upper, \"outp\"), to = \
         [\"right\"])),\n",
        track("wire(\"bias\", c, gate(upper, \"bias\"), gate(lower, \"bias\"))")
    );
    let text = layout(COLUMN, &rows);
    let expand = |drain: i64| {
        expanded_on_edited_rows(&text, |rows| {
            let drains = contacts_of(rows, "upper", "outp");
            let mut at: Vec<(&str, i64)> = vec![(UPPER, 0), (LOWER, 300)];
            at.extend(drains.iter().map(|d| (d.as_str(), drain)));
            moved(rows, &at);
        })
    };
    let refused = expand(150).err().unwrap_or_default();
    let message = "the escape from one of `upper`'s contacts of \"outp\" to the wire of \"outp\" \
                   on `t_out`, on m1, crosses `t_bias` between one of `upper`'s gate straps of \
                   \"bias\" and one of `lower`'s gate straps of \"bias\", which the wire of \
                   \"bias\" on `t_bias` joins on one via by a piece along the track on m1, \
                   t_bias.bias/lower.bias.gate.0.piece, and so meets the piece: order the \
                   tracks so that `t_out` is on `upper`'s side of `t_bias`, or put each row's \
                   gate straps on a track of its own, and join the two tracks' wires of \
                   \"bias\" by the net's column";
    assert_eq!(refused, [message, message], "{refused:#?}");
    // Beyond the pair it meets nothing of the joint.
    let (found, _) = expand(2000).unwrap();
    assert_reaches(&found, "t_bias.bias", UPPER, LOWER, true, false);
}

/// A layout of one frame whose columns between the bands' ends are
/// `columns` and whose rows are `rows`: `upper`, the fixtures' M9, over
/// `lower`, its M0, each of whose one drain's contact is of "tail", their
/// sources and drains facing the tracks between them, with a tap rail of
/// "vss" below. As placed, the upper contact stands 510 nm right of the
/// lower one, under the 520 nm that two vias need.
fn drains(columns: &str, rows: &str) -> String {
    format!(
        "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower, ground),
{columns}                right_end(upper, lower, ground),
            ],
            rows = [
                upper := row(\"M9\", sd = \"down\"),
{rows}                lower := row(\"M0\", sd = \"up\"),
                ground := rail(\"vss\"),
            ],
        ),
    ],
)
"
    )
}

/// The column of "tail" to the top edge, its pin.
const TAIL_COLUMN: &str = "                c := column(\"tail\", to = \"top\", pin = True),\n";

/// The track of the wire `wire` of "tail".
fn tail_track(wire: &str) -> String {
    format!("                t_tail := track({wire}),\n")
}

/// The latch's form of a wire of the two rows' drains: a column, then both
/// rows' contacts.
const DRAINS: &str = "wire(\"tail\", c, contacts(upper, \"tail\"), contacts(lower, \"tail\"))";

/// The upper drain's contact and the lower one's, by their names in the
/// placed rows.
const UPPER_D: &str = "upper.tail.sd.1";
const LOWER_D: &str = "lower.tail.sd.1";

/// The refusal of two contacts of "tail" `most` nm apart across on
/// gf180mcuD's m1, each unmarked, by the wire of "tail" on `t_tail`, which
/// today's rule says.
fn drains_too_near(most: i64) -> String {
    format!(
        "one of `upper`'s contacts of \"tail\" and one of `lower`'s contacts of \"tail\", \
         which the wire of \"tail\" on `t_tail` takes, stand too near across for a via each \
         and not aligned for one via that both share: their vias can stand at most {most} nm \
         apart across, and two vias need 520 nm, as their via1 cuts are 260 nm with 260 nm \
         between them; and one via that both share needs their windows to overlap across by \
         230 nm, the width of its escapes on m1, and they don't overlap: put each row's \
         contacts on a track of its own, and join the two tracks' wires of \"tail\" by the \
         net's column"
    )
}

#[test]
fn two_rows_contacts_that_no_intent_excepts_reach_one_via() {
    // M9's and M0's drains, of no matched group, on "tail", which the block
    // doesn't state resistance-critical: as placed 510 nm apart, and moved
    // 300 nm. The one farther from the column, the wire's last stop,
    // reaches the other's via, which keeps its access, whose envelope is the
    // kept via: as placed the upper one reaches down and left, moved the
    // lower one up and left.
    let text = drains(TAIL_COLUMN, &tail_track(DRAINS));
    let (found, rows) = expanded_on_edited_rows(&text, |_| {}).unwrap();
    let (u, l) = (
        super::tests::window_named(&rows, UPPER_D),
        super::tests::window_named(&rows, LOWER_D),
    );
    assert_eq!((u.x0 - l.x0, u.x1 - u.x0), (510, 230));
    assert_reaches(&found, "t_tail.tail", LOWER_D, UPPER_D, false, false);
    let kept = format!("t_tail.tail/{LOWER_D}.via");
    let envelopes: Vec<(&str, &[String])> = graph(&found)
        .accesses
        .iter()
        .map(|a| (a.pin.as_str(), &a.envelope[..]))
        .collect();
    assert_eq!(envelopes, [(LOWER_D, std::slice::from_ref(&kept))]);
    let found = expanded_at(&text, &[(UPPER_D, 0), (LOWER_D, 300)]).unwrap();
    assert_reaches(&found, "t_tail.tail", UPPER_D, LOWER_D, true, false);
    // A column on each side: neither is the wire's end, and the lower one
    // reaches the upper one's via, as an aligned via is the upper one's.
    let columns = format!("{TAIL_COLUMN}                d := column(\"tail\", to = \"top\"),\n");
    let wire = "wire(\"tail\", c, contacts(upper, \"tail\"), contacts(lower, \"tail\"), d)";
    let found = expanded_at(
        &drains(&columns, &tail_track(wire)),
        &[(UPPER_D, 0), (LOWER_D, 300)],
    )
    .unwrap();
    assert_reaches(&found, "t_tail.tail", UPPER_D, LOWER_D, true, false);
}

#[test]
fn contacts_reach_under_the_hand_off_and_take_a_via_each_from_it_on() {
    // Aligned, one via over both, as today; from the first grid point where
    // their points part to the last under the 750 nm of the hand-off, 520
    // nm and the escapes' metal's 230 nm, a reach, in the first pass under
    // 520 nm and in the second from it; at 750 nm and past it, a via each,
    // recorded, as today.
    let text = drains(TAIL_COLUMN, &tail_track(DRAINS));
    let at = |apart: i64| expanded_at(&text, &[(UPPER_D, 0), (LOWER_D, apart)]).unwrap();
    let found = at(0);
    closed(&found);
    assert!(turns(graph(&found)).is_empty());
    assert_eq!(
        landings(graph(&found)),
        [
            (LOWER_D.to_string(), format!("t_tail.tail/{UPPER_D}.via")),
            (UPPER_D.to_string(), format!("t_tail.tail/{UPPER_D}.via")),
        ]
    );
    for apart in [5, 515, 520, 745] {
        assert_reaches(&at(apart), "t_tail.tail", UPPER_D, LOWER_D, true, false);
    }
    for apart in [750, 755] {
        let found = at(apart);
        closed(&found);
        assert!(turns(graph(&found)).is_empty(), "{apart}");
        assert_eq!(landings(graph(&found)).len(), 2, "{apart}");
        assert_eq!(found.apart.len(), 1, "{apart}");
    }
}

#[test]
fn a_pair_of_contacts_on_a_resistance_critical_net_keeps_todays_rule() {
    // "tail" stated resistance-critical: refused at both joins, as today,
    // whatever the contacts' marks, which these rows don't set.
    let text = drains(TAIL_COLUMN, &tail_track(DRAINS));
    let refused = expanded_on_edited_facts(
        &text,
        |rows| moved(rows, &[(UPPER_D, 0), (LOWER_D, 300)]),
        |facts| {
            facts.resistance_critical.insert("tail".to_string());
        },
    )
    .err()
    .unwrap_or_default();
    let message = drains_too_near(300);
    assert_eq!(refused, [message.as_str(); 2], "{refused:#?}");
}

/// `facts` with a matched group of `members`, which asks nothing more.
fn grouped(facts: &mut stick_frontend::Facts, members: &[&str]) {
    facts.groups.push(stick_frontend::MatchGroup {
        members: members.iter().map(|m| m.to_string()).collect(),
        equal_metal_coverage: false,
        no_unrelated_conductors: false,
        common_centroid: false,
        equal_second_moments: false,
    });
}

#[test]
fn a_pair_of_contacts_one_of_a_matched_groups_device_keeps_todays_rule() {
    // M0, the lower contact's device, of a matched group with MB, and M9
    // of none: refused at both joins, as today, by the group, not by the
    // contacts' marks, which are clear, as a `no_matched_enclosures`
    // statement naming M0 would leave them.
    let text = drains(TAIL_COLUMN, &tail_track(DRAINS));
    for members in [&["M0", "MB"][..], &["M9", "MB"]] {
        let refused = expanded_on_edited_facts(
            &text,
            |rows| {
                moved(rows, &[(UPPER_D, 0), (LOWER_D, 300)]);
                assert!(
                    rows.rows
                        .iter()
                        .flat_map(|r| &r.contacts)
                        .all(|c| !c.matched)
                );
            },
            |facts| grouped(facts, members),
        )
        .err()
        .unwrap_or_default();
        let message = drains_too_near(300);
        assert_eq!(refused, [message.as_str(); 2], "{members:?}: {refused:#?}");
    }
    // A group of another net's devices alone excepts nothing of "tail".
    let (found, _) = expanded_on_edited_facts(
        &text,
        |rows| moved(rows, &[(UPPER_D, 0), (LOWER_D, 300)]),
        |facts| grouped(facts, &["MA", "MB"]),
    )
    .unwrap();
    assert_reaches(&found, "t_tail.tail", UPPER_D, LOWER_D, true, false);
}

#[test]
fn marked_contacts_that_no_intent_excepts_reach_by_their_marked_figure() {
    // Both contacts marked a matched device's, as a device whose other end
    // is on a resistance-critical net has them, though neither device is of
    // a group nor "tail" critical: they reach under the 730 nm that two
    // marked vias need on gf180mcuD, 600 nm apart, which unmarked would take
    // a via each.
    let text = drains(TAIL_COLUMN, &tail_track(DRAINS));
    let (found, _) = expanded_on_edited_rows(&text, |rows| {
        moved(rows, &[(UPPER_D, 0), (LOWER_D, 600)]);
        for c in rows.rows.iter_mut().flat_map(|r| r.contacts.iter_mut()) {
            if c.name == UPPER_D || c.name == LOWER_D {
                c.matched = true;
            }
        }
    })
    .unwrap();
    assert_reaches(&found, "t_tail.tail", UPPER_D, LOWER_D, true, false);
}

#[test]
fn another_nets_escape_across_a_contacts_piece_is_refused_naming_it() {
    // M9's source of "vss", in the upper row, taken by a wire on a track
    // between the wire of "tail" and the lower row: its escape crosses the
    // track of "tail". Where it stands between the two drains across, it
    // meets the piece by which the lower drain, the wire's last stop,
    // reaches the upper one's via.
    let rows = format!(
        "{}                t_vss := track(wire(\"vss\", contacts(upper, \"vss\"), to = \
         [\"right\"])),\n",
        tail_track(DRAINS)
    );
    let text = drains(TAIL_COLUMN, &rows);
    let expand = |source: i64| {
        expanded_at(
            &text,
            &[(UPPER_D, 0), (LOWER_D, 300), ("upper.vss.sd.2", source)],
        )
    };
    let refused = expand(150).err().unwrap_or_default();
    let message = "the escape from one of `upper`'s contacts of \"vss\" to the wire of \"vss\" \
                   on `t_vss`, on m1, crosses `t_tail` between one of `upper`'s contacts of \
                   \"tail\" and one of `lower`'s contacts of \"tail\", which the wire of \
                   \"tail\" on `t_tail` joins on one via by a piece along the track on m1, \
                   t_tail.tail/lower.tail.sd.1.piece, and so meets the piece: order the tracks \
                   so that `t_vss` is on `upper`'s side of `t_tail`, or put each row's contacts \
                   on a track of its own, and join the two tracks' wires of \"tail\" by the \
                   net's column";
    assert_eq!(refused, [message, message], "{refused:#?}");
    // Beyond the pair it meets nothing of the joint.
    let found = expand(2000).unwrap();
    assert_reaches(&found, "t_tail.tail", UPPER_D, LOWER_D, true, false);
}

/// `rows` with each row's drain's contact of "tail" those of `contacts`,
/// each its row, its index and its window's left edge, each a copy of the
/// row's own contact as placed, `<row>.tail.sd.<k>`.
fn drain_copies(rows: &mut Rows, contacts: &[(&str, usize, i64)]) {
    for row in &mut rows.rows {
        let name = format!("{}.tail.sd.1", row.name);
        let Some(at) = row.contacts.iter().position(|c| c.name == name) else {
            continue;
        };
        let contact = row.contacts.remove(at);
        for &(_, k, x0) in contacts.iter().filter(|(r, ..)| *r == row.name) {
            let mut copy = contact.clone();
            copy.name = format!("{}.tail.sd.{k}", row.name);
            let rect = copy
                .shape
                .get_or_insert_default()
                .rect
                .get_or_insert_default();
            rect.x1 = x0 + (rect.x1 - rect.x0);
            rect.x0 = x0;
            row.contacts.insert(at, copy);
        }
    }
}

#[test]
fn a_third_contact_beside_a_reaching_pair_takes_its_own_via_and_several_near_one_keep_todays_rule()
{
    let text = drains(TAIL_COLUMN, &tail_track(DRAINS));
    // Two upper contacts, the lower one 300 nm from the nearer and 700 nm
    // from the farther, past what two vias need: it reaches the nearer,
    // neither of them the wire's end, so the lower one reaches; its pair with
    // the farther, which takes a via of its own, is neither refused nor
    // recorded.
    let (found, _) = expanded_on_edited_rows(&text, |rows| {
        drain_copies(
            rows,
            &[("upper", 1, 1000), ("upper", 2, 2000), ("lower", 1, 1300)],
        );
    })
    .unwrap();
    assert_reaches(&found, "t_tail.tail", UPPER_D, LOWER_D, true, false);
    let accessed: Vec<String> = landings(graph(&found))
        .into_iter()
        .map(|(pin, _)| pin)
        .collect();
    assert_eq!(accessed, ["upper.tail.sd.1", "upper.tail.sd.2"]);
    // Two lower contacts 300 nm either side of the upper one: each is a
    // candidate of the upper one, which has two, so neither pair reaches,
    // refused at both joins, as today, once for the two written joins.
    let refused = expanded_on_edited_rows(&text, |rows| {
        drain_copies(
            rows,
            &[("upper", 1, 1000), ("lower", 1, 700), ("lower", 2, 1300)],
        );
    })
    .err()
    .unwrap_or_default();
    let message = drains_too_near(300);
    assert_eq!(refused, [message.as_str(); 2], "{refused:#?}");
}

#[path = "margin_tests.rs"]
mod margin;
