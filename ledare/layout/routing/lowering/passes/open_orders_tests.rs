// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The orders that the layout states as `stated_orders` gives them, each
//! answer recorded: of each relation, with layers and without, between
//! nodes, segments and objects, and none of an order that names what the
//! graph doesn't hold; and those of them that a pass holds
//! (`held_orders`), each derived from the rule that a completed order
//! holds a statement of its side: completing or not, beside a completed
//! order of the same side or the other, its layers equal, disjoint or a
//! superset, one of the side not own, its label another, and of an order
//! that differs from the statement's by its name. And the pairs whose every
//! relation the differences rule out, each relation with the path that
//! rules it out, derived from the differences given.

#[path = "../testing/request_testing.rs"]
mod request_testing;

use request_testing::graph::pin::NativeArea;
use request_testing::{first, pin, request, segment, via};
use statements_rust_proto::ledare::{Ordered as OrderedMessage, Statement, ordered, statement};

use super::*;

fn order_text(o: &SpatialOrder) -> String {
    let direction = match o.direction.as_known() {
        Some(Direction::LEFT_TO_RIGHT) => "left_to_right",
        Some(Direction::BOTTOM_TO_TOP) => "bottom_to_top",
        Some(Direction::TOP_TO_BOTTOM) => "top_to_bottom",
        _ => "",
    };
    let own = if o.own { "True" } else { "False" };
    format!(
        "{direction} {} [{}] {} {own} [{}]",
        o.items.join(","),
        o.name,
        o.layers.join(","),
        o.label
    )
}

#[test]
fn the_orders_that_the_layout_states_join_the_graphs() {
    let mut m = first("sky130A");
    for (first, second, relation, layers) in [
        ("pa", "w", ordered::Relation::LEFT_OF, &[][..]),
        ("w", "R1.a", ordered::Relation::RIGHT_OF, &["m2"][..]),
        ("v", "row.upper", ordered::Relation::BELOW, &[][..]),
        ("u", "pb", ordered::Relation::ABOVE, &["m1", "m2"][..]),
        ("pa", "nothing", ordered::Relation::BELOW, &[][..]),
    ] {
        m.stated.push(Statement {
            kind: Some(statement::Kind::Ordered(Box::new(OrderedMessage {
                first: first.into(),
                second: second.into(),
                relation: buffa::EnumValue::from(relation),
                layers: layers.iter().map(|l| l.to_string()).collect(),
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    let req = request(&m);
    let objects = req.objects.clone().unwrap_or_default();
    let (graph, used) = stated_orders(&req, &req.graph, &objects);
    let orders: Vec<String> = graph.orders.iter().map(order_text).collect();
    assert_eq!(orders.join("\n"), EXPECTED_ORDERS);
    let used: Vec<String> = used.iter().map(|u| u.to_string()).collect();
    assert_eq!(used.join("\n"), EXPECTED_USED);
    // None stated: the graph as it was.
    let req = request(&first("sky130A"));
    let objects = req.objects.clone().unwrap_or_default();
    let (graph, used) = stated_orders(&req, &req.graph, &objects);
    assert_eq!((graph, used.len()), (req.graph.clone(), 0));
}

/// A graph's order towards `direction` of `items`, on `layers`.
fn spatial_order(
    direction: Direction,
    items: [&str; 2],
    layers: &[&str],
    own: bool,
    label: &str,
    name: &str,
) -> SpatialOrder {
    SpatialOrder {
        direction: EnumValue::from(direction),
        items: items.iter().map(|i| i.to_string()).collect(),
        layers: layers.iter().map(|l| l.to_string()).collect(),
        own,
        label: label.into(),
        name: name.into(),
        ..Default::default()
    }
}

#[test]
fn a_pass_holds_the_stated_orders_that_a_completed_order_holds() {
    use Direction::{BOTTOM_TO_TOP, LEFT_TO_RIGHT, TOP_TO_BOTTOM};
    let mut m = first("sky130A");
    for (first, second, relation, layers) in [
        ("v", "u", ordered::Relation::LEFT_OF, &[][..]),
        ("w", "v", ordered::Relation::BELOW, &["m2"][..]),
    ] {
        m.stated.push(Statement {
            kind: Some(statement::Kind::Ordered(Box::new(OrderedMessage {
                first: first.into(),
                second: second.into(),
                relation: buffa::EnumValue::from(relation),
                layers: layers.iter().map(|l| l.to_string()).collect(),
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    let req = request(&m);
    // The statements as the graph holds them (`spatial`): v left of u,
    // left to right v,u on every layer; and w below v on m2, bottom to
    // top w,v on m2; each of no name, not own. An order of the graph is
    // a statement's where it equals one but for its label (`same_order`).
    // Completing, the pass holds every such order. Drawing, it holds those
    // of them whose side an own order of the graph has: the same pair, the
    // same axis, the same lower item of each two, and the same set of
    // layers, equal, not containing or contained. Each case: the graph's
    // orders, and the places among them of those held completing and
    // drawing.
    let stated_vu = spatial_order(LEFT_TO_RIGHT, ["v", "u"], &[], false, "", "");
    let stated_wv = spatial_order(BOTTOM_TO_TOP, ["w", "v"], &["m2"], false, "", "");
    let cases: Vec<(Vec<SpatialOrder>, &[usize], &[usize])> = vec![
        // The statement alone: no own order holds it in the draw.
        (vec![stated_vu.clone()], &[0], &[]),
        // An own order of the other side, u left of v: its edge (u, v)
        // is not the statement's (v, u).
        (
            vec![
                stated_vu.clone(),
                spatial_order(LEFT_TO_RIGHT, ["u", "v"], &[], true, "", ""),
            ],
            &[0],
            &[],
        ),
        // The statement under a label, which the match leaves out; the
        // own order is of another pair, {v, w}.
        (
            vec![
                spatial_order(LEFT_TO_RIGHT, ["v", "u"], &[], false, "x", ""),
                spatial_order(BOTTOM_TO_TOP, ["v", "w"], &["m2"], true, "", ""),
            ],
            &[0],
            &[],
        ),
        // Top to bottom v,w is w below v: reversed, its edge (w, v) on
        // axis y on {m2}, the statement's side. Held in the draw.
        (
            vec![
                stated_wv.clone(),
                spatial_order(TOP_TO_BOTTOM, ["v", "w"], &["m2"], true, "", ""),
            ],
            &[0],
            &[0],
        ),
        // The same side on {m1}, disjoint from the statement's {m2}.
        (
            vec![
                stated_wv.clone(),
                spatial_order(TOP_TO_BOTTOM, ["v", "w"], &["m1"], true, "", ""),
            ],
            &[0],
            &[],
        ),
        // The same side on {m1, m2}, which contains the statement's {m2}
        // but isn't it: the pass that completed it kept w's and v's own
        // shapes apart on m1 too, not the order that the layout states.
        (
            vec![
                stated_wv.clone(),
                spatial_order(TOP_TO_BOTTOM, ["v", "w"], &["m1", "m2"], true, "", ""),
            ],
            &[0],
            &[],
        ),
        // The statement's side and layers exactly, but not own: an order
        // named as a completed one, which no pass completed, holds
        // nothing. Not the statement either, by its name and its spelling.
        (
            vec![
                stated_wv.clone(),
                spatial_order(
                    TOP_TO_BOTTOM,
                    ["v", "w"],
                    &["m2"],
                    false,
                    "",
                    "completed: w below v",
                ),
            ],
            &[0],
            &[],
        ),
        // An order that differs from the statement's by its name alone
        // is no statement's, so neither pass holds it.
        (
            vec![spatial_order(
                LEFT_TO_RIGHT,
                ["v", "u"],
                &[],
                false,
                "",
                "n",
            )],
            &[],
            &[],
        ),
    ];
    for (orders, completing, drawing) in cases {
        let graph = Graph {
            orders: orders.clone(),
            ..req.graph.clone()
        };
        let at = |places: &[usize]| -> Vec<SpatialOrder> {
            places.iter().map(|&k| orders[k].clone()).collect()
        };
        assert_eq!(
            held_orders(&req, &graph, true),
            at(completing),
            "completing {:?}",
            orders.iter().map(order_text).collect::<Vec<_>>()
        );
        assert_eq!(
            held_orders(&req, &graph, false),
            at(drawing),
            "drawing {:?}",
            orders.iter().map(order_text).collect::<Vec<_>>()
        );
    }
}

// The recorded answers: the graph's orders, its own first, and the
// statements that name what it holds.
const EXPECTED_ORDERS: &str = "top_to_bottom row.upper,w,row.lower []  False []\nleft_to_right pa,w []  False []\nleft_to_right R1.a,w [] m2 False []\nbottom_to_top v,row.upper []  False []\nbottom_to_top pb,u [] m1,m2 False []";
const EXPECTED_USED: &str = "order('pa', 'w', 'left of')\norder('w', 'R1.a', 'right of', layers=('m2',))\norder('v', 'row.upper', 'below')\norder('u', 'pb', 'above', layers=('m1', 'm2'))";

// ---------------------------------------------------------------------------
// The completion's rule, the objective's terms of its choices and their
// images, and the stated orders held among them.

use graph_rust_proto::ledare::routing::segment::Direction as SegmentDirection;
use graph_rust_proto::ledare::routing::{Correspondence, Pair as GraphPair};

/// An order of `items` towards `direction` on `layers`.
fn order(direction: Direction, items: [&str; 2], layers: &[&str]) -> SpatialOrder {
    spatial_order(direction, items, layers, false, "", "")
}

/// A choice's relations by their binaries, `$z.<name>.<k>`.
fn choice(name: &str, options: &[SpatialOrder]) -> Vec<(String, SpatialOrder)> {
    options
        .iter()
        .enumerate()
        .map(|(k, o)| (format!("$z.{name}.{k}"), o.clone()))
        .collect()
}

/// The graph's order of `of`, by name.
fn places(of: &[(&str, usize)]) -> Places {
    Places {
        graph: of.iter().map(|&(n, k)| (n.to_string(), k)).collect(),
        ..Places::default()
    }
}

/// A graph of `segments` with a mirror about x of `pairs`, about `about`.
fn mirrored(pairs: &[(&str, &str)], about: (&str, &str), segments: Vec<Segment>) -> Graph {
    let pair = |(a, b): (&str, &str)| GraphPair {
        first: a.into(),
        second: b.into(),
        ..Default::default()
    };
    Graph {
        segments,
        correspondences: vec![Correspondence {
            name: "mirror".into(),
            pairs: pairs.iter().copied().map(pair).collect(),
            about: buffa::MessageField::some(pair(about)),
            transform: EnumValue::from(Transform::MIRROR_X),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The rows' terms, sorted, so that a case compares them whatever the
/// rows' order.
fn row_terms(rows: &[WideRow]) -> Vec<Vec<(String, i128)>> {
    let mut found: Vec<Vec<(String, i128)>> = rows.iter().map(|r| r.terms.clone()).collect();
    found.sort();
    found
}

fn terms(pairs: &[(&str, i128)]) -> Vec<(String, i128)> {
    pairs.iter().map(|&(n, k)| (n.to_string(), k)).collect()
}

fn sorted(mut ties: Vec<String>) -> Vec<String> {
    ties.sort();
    ties
}

fn strings(of: &[&str]) -> Vec<String> {
    of.iter().map(|s| s.to_string()).collect()
}

#[test]
fn the_irs_rule_offers_every_relation_by_line_first() {
    use Direction::{BOTTOM_TO_TOP, LEFT_TO_RIGHT};
    let found: Vec<(Direction, Vec<String>, String)> = offered(Rule::Rule, "A", "B")
        .into_iter()
        .map(|o| (o.direction.as_known().unwrap(), o.items, o.name))
        .collect();
    assert_eq!(
        found,
        [
            (
                BOTTOM_TO_TOP,
                strings(&["B", "A"]),
                "completed: B below A".into()
            ),
            (
                BOTTOM_TO_TOP,
                strings(&["A", "B"]),
                "completed: A below B".into()
            ),
            (
                LEFT_TO_RIGHT,
                strings(&["A", "B"]),
                "completed: A left of B".into()
            ),
            (
                LEFT_TO_RIGHT,
                strings(&["B", "A"]),
                "completed: B left of A".into()
            ),
        ]
    );
    let mut reversed = offered(Rule::Rule, "A", "B");
    reversed.reverse();
    assert_eq!(offered(Rule::Reversed, "A", "B"), reversed);
}

/// B's image under a mirror about x is D, A's C.
fn mirror_graph() -> Graph {
    mirrored(&[("A", "C"), ("B", "D")], ("A", "C"), Vec::new())
}

#[test]
fn a_choice_and_its_images_prefer_none_and_tie_as_offered() {
    // Each of A and B's four relations is held to its image's, the one of
    // its direction whose sense the mirror gives, by line as it is, left to
    // right turned round; none is preferred, and the tie takes the first as
    // offered.
    let opened = Opened {
        choices: vec![
            choice("ab", &offered(Rule::Rule, "A", "B")),
            choice("cd", &offered(Rule::Rule, "C", "D")),
        ],
        ..Opened::default()
    };
    let at = places(&[("A", 0), ("B", 1), ("C", 2), ("D", 3)]);
    let (rows, ties) = order_terms(&opened, &mirror_graph(), &at, &[]);
    assert_eq!(sorted(ties), strings(&["$z.ab.1", "$z.ab.2", "$z.ab.3"]));
    assert_eq!(
        row_terms(&rows),
        [
            terms(&[("$z.ab.0", 1), ("$z.cd.0", -1)]),
            terms(&[("$z.ab.1", 1), ("$z.cd.1", -1)]),
            terms(&[("$z.ab.2", 1), ("$z.cd.3", -1)]),
            terms(&[("$z.ab.3", 1), ("$z.cd.2", -1)]),
        ]
    );
    // Each row equal, both its bounds 0, and named for its choice's first
    // relation's items, B below A.
    for r in &rows {
        assert_eq!((r.lower, r.upper), (0, Some(0)));
        assert_eq!(
            r.reason,
            "the orders of B and A: as their images' under the picture's symmetry"
        );
        assert_eq!(r.names, strings(&["B", "A"]));
    }
}

#[test]
fn another_rules_choices_hold_alike_by_their_sense() {
    let opened = Opened {
        choices: vec![
            choice("ab", &offered(Rule::Reversed, "A", "B")),
            choice("cd", &offered(Rule::Reversed, "C", "D")),
        ],
        ..Opened::default()
    };
    let at = places(&[("A", 0), ("B", 1), ("C", 2), ("D", 3)]);
    let (rows, ties) = order_terms(&opened, &mirror_graph(), &at, &[]);
    assert_eq!(sorted(ties), strings(&["$z.ab.1", "$z.ab.2", "$z.ab.3"]));
    assert_eq!(
        row_terms(&rows),
        [
            terms(&[("$z.ab.0", 1), ("$z.cd.1", -1)]),
            terms(&[("$z.ab.1", 1), ("$z.cd.0", -1)]),
            terms(&[("$z.ab.2", 1), ("$z.cd.2", -1)]),
            terms(&[("$z.ab.3", 1), ("$z.cd.3", -1)]),
        ]
    );
}

#[test]
fn an_order_of_two_vias_joined_on_a_layer_keeps_their_cuts_apart_alone() {
    // A and B joined on m2 and m3, B and C on m3: an order of A's and B's
    // via2 cuts keeps their cuts apart, not their pads, which are one
    // conductor; B's and C's keeps m2's too. Of two layers, or of none, an
    // order keeps every layer.
    let tech = Tech::new(request_testing::descriptor("gf180mcuD")).expect("the rules");
    let graph = Graph {
        nodes: ["A", "B", "C"]
            .into_iter()
            .map(|n| via(n, "m1", "m3", None, None))
            .collect(),
        segments: vec![
            segment("ab", "m3", "A", "B", SegmentDirection::UP, 400, false),
            segment("bc", "m3", "B", "C", SegmentDirection::UP, 400, false),
            segment("ab2", "m2", "A", "B", SegmentDirection::UP, 400, false),
        ],
        ..Default::default()
    };
    let joined = graph_rows::joined_of(&graph).expect("the graph's joins");
    let lack = |first: &str, first_layer: &str, second: &str, second_layer: &str| Lack {
        first: first.into(),
        first_layer: first_layer.into(),
        second: second.into(),
        second_layer: second_layer.into(),
    };
    let layers = |found: Vec<SpatialOrder>| -> BTreeSet<Vec<String>> {
        found.into_iter().map(|o| o.layers).collect()
    };
    let options = |l: &Lack| order_options(&tech, &joined, l, Rule::Rule).expect("options");
    assert_eq!(
        layers(options(&lack("A", "via2", "B", "via2"))),
        BTreeSet::from([strings(&["via2"])])
    );
    assert_eq!(
        layers(options(&lack("B", "via2", "C", "via2"))),
        BTreeSet::from([strings(&["via2", "m2"])])
    );
    assert_eq!(
        layers(options(&lack("A", "m2", "C", "m2"))),
        BTreeSet::from([strings(&["m2"])])
    );
    for l in [lack("A", "m2", "C", "m3"), lack("A", "", "C", "")] {
        assert_eq!(layers(options(&l)), BTreeSet::from([Vec::new()]));
    }
    // Each relation the rule's, by line first.
    let found = options(&lack("A", "via2", "B", "via2"));
    let offered: Vec<Vec<String>> = offered(Rule::Rule, "A", "B")
        .into_iter()
        .map(|o| o.items)
        .collect();
    assert_eq!(
        found.into_iter().map(|o| o.items).collect::<Vec<_>>(),
        offered
    );
}

/// The relation that the solve takes between A and B, two points free in a
/// box 1000 nm square, kept 100 nm apart by the relations of `rule`, A the
/// earlier in the graph's order, where an objective before the ties costs 1
/// for each relation of `costly`, by its place among the rule's.
fn taken(costly: &[usize], rule: Rule) -> SpatialOrder {
    let mut c = Constraints::new(1, &[], metric::Native);
    let names = ["A.x", "A.y", "B.x", "B.y"];
    for name in names {
        c.add("$zero", name, 0, &format!("{name} from 0"), &[], "")
            .expect("held");
        c.add(name, "$zero", -1000, &format!("{name} up to 1000"), &[], "")
            .expect("held");
    }
    let differences = |o: &SpatialOrder| -> Result<Vec<Wide>, Error> {
        let axis = if o.direction == Direction::BOTTOM_TO_TOP {
            "y"
        } else {
            "x"
        };
        let (low, high) = (&o.items[0], &o.items[1]);
        Ok(vec![Wide::new(
            &format!("{low}.{axis}"),
            &format!("{high}.{axis}"),
            100,
            &labelled(o, 0),
            &[low, high],
        )])
    };
    let given = offered(rule, "A", "B");
    let Completed { opened, .. } =
        open_orders(&mut c, &[], &[given], &differences, 10_000, true, &|_| {
            false
        })
        .expect("opened");
    let (rows, ties) = order_terms(
        &opened,
        &Graph::default(),
        &places(&[("A", 0), ("B", 1)]),
        &[],
    );
    let kept = opened
        .rows
        .iter()
        .chain(&rows)
        .map(|r| r.kept().expect("of 64 bits"))
        .collect();
    c.transient(kept, &opened.binaries(), &[]);
    let options = &opened.choices[0];
    c.objective = Ordered::new();
    for &k in costly {
        c.objective.insert(options[k].0.clone(), 1);
    }
    c.ties = ties;
    c.ties.extend(names.map(String::from));
    let solved: HashMap<String, i128> = c.solve().expect("solved").into_iter().collect();
    let found: Vec<&SpatialOrder> = options
        .iter()
        .filter(|(z, _)| solved[z] > 0)
        .map(|(_, o)| o)
        .collect();
    let [taken] = found[..] else {
        panic!("one relation taken: {found:?}");
    };
    taken.clone()
}

#[test]
fn the_tie_takes_the_first_relation_that_the_terms_before_allow() {
    // A above B, A below B, A left of B, B left of A: where the objective
    // costs the first k, the solve takes the next.
    for (k, relation) in offered(Rule::Rule, "A", "B").iter().enumerate() {
        let costly: Vec<usize> = (0..k).collect();
        assert_eq!(&taken(&costly, Rule::Rule), relation, "costly {k}");
    }
}

#[test]
fn the_rule_reversed_takes_them_the_other_way_round() {
    for (k, relation) in offered(Rule::Rule, "A", "B").iter().rev().enumerate() {
        let costly: Vec<usize> = (0..k).collect();
        assert_eq!(&taken(&costly, Rule::Reversed), relation, "costly {k}");
    }
}

fn run_segment(name: &str, start: &str, end: &str) -> Segment {
    segment(name, "m2", start, end, SegmentDirection::RIGHT, 0, false)
}

/// Every relation between a run, its `first` and `last` segments, and
/// `other`, as the candidates name them: by line by its first, left to
/// right by the end that faces `other`.
fn run_choices(first: &str, last: &str, other: &str, name: &str) -> Vec<(String, SpatialOrder)> {
    use Direction::{BOTTOM_TO_TOP, LEFT_TO_RIGHT};
    choice(
        name,
        &[
            order(BOTTOM_TO_TOP, [first, other], &[]),
            order(BOTTOM_TO_TOP, [other, first], &[]),
            order(LEFT_TO_RIGHT, [last, other], &[]),
            order(LEFT_TO_RIGHT, [other, first], &[]),
        ],
    )
}

#[test]
fn a_runs_choice_is_held_to_its_images_whichever_end_it_names() {
    // R, r0 then r1, mirrored about x onto S, s0 then s1, whose first
    // segment is r1's image; B's image is D. R below B is S below D, B below
    // R D below S, R left of B (r1 left of B) D left of S, and B left of R S
    // left of D (s1 left of D), though r0's own image is s1.
    let runs = vec![
        vec![run_segment("r0", "p0", "p1"), run_segment("r1", "p1", "p2")],
        vec![run_segment("s0", "q0", "q1"), run_segment("s1", "q1", "q2")],
    ];
    let graph = mirrored(
        &[("p0", "q2"), ("p1", "q1"), ("p2", "q0"), ("B", "D")],
        ("B", "D"),
        runs.iter().flatten().cloned().collect(),
    );
    use Direction::{BOTTOM_TO_TOP, LEFT_TO_RIGHT};
    let rb = choice(
        "rb",
        &[
            order(BOTTOM_TO_TOP, ["r0", "B"], &[]),
            order(BOTTOM_TO_TOP, ["B", "r0"], &[]),
            order(LEFT_TO_RIGHT, ["r1", "B"], &[]),
            order(LEFT_TO_RIGHT, ["B", "r0"], &[]),
        ],
    );
    let sd = choice(
        "sd",
        &[
            order(BOTTOM_TO_TOP, ["s0", "D"], &[]),
            order(BOTTOM_TO_TOP, ["D", "s0"], &[]),
            order(LEFT_TO_RIGHT, ["s1", "D"], &[]),
            order(LEFT_TO_RIGHT, ["D", "s0"], &[]),
        ],
    );
    let at = places(&[
        ("r0", 0),
        ("r1", 1),
        ("s0", 2),
        ("s1", 3),
        ("B", 4),
        ("D", 5),
    ]);
    let opened = Opened {
        choices: vec![rb, sd],
        ..Opened::default()
    };
    let (rows, ties) = order_terms(&opened, &graph, &at, &runs);
    assert_eq!(sorted(ties), strings(&["$z.rb.1", "$z.rb.2", "$z.rb.3"]));
    assert_eq!(
        row_terms(&rows),
        [
            terms(&[("$z.rb.0", 1), ("$z.sd.0", -1)]),
            terms(&[("$z.rb.1", 1), ("$z.sd.1", -1)]),
            terms(&[("$z.rb.2", 1), ("$z.sd.3", -1)]),
            terms(&[("$z.rb.3", 1), ("$z.sd.2", -1)]),
        ]
    );
    // Without the runs, r0 and r1 are objects of their own, and the
    // choices aren't each other's images.
    let (rows, _) = order_terms(&opened, &graph, &at, &[]);
    assert!(rows.is_empty());
}

#[test]
fn a_run_mapped_in_part_is_held_to_no_image() {
    // R's middle segment is S's middle one's image, but their ends are no
    // one's: the two choices stay apart, each breaking its own ties.
    let run = |r: &str, p: &str| -> Vec<Segment> {
        (0..3)
            .map(|i| {
                run_segment(
                    &format!("{r}{i}"),
                    &format!("{p}{i}"),
                    &format!("{p}{}", i + 1),
                )
            })
            .collect()
    };
    let runs = vec![run("r", "p"), run("s", "q")];
    let graph = mirrored(
        &[("p1", "q2"), ("p2", "q1"), ("B", "D")],
        ("B", "D"),
        runs.iter().flatten().cloned().collect(),
    );
    let mut named: Vec<(String, usize)> = Vec::new();
    for (k, r) in ["r", "s"].iter().enumerate() {
        for i in 0..3 {
            named.push((format!("{r}{i}"), 3 * k + i));
        }
    }
    named.push(("B".into(), 6));
    named.push(("D".into(), 7));
    let at = Places {
        graph: named.into_iter().collect(),
        ..Places::default()
    };
    let opened = Opened {
        choices: vec![
            run_choices("r0", "r2", "B", "rb"),
            run_choices("s0", "s2", "D", "sd"),
        ],
        ..Opened::default()
    };
    let (rows, ties) = order_terms(&opened, &graph, &at, &runs);
    assert!(rows.is_empty());
    assert_eq!(
        sorted(ties),
        strings(&[
            "$z.rb.1", "$z.rb.2", "$z.rb.3", "$z.sd.1", "$z.sd.2", "$z.sd.3"
        ])
    );
}

/// Two runs of three segments, each by its first's name, as
/// `straight_runs` gives them: right and up.
fn run_ends() -> Ordered<String, Segment> {
    let mut ends = Ordered::new();
    ends.insert(
        "h0".into(),
        segment("h2", "m2", "b", "c", SegmentDirection::RIGHT, 0, false),
    );
    ends.insert(
        "v0".into(),
        segment("v2", "m3", "e", "f", SegmentDirection::UP, 0, false),
    );
    ends
}

#[test]
fn a_run_before_the_other_along_it_is_named_by_its_last() {
    use Direction::{BOTTOM_TO_TOP, LEFT_TO_RIGHT, TOP_TO_BOTTOM};
    for (given, named) in [
        (order(LEFT_TO_RIGHT, ["h0", "y"], &["m2"]), ["h2", "y"]),
        (order(BOTTOM_TO_TOP, ["v0", "y"], &["m2"]), ["v2", "y"]),
        // "Above" spelt the other way round: the run is still below.
        (order(TOP_TO_BOTTOM, ["y", "v0"], &["m2"]), ["y", "v2"]),
    ] {
        let found = facing_end(&given, &run_ends());
        assert_eq!(found.items, strings(&named));
        assert_eq!(
            (found.direction, found.layers),
            (given.direction, given.layers)
        );
    }
}

#[test]
fn otherwise_the_order_is_as_given() {
    use Direction::{BOTTOM_TO_TOP, LEFT_TO_RIGHT, TOP_TO_BOTTOM};
    for given in [
        // After the other: its first faces it.
        order(LEFT_TO_RIGHT, ["y", "h0"], &["m2"]),
        order(TOP_TO_BOTTOM, ["v0", "y"], &["m2"]),
        // Across the run.
        order(BOTTOM_TO_TOP, ["h0", "y"], &["m2"]),
        order(LEFT_TO_RIGHT, ["v0", "y"], &["m2"]),
        // A segment that ends no run of several.
        order(LEFT_TO_RIGHT, ["h1", "y"], &["m2"]),
    ] {
        assert_eq!(facing_end(&given, &run_ends()), given);
    }
}

#[test]
fn its_name_names_the_runs_last_too() {
    let given = spatial_order(
        Direction::LEFT_TO_RIGHT,
        ["h0", "y"],
        &[],
        false,
        "",
        "completed: h0 left of y",
    );
    assert_eq!(
        facing_end(&given, &run_ends()).name,
        "completed: h2 left of y"
    );
}

/// The pair's candidate relations, as `order_candidates` merges them.
const LAYERS: [&str; 3] = ["via1", "m1", "m2"];

fn below(layers: &[&str]) -> SpatialOrder {
    order(Direction::BOTTOM_TO_TOP, ["A", "B"], layers)
}

fn left_of(layers: &[&str]) -> SpatialOrder {
    order(Direction::LEFT_TO_RIGHT, ["A", "B"], layers)
}

/// The pair as the solve's choice, a binary each.
fn opened_pair() -> Opened {
    Opened {
        choices: vec![vec![
            ("$z.below".into(), below(&LAYERS)),
            ("$z.left".into(), left_of(&LAYERS)),
        ]],
        ..Opened::default()
    }
}

#[test]
fn the_same_scope_bars_the_other_relation() {
    // Its layers in another order, and "above" spelt the other way round,
    // are the same order.
    let mut reversed = LAYERS;
    reversed.reverse();
    for own in [
        below(&LAYERS),
        below(&reversed),
        order(Direction::TOP_TO_BOTTOM, ["B", "A"], &LAYERS),
    ] {
        let pair = vec![below(&LAYERS), left_of(&LAYERS)];
        let (rows, late, holding) = holding_orders(
            &opened_pair(),
            std::slice::from_ref(&own),
            &[],
            &[pair],
            true,
        );
        assert_eq!(row_terms(&rows), [terms(&[("$z.left", 1)])]);
        assert!(late.is_empty());
        // The solve holds it by the choice's relation of its side.
        assert_eq!(holding, [Some(below(&LAYERS))]);
        // Each row pins its binary at 0, named by the stated order.
        let why = format!("orders[0]: stated {}", ordered(&own).relation.word());
        for r in &rows {
            assert_eq!((r.lower, r.upper, &r.reason), (0, Some(0), &why));
            assert_eq!(r.names, own.items);
        }
    }
}

#[test]
fn a_choice_is_found_by_either_relations_pair() {
    // Along a straight run, the relation names the run's end that faces
    // the other object, C, and across it the run's first, A: a statement
    // of the one along the run is held at its side.
    let along = order(Direction::LEFT_TO_RIGHT, ["C", "B"], &LAYERS);
    let opened = Opened {
        choices: vec![vec![
            ("$z.below".into(), below(&LAYERS)),
            ("$z.left".into(), along.clone()),
        ]],
        ..Opened::default()
    };
    let (rows, late, holding) = holding_orders(
        &opened,
        std::slice::from_ref(&along),
        &[],
        &[vec![below(&LAYERS), along.clone()]],
        true,
    );
    assert_eq!(row_terms(&rows), [terms(&[("$z.below", 1)])]);
    assert!(late.is_empty());
    assert_eq!(holding, [Some(along)]);
}

#[test]
fn a_resolved_pair_is_found_by_either_relations_pair() {
    // The pair resolved to its relation along the run, C left of B: a
    // statement of the other relation, across the run, stands on its own,
    // and a statement of the resolved one bars nothing, as it holds.
    let along = order(Direction::LEFT_TO_RIGHT, ["C", "B"], &LAYERS);
    let opened = Opened {
        stated: vec![along.clone()],
        ..Opened::default()
    };
    for (own, late) in [
        (below(&LAYERS), vec![below(&LAYERS)]),
        (along.clone(), Vec::new()),
    ] {
        let (rows, found, holding) = holding_orders(
            &opened,
            &[own],
            &[],
            &[vec![below(&LAYERS), along.clone()]],
            true,
        );
        assert!(rows.is_empty());
        assert_eq!(found, late);
        // On its own, or by the relation that the pair resolved to.
        let by = late.first().cloned().unwrap_or_else(|| along.clone());
        assert_eq!(holding, [Some(by)]);
    }
}

#[test]
fn another_scope_stands_on_its_own() {
    for layers in [&["m1"][..], &["via1", "m1", "m2", "m3"][..], &[][..]] {
        let own = below(layers);
        let pair = vec![below(&LAYERS), left_of(&LAYERS)];
        let (rows, late, holding) = holding_orders(
            &opened_pair(),
            std::slice::from_ref(&own),
            &[],
            &[pair],
            true,
        );
        assert!(rows.is_empty());
        assert_eq!(late, std::slice::from_ref(&own));
        assert_eq!(holding, [Some(own)]);
    }
}

#[test]
fn a_pair_resolved_to_another_scope_stands_on_its_own() {
    // Of one relation, stated by the open orders: the statement of another
    // scope stands beside it; of the same, it is that one.
    let opened = Opened {
        stated: vec![below(&LAYERS)],
        ..Opened::default()
    };
    for (own, alone) in [(below(&["m1"]), true), (below(&LAYERS), false)] {
        let (_, late, holding) = holding_orders(
            &opened,
            std::slice::from_ref(&own),
            &[below(&LAYERS)],
            &[],
            true,
        );
        if alone {
            assert_eq!(late, std::slice::from_ref(&own));
            assert_eq!(holding, [Some(own)]);
        } else {
            assert!(late.is_empty());
            assert_eq!(holding, [Some(below(&LAYERS))]);
        }
    }
}

#[test]
fn a_pair_left_open_holds_it_by_nothing() {
    // A pass that decides nothing leaves a pair of several relations open,
    // with no choice: its statement is left as it is open, and held by no
    // order.
    let pair = vec![below(&LAYERS), left_of(&LAYERS)];
    let (rows, late, holding) =
        holding_orders(&Opened::default(), &[below(&LAYERS)], &[], &[pair], false);
    assert!(rows.is_empty() && late.is_empty());
    assert_eq!(holding, [None]);
}

#[test]
fn a_statement_whose_every_relation_is_ruled_out_stands_on_its_own_where_the_pass_chooses() {
    // A candidate that the open orders neither state nor choose: a pair of
    // several relations, or of one (forced), in a pass that chooses, is
    // one whose every relation the differences rule out (`open_orders`),
    // and its statement stands on its own, held by itself, which the solve
    // holds or the pass fails on; a pass that decides nothing leaves it by
    // nothing, as above. The same Opened (nothing stated, no choice) in each:
    // only `choose` and where the candidate is found differ. An
    // implementation that never stood it on its own (the pass dropping
    // the statement), or always, or only for a pair of several relations,
    // fails one of the four.
    let own = below(&LAYERS);
    let pair = vec![below(&LAYERS), left_of(&LAYERS)];
    for (forced, pairs, choose, alone) in [
        (&[][..], &[pair.clone()][..], true, true),
        (&[own.clone()][..], &[][..], true, true),
        (&[][..], &[pair][..], false, false),
        (&[own.clone()][..], &[][..], false, false),
    ] {
        let (rows, late, holding) = holding_orders(
            &Opened::default(),
            std::slice::from_ref(&own),
            forced,
            pairs,
            choose,
        );
        assert!(rows.is_empty());
        if alone {
            assert_eq!(late, std::slice::from_ref(&own), "forced {}", forced.len());
            assert_eq!(holding, [Some(own.clone())]);
        } else {
            assert!(late.is_empty(), "forced {}", forced.len());
            assert_eq!(holding, [None]);
        }
    }
}

#[test]
fn the_draw_pass_holds_by_the_same_order_alone() {
    // By the completion's relation where it is the same order, its pair,
    // side and layers alike; else the statement on its own, where the
    // relation names another element of the run, or none holds it.
    let own = SpatialOrder {
        own: true,
        name: "completed".into(),
        ..below(&LAYERS)
    };
    let along = SpatialOrder {
        own: true,
        ..order(Direction::LEFT_TO_RIGHT, ["C", "B"], &LAYERS)
    };
    let stated = order(Direction::LEFT_TO_RIGHT, ["A", "B"], &LAYERS);
    assert_eq!(
        held_as_drawn(&[
            (below(&LAYERS), Some(own.clone())),
            (stated.clone(), Some(along)),
            (left_of(&LAYERS), None),
        ]),
        [own, stated, left_of(&LAYERS)]
    );
}

/// A pair's relations in the solve where the differences bound one
/// relation and rule another out: B at least 50 nm right of A, so that
/// B left of A drops out, A left of B is relaxed by what is left of its
/// 100 nm, and the relations by line by the most; chosen, or left open by
/// a pass that decides nothing.
#[test]
fn a_pairs_relations_are_relaxed_by_as_little_as_the_differences_allow() {
    let mut found = Vec::new();
    for choose in [true, false] {
        let mut c = Constraints::new(5, &[], metric::Native);
        for name in ["A.x", "A.y", "B.x", "B.y"] {
            c.add("$zero", name, 0, &format!("{name} from 0"), &[], "")
                .expect("held");
        }
        c.add("A.x", "B.x", 50, "B right of A", &[], "")
            .expect("held");
        let differences = |o: &SpatialOrder| -> Result<Vec<Wide>, Error> {
            let axis = if o.direction == Direction::BOTTOM_TO_TOP {
                "y"
            } else {
                "x"
            };
            let (low, high) = (&o.items[0], &o.items[1]);
            Ok(vec![Wide::new(
                &format!("{low}.{axis}"),
                &format!("{high}.{axis}"),
                100,
                &labelled(o, 0),
                &[low, high],
            )])
        };
        let given = offered(Rule::Rule, "A", "B");
        let Completed { opened, .. } =
            open_orders(&mut c, &[], &[given], &differences, 10_000, choose, &|_| {
                false
            })
            .expect("opened");
        let direction = |o: &SpatialOrder| match o.direction.as_known() {
            Some(Direction::BOTTOM_TO_TOP) => "'bottom_to_top'",
            Some(Direction::LEFT_TO_RIGHT) => "'left_to_right'",
            _ => "'top_to_bottom'",
        };
        let items = |names: &[String]| {
            let each: Vec<String> = names.iter().map(|n| ledare_literals::quoted(n)).collect();
            format!("({})", each.join(", "))
        };
        found.push(format!(
            "-- choose {}",
            if choose { "True" } else { "False" }
        ));
        let stated: Vec<String> = opened
            .stated
            .iter()
            .map(|o| format!("({}, {})", direction(o), items(&o.items)))
            .collect();
        found.push(format!("stated [{}]", stated.join(", ")));
        let choices: Vec<String> = opened
            .choices
            .iter()
            .map(|options| {
                let each: Vec<String> = options
                    .iter()
                    .map(|(z, o)| {
                        format!(
                            "({}, {}, {})",
                            ledare_literals::quoted(z),
                            direction(o),
                            items(&o.items)
                        )
                    })
                    .collect();
                format!("[{}]", each.join(", "))
            })
            .collect();
        found.push(format!("choices [{}]", choices.join(", ")));
        for r in &opened.rows {
            let terms: Vec<String> = r
                .terms
                .iter()
                .map(|(n, k)| format!("({}, {k})", ledare_literals::quoted(n)))
                .collect();
            let upper = r.upper.map_or("None".to_string(), |u| u.to_string());
            found.push(format!(
                "row ({}) [{}, {upper}] {} {}",
                terms.join(", "),
                r.lower,
                ledare_literals::quoted(&r.reason),
                items(&r.names)
            ));
        }
    }
    assert_eq!(found.join("\n"), EXPECTED_OPEN);
}

// The recorded answers.
const EXPECTED_OPEN: &str = r#"-- choose True
stated []
choices [[('$binary.order.0.0', 'bottom_to_top', ('B', 'A')), ('$binary.order.0.1', 'bottom_to_top', ('A', 'B')), ('$binary.order.0.2', 'left_to_right', ('A', 'B'))]]
row (('A.y', 1), ('B.y', -1), ('$binary.order.0.0', -2000)) [-1980, None] 'order completed: B below A' ('B', 'A')
row (('B.y', 1), ('A.y', -1), ('$binary.order.0.1', -2000)) [-1980, None] 'order completed: A below B' ('A', 'B')
row (('B.x', 1), ('A.x', -1), ('$binary.order.0.2', -10)) [10, None] 'order completed: A left of B' ('A', 'B')
row (('$binary.order.0.0', 1), ('$binary.order.0.1', 1), ('$binary.order.0.2', 1)) [1, None] 'the orders of B and A: one of the relations that keep them apart' ('B', 'A')
-- choose False
stated []
choices []"#;

#[test]
fn landing_completion_excludes_track_metal_but_keeps_unjoined_pads_and_cuts() {
    let tech = Tech::new(request_testing::descriptor("gf180mcuD")).unwrap();
    let mut graph = Graph {
        nodes: ["T0", "T1", "T2"]
            .into_iter()
            .map(|n| via(n, "m1", "m2", None, None))
            .collect(),
        segments: vec![run_segment("s0", "T0", "T1"), run_segment("s1", "T1", "T2")],
        ..Default::default()
    };
    for n in ["L", "M"] {
        graph
            .nodes
            .push(via(n, "m2", "m3", None, Some(("T0", "T2"))));
    }
    let joined = graph_rows::joined_of(&graph).unwrap();
    for (a, layer_a, b, layer_b, scope) in [
        // Each landing is on the entire track, including its middle via
        // and the other landing. Their m2 pads are the track's own metal.
        ("T0", "via1", "T1", "via1", vec!["via1", "m1"]),
        ("T1", "via1", "T2", "via1", vec!["via1", "m1"]),
        ("L", "via2", "M", "via2", vec!["via2", "m3"]),
        // Nonadjacent end vias have no direct m2 join: do not silently
        // infer that every pair along the track shares its pad identity.
        ("T0", "via1", "T2", "via1", vec!["via1", "m1", "m2"]),
        // Same metal scopes just that layer; mixed layers cannot scope
        // an order to their empty intersection, so the scope stays whole.
        ("L", "m2", "T0", "m2", vec!["m2"]),
        ("L", "m2", "T0", "via1", vec![]),
    ] {
        let lack = Lack {
            first: a.into(),
            first_layer: layer_a.into(),
            second: b.into(),
            second_layer: layer_b.into(),
        };
        let found = order_options(&tech, &joined, &lack, Rule::Rule).unwrap();
        assert_eq!(found.len(), 4); // Two vertical and two horizontal directions.
        for option in found {
            assert_eq!(option.layers, strings(&scope));
        }
    }
}

#[test]
fn a_disconnected_native_piece_gets_a_holder_order_and_unheld_geometry_gets_none() {
    let tech = Tech::new(request_testing::descriptor("gf180mcuD")).unwrap();
    let graph = Graph {
        nodes: vec![
            pin("a", "a", NativeArea::OFF),
            via("w", "m1", "m2", None, None),
        ],
        ..Default::default()
    };
    let mut terminals = Ordered::new();
    terminals.insert(
        "a".into(),
        Shape::new("m1", Rect::new(100, 100, 300, 300), "n"),
    );
    let a = Shape::new("m1", Rect::new(0, 0, 1000, 400), "n");
    let continued = Ordered::new();
    let sources = Ordered::new();
    let held = Ordered::new();
    let pieces = Ordered::new();
    let rail_sides = Ordered::new();
    let one = |a: &Footprint, b: &Footprint| {
        one_conductor(a, b, &continued, &sources, &held, &pieces, &rail_sides)
    };
    let relation = |lack: &Lack| {
        Ok(vec![order(
            Direction::LEFT_TO_RIGHT,
            [&lack.first, &lack.second],
            &["m1"],
        )])
    };
    for (x, owner, expected) in [
        (1000, "piece", false),
        (3000, "piece", true),
        (3000, UNHELD, false),
    ] {
        let base = [
            a.clone(),
            Shape::new("m1", Rect::new(x, 0, x + 400, 2000), "n"),
        ];
        let run = at(
            "run",
            "run",
            &Shape::new("m1", Rect::new(0, 0, 280, 1000), "n"),
            BTreeSet::from(["a".into(), "w".into()]),
        );
        let pad = at(
            "w",
            "w",
            &Shape::new("m1", Rect::new(-200, -200, 200, 200), "n"),
            BTreeSet::from(["w".into()]),
        );
        let joints = proofs::native_joints(
            &tech,
            &graph,
            &terminals,
            &[run, pad.clone()],
            &base,
            &BTreeSet::new(),
        )
        .unwrap();
        let native = [Footprint {
            joins: joints[1].clone(),
            ..placing::fixed(owner, &base[1])
        }];
        let mut cs = Constraints::new(tech.grid(), &[], metric::Native);
        let (forced, choices) = order_candidates(
            &mut cs,
            &[pad],
            &[],
            &native,
            &native,
            &Candidating {
                tech: &tech,
                ways: &Ordered::new(),
                room_ways: &Ordered::new(),
                spaced: &Asked::default(),
                clustered: &Clusters::default(),
                one: &one,
                given: &[],
                relations: &relation,
                rule: Rule::Rule,
                run_ends: &Ordered::new(),
                places: &places(&[("w", 0)]),
                objects: &Ordered::new(),
                extents: &Ordered::new(),
                object_joints: &Ordered::new(),
                widths: &PieceWidths::default(),
                deck: &[],
                vias: &BTreeSet::new(),
                skip_overlapping_netless_bounds: false,
            },
        )
        .unwrap();
        // The touching native piece is joined through a's run; the
        // disconnected one needs the sole offered relation, naming its
        // holder. An order cannot name unheld geometry at any distance.
        assert!(choices.is_empty());
        assert_eq!(
            forced,
            if expected {
                vec![SpatialOrder {
                    own: true,
                    ..order(Direction::LEFT_TO_RIGHT, ["w", "piece"], &["m1"])
                }]
            } else {
                vec![]
            }
        );
    }
}

/// A pad and a native piece of its net that the proof takes as one conductor
/// by a landing's joint alone are apart or meet along y or x, the reversed
/// rule's options the other way round; also where the piece's object names a
/// pinned row, and where only a larger way of the via's cuts comes near. One
/// that shares a joint of its own with the piece is no candidate, nor is one
/// whose object is more than the piece, or one far enough at its largest.
#[test]
fn completion_keeps_a_landing_apart_from_its_nets_other_metal_or_has_them_meet() {
    let tech = Tech::new(request_testing::descriptor("gf180mcuD")).unwrap();
    let continued = Ordered::new();
    let sources = Ordered::new();
    let held = Ordered::new();
    let pieces = Ordered::new();
    let rail_sides = Ordered::new();
    let one = |a: &Footprint, b: &Footprint| {
        one_conductor(a, b, &continued, &sources, &held, &pieces, &rail_sides)
    };
    let relation = |lack: &Lack| {
        Ok(vec![order(
            Direction::LEFT_TO_RIGHT,
            [&lack.first, &lack.second],
            &["m1"],
        )])
    };
    let pad_of = |half: i64| Shape::new("m1", Rect::new(-half, -190, half, 190), "n");
    let strap = Rect::new(500, 0, 1300, 260);
    let mut in_row = placing::fixed("strap", &Shape::new("m1", strap, "n"));
    in_row.y0 = Expr::new("$row.r", -40);
    in_row.y1 = Expr::new("$row.r", 220);
    let whole = placing::fixed("strap", &Shape::new("m1", strap, "n"));
    let wider = placing::fixed(
        "strap",
        &Shape::new("m1", Rect::new(500, 0, 1400, 260), "n"),
    );
    // Each: whether the pad shares a joint of its own with the piece, the
    // piece's object, the pad's half width by one cut and by two, and
    // whether the two are a candidate.
    for (what, own, object, (small, large), found) in [
        ("near", false, &whole, (300, 300), true),
        ("in a pinned row", false, &in_row, (300, 300), true),
        ("near by two cuts alone", false, &whole, (130, 390), true),
        ("joined", true, &whole, (300, 300), false),
        ("of a larger object", false, &wider, (300, 300), false),
        ("far", false, &whole, (130, 130), false),
    ] {
        for rule in [Rule::Rule, Rule::Reversed] {
            let joined = |joins: &[&str]| Footprint {
                joins: joins.iter().map(|j| j.to_string()).collect(),
                ..whole.clone()
            };
            let pad = at("w", "w", &pad_of(small), BTreeSet::from(["w".into()]));
            let mut of = Ordered::new();
            of.insert(Way::One, vec![pad_of(small)]);
            of.insert(Way::X, vec![pad_of(large)]);
            let mut ways = Ordered::new();
            ways.insert("w".to_string(), of);
            let mut extents = Ordered::new();
            extents.insert("strap".to_string(), vec![object.clone()]);
            let mut cs = Constraints::new(tech.grid(), &[("$row.r", 40)], metric::Native);
            // The pad right against the origin across, free by line.
            cs.add("$zero", "w.x", 0, "at the origin", &[], "").unwrap();
            cs.add("w.x", "$zero", 0, "at the origin", &[], "").unwrap();
            let (forced, choices) = order_candidates(
                &mut cs,
                &[pad],
                &[],
                &[joined(&["w"])],
                &[joined(if own { &["w"] } else { &[] })],
                &Candidating {
                    tech: &tech,
                    ways: &ways,
                    room_ways: &Ordered::new(),
                    spaced: &Asked::default(),
                    clustered: &Clusters::default(),
                    one: &one,
                    given: &[],
                    relations: &relation,
                    rule,
                    run_ends: &Ordered::new(),
                    places: &places(&[("w", 0), ("strap", 1)]),
                    objects: &Ordered::new(),
                    extents: &extents,
                    object_joints: &Ordered::new(),
                    widths: &PieceWidths::default(),
                    deck: &[],
                    vias: &BTreeSet::new(),
                    skip_overlapping_netless_bounds: false,
                },
            )
            .unwrap();
            assert!(forced.is_empty(), "{what}");
            let offered: Vec<Vec<(Option<Direction>, bool)>> = choices
                .iter()
                .map(|options| {
                    options
                        .iter()
                        .map(|o| (o.direction.as_known(), o.meets))
                        .collect()
                })
                .collect();
            let mut expected = vec![
                (Some(Direction::LEFT_TO_RIGHT), false),
                (Some(Direction::BOTTOM_TO_TOP), true),
                (Some(Direction::LEFT_TO_RIGHT), true),
            ];
            if rule == Rule::Reversed {
                expected.reverse();
            }
            assert_eq!(
                offered,
                if found { vec![expected] } else { Vec::new() },
                "{what}, {rule:?}"
            );
        }
    }
}

#[test]
fn completion_forces_the_held_old_array_relation_and_leaves_unheld_cuts_alone() {
    let tech = Tech::new(request_testing::descriptor("gf180mcuD")).unwrap();
    let mut base = Vec::new();
    for i in 0..4 {
        for j in 0..4 {
            base.push(placing::fixed(
                "arr",
                &Shape::new(
                    "via1",
                    Rect::new(i * 620, j * 620, i * 620 + 260, j * 620 + 260),
                    "n",
                ),
            ));
        }
    }
    // A 4 x 4 old array spans 4*260+3*360=2120. The routed cut's
    // left edge is 300 nm to its right: ordinary space 260 holds, but
    // array space 360 does not. Offer the one authored left-to-right
    // relation so completion must return it once, against the holder.
    let routed = [placing::fixed(
        "v",
        &Shape::new("via1", Rect::new(2420, 0, 2680, 260), "n"),
    )];
    let mut places = Places::default();
    places.graph.insert("v".into(), 0);
    for held in [true, false] {
        let mut clusters = Clusters::default();
        clusters.gaps.insert("via1".into(), (360, 405));
        if held {
            clusters.before.insert(
                ("v".into(), "via1".into()),
                results::Before {
                    holders: BTreeSet::from(["arr".into()]),
                    crowded: false,
                },
            );
        }
        let relations = |lack: &Lack| {
            Ok(vec![SpatialOrder {
                direction: EnumValue::from(Direction::LEFT_TO_RIGHT),
                items: vec![lack.second.clone(), lack.first.clone()],
                ..Default::default()
            }])
        };
        let mut c = Constraints::new(tech.grid(), &[], metric::Native);
        let (forced, choices) = order_candidates(
            &mut c,
            &routed,
            &[],
            &base,
            &base,
            &Candidating {
                tech: &tech,
                ways: &Ordered::new(),
                room_ways: &Ordered::new(),
                spaced: &Asked::default(),
                clustered: &clusters,
                one: &|_, _| false,
                given: &[],
                relations: &relations,
                rule: Rule::Rule,
                run_ends: &Ordered::new(),
                places: &places,
                objects: &Ordered::new(),
                extents: &Ordered::new(),
                object_joints: &Ordered::new(),
                widths: &PieceWidths::default(),
                deck: &[],
                vias: &BTreeSet::new(),
                skip_overlapping_netless_bounds: false,
            },
        )
        .unwrap();
        assert!(choices.is_empty());
        assert_eq!(
            forced
                .iter()
                .map(|o| (o.direction.as_known().unwrap(), o.items.clone()))
                .collect::<Vec<_>>(),
            if held {
                vec![(Direction::LEFT_TO_RIGHT, vec!["arr".into(), "v".into()])]
            } else {
                vec![]
            }
        );
    }
}

#[test]
fn completion_holds_an_end_pads_room_off_the_grown_plate_whatever_its_net() {
    // A leg's part of a gf180mcuD bottom plate as the decks grow it, of
    // net b, held by `unit`, and a via's room of its end pads on m4, of net
    // b too, below it: 1.14 um below, short of the capacitor's 1.2 um, the
    // completion offers the order that keeps the room from the unit, as it
    // offers one for a via's pad; 1.2 um below, none is needed.
    let tech = Tech::new(request_testing::descriptor("gf180mcuD")).unwrap();
    let part = placing::fixed(
        "unit",
        &Shape::new("m4", Rect::new(2360, -1060, 2640, -600), "b"),
    );
    let mut places = Places::default();
    places.graph.insert("v".into(), 0);
    for (gap, offered) in [(1140, true), (1200, false)] {
        let room = placing::fixed(
            "v",
            &Shape::new(
                "m4",
                Rect::new(2035, -1060 - gap - 550, 2965, -1060 - gap),
                "b",
            ),
        );
        let relations = |lack: &Lack| {
            Ok(vec![SpatialOrder {
                direction: EnumValue::from(Direction::TOP_TO_BOTTOM),
                items: vec![lack.second.clone(), lack.first.clone()],
                ..Default::default()
            }])
        };
        let mut c = Constraints::new(tech.grid(), &[], metric::Native);
        let (forced, choices) = order_candidates(
            &mut c,
            &[],
            &[room],
            &[],
            &[],
            &Candidating {
                tech: &tech,
                ways: &Ordered::new(),
                room_ways: &Ordered::new(),
                spaced: &Asked::default(),
                clustered: &Clusters::default(),
                one: &|_, _| true,
                given: &[],
                relations: &relations,
                rule: Rule::Rule,
                run_ends: &Ordered::new(),
                places: &places,
                objects: &Ordered::new(),
                extents: &Ordered::new(),
                object_joints: &Ordered::new(),
                widths: &PieceWidths::default(),
                deck: &[(part.clone(), 1200)],
                vias: &BTreeSet::from(["v".to_string()]),
                skip_overlapping_netless_bounds: false,
            },
        )
        .unwrap();
        assert!(choices.is_empty());
        let mut named: Vec<Vec<String>> = forced.iter().map(|o| o.items.clone()).collect();
        for items in &mut named {
            items.sort();
        }
        assert_eq!(
            named,
            if offered {
                vec![vec!["unit".to_string(), "v".to_string()]]
            } else {
                vec![]
            },
            "a room {gap} nm below the leg's foot"
        );
    }
}

// The pairs whose every relation the differences rule out (`open_orders`,
// `ruling`), on differences of A, B and two points between them, M and N,
// on a 5 nm grid, each a row in grid steps:
//
//   M.x - B.x >= -30 nm (-6),  A.x - M.x >= -20 (-4): A.x >= B.x - 50
//   N.x - A.x >= -40 (-8),     B.x - N.x >= 0:        B.x >= A.x - 40
//   B.y - A.y >= -10 (-2):     A.y - B.y >= -60 (-12)
//
// Each of the four paths is the only one between its two variables: B.x
// leaves by M alone and A.x by N alone, and every cycle adds up to less
// than nothing (-90 nm across, -70 nm by line). An order of two items
// keeps them 100 nm apart (20 steps); one left to right first holds its
// items' y within 1000 nm, which no difference rules out (A.y - B.y and
// B.y - A.y can each be at least -10 or -60 nm, above -1000).

/// The differences, 5 nm apart, of `ruled_out_case`.
fn ruled_constraints(across: bool, by_line: bool) -> Constraints<metric::Native> {
    let mut c = Constraints::new(5, &[], metric::Native);
    let mut edges: Vec<(&str, &str, i128, &str)> = Vec::new();
    if across {
        edges.extend([
            ("B.x", "M.x", -30, "M at most 30 nm left of B"),
            ("M.x", "A.x", -20, "A at most 20 nm left of M"),
            ("A.x", "N.x", -40, "N at most 40 nm left of A"),
            ("N.x", "B.x", 0, "B at or right of N"),
        ]);
    }
    if by_line {
        edges.extend([
            ("A.y", "B.y", -10, "B at most 10 nm below A"),
            ("B.y", "A.y", -60, "A at most 60 nm below B"),
        ]);
    }
    for (a, b, d, why) in edges {
        c.add(a, b, d, why, &[], "").expect("held");
    }
    c
}

/// An order's differences in `ruled_constraints`: its items 100 nm apart
/// along its axis, after, for one left to right, their y within 1000 nm.
fn ruled_differences(o: &SpatialOrder) -> Result<Vec<Wide>, Error> {
    let (low, high) = (&o.items[0], &o.items[1]);
    let why = labelled(o, 0);
    let along = |axis: &str, nm: i128| {
        Wide::new(
            &format!("{low}.{axis}"),
            &format!("{high}.{axis}"),
            nm,
            &why,
            &[low, high],
        )
    };
    Ok(if o.direction == Direction::LEFT_TO_RIGHT {
        vec![along("y", -1000), along("x", 100)]
    } else {
        vec![along("y", 100)]
    })
}

/// A conflict's row of `terms`, at least `lower` grid steps, of `reason`,
/// naming `names`.
fn ruled_row(terms: &[(&str, i64)], lower: i64, reason: &str, names: &[&str]) -> Row {
    Row {
        terms: terms.iter().map(|&(n, k)| (n.to_string(), k)).collect(),
        lower,
        upper: None,
        reason: reason.into(),
        names: strings(names),
        unit: String::new(),
        source: String::new(),
        enforcement: None,
    }
}

#[test]
fn a_pair_whose_every_relation_the_differences_rule_out_is_reported_with_each_path() {
    use Direction::{BOTTOM_TO_TOP, LEFT_TO_RIGHT};
    // Each relation's row, 100 nm (20 steps), then the path back, which
    // adds up with it to 0 >= its excess: by line 20 - 2 = 18 steps (90
    // nm) and 20 - 12 = 8 (40 nm); across 20 - 6 - 4 = 10 (50 nm) and
    // 20 - 8 + 0 = 12 (60 nm). Across, the y difference comes first and
    // holds, so that the x difference, the second, is the one reported: a
    // conflict of the first would add up to less than nothing.
    let expected: Vec<(SpatialOrder, Vec<Row>, i64)> = vec![
        (
            order_of(BOTTOM_TO_TOP, ["B", "A"], "completed: B below A".into()),
            vec![
                ruled_row(
                    &[("A.y", 1), ("B.y", -1)],
                    20,
                    "order completed: B below A",
                    &["B", "A"],
                ),
                ruled_row(
                    &[("B.y", 1), ("A.y", -1)],
                    -2,
                    "B at most 10 nm below A",
                    &[],
                ),
            ],
            18,
        ),
        (
            order_of(BOTTOM_TO_TOP, ["A", "B"], "completed: A below B".into()),
            vec![
                ruled_row(
                    &[("B.y", 1), ("A.y", -1)],
                    20,
                    "order completed: A below B",
                    &["A", "B"],
                ),
                ruled_row(
                    &[("A.y", 1), ("B.y", -1)],
                    -12,
                    "A at most 60 nm below B",
                    &[],
                ),
            ],
            8,
        ),
        (
            order_of(LEFT_TO_RIGHT, ["A", "B"], "completed: A left of B".into()),
            vec![
                ruled_row(
                    &[("B.x", 1), ("A.x", -1)],
                    20,
                    "order completed: A left of B",
                    &["A", "B"],
                ),
                ruled_row(
                    &[("M.x", 1), ("B.x", -1)],
                    -6,
                    "M at most 30 nm left of B",
                    &[],
                ),
                ruled_row(
                    &[("A.x", 1), ("M.x", -1)],
                    -4,
                    "A at most 20 nm left of M",
                    &[],
                ),
            ],
            10,
        ),
        (
            order_of(LEFT_TO_RIGHT, ["B", "A"], "completed: B left of A".into()),
            vec![
                ruled_row(
                    &[("A.x", 1), ("B.x", -1)],
                    20,
                    "order completed: B left of A",
                    &["B", "A"],
                ),
                ruled_row(
                    &[("N.x", 1), ("A.x", -1)],
                    -8,
                    "N at most 40 nm left of A",
                    &[],
                ),
                ruled_row(&[("B.x", 1), ("N.x", -1)], 0, "B at or right of N", &[]),
            ],
            12,
        ),
    ];
    // A pass that chooses and one that decides nothing report alike: the
    // pair's relations, and their rows only where `explain` asks for them.
    for (choose, explain) in [(true, false), (true, true), (false, true)] {
        let mut c = ruled_constraints(true, true);
        let edges = c.edges.len();
        let asked = |_: &[SpatialOrder]| explain;
        let Completed {
            opened,
            ruled,
            explained,
        } = open_orders(
            &mut c,
            &[],
            &[offered(Rule::Rule, "A", "B")],
            &ruled_differences,
            10_000,
            choose,
            &asked,
        )
        .expect("opened");
        // Nothing stated or chosen: the pair stays the proof's.
        assert!(opened.stated.is_empty() && opened.choices.is_empty() && opened.rows.is_empty());
        let [relations] = &ruled[..] else {
            panic!("one pair ruled out: {ruled:?}");
        };
        let orders: Vec<&SpatialOrder> = expected.iter().map(|(o, _, _)| o).collect();
        assert_eq!(relations.iter().collect::<Vec<_>>(), orders);
        if !explain {
            assert!(explained.is_none(), "{explained:?}");
            continue;
        }
        let found = explained.expect("its rows");
        assert_eq!(found.len(), expected.len());
        for (r, (order, rows, excess)) in found.iter().zip(&expected) {
            assert_eq!(&r.order, order);
            let c = &r.conflict;
            assert_eq!(&c.rows, rows, "{order:?}");
            // Each taken once: their sum is 0 >= the excess, positive.
            assert_eq!(c.factors, Some(vec![BigInt::from(1); rows.len()]));
            assert_eq!(c.excess(), BigInt::from(*excess));
            assert_eq!((c.grid, c.of), (5, i64::try_from(edges).expect("a count")));
            assert!(c.stopped.is_empty() && !c.off_grid && !c.chooses);
        }
    }
}

#[test]
fn a_forced_order_that_the_differences_rule_out_is_reported_through_those_stated_before() {
    use Direction::LEFT_TO_RIGHT;
    // A left of C holds (nothing bounds C.x), so it is stated: C.x - A.x
    // >= 100 nm. Then C left of B, B.x - C.x >= 100, is ruled out by the
    // path from B.x to C.x through it: B.x -> M.x -> A.x -> C.x, -30 - 20
    // + 100 = 50 nm, so that B.x - C.x is at most -50. Its rows, 20 - 6 -
    // 4 + 20 = 30 steps: 0 >= 150 nm. It is reported, not dropped, and
    // not stated.
    let mut c = ruled_constraints(true, false);
    let held = order_of(LEFT_TO_RIGHT, ["A", "C"], "A left of C".into());
    let out = order_of(LEFT_TO_RIGHT, ["C", "B"], "C left of B".into());
    let across = |o: &SpatialOrder| -> Result<Vec<Wide>, Error> {
        let (low, high) = (&o.items[0], &o.items[1]);
        Ok(vec![Wide::new(
            &format!("{low}.x"),
            &format!("{high}.x"),
            100,
            &labelled(o, 0),
            &[low, high],
        )])
    };
    let Completed {
        opened,
        ruled,
        explained,
    } = open_orders(
        &mut c,
        &[held.clone(), out.clone()],
        &[],
        &across,
        10_000,
        true,
        &|_| true,
    )
    .expect("opened");
    assert_eq!(opened.stated, [held]);
    let [relations] = &ruled[..] else {
        panic!("one pair ruled out: {ruled:?}");
    };
    assert_eq!(relations, std::slice::from_ref(&out));
    let found = explained.expect("its rows");
    let [r] = &found[..] else {
        panic!("its one relation: {found:?}");
    };
    assert_eq!(r.order, out);
    assert_eq!(
        r.conflict.rows,
        [
            ruled_row(
                &[("B.x", 1), ("C.x", -1)],
                20,
                "order C left of B",
                &["C", "B"]
            ),
            ruled_row(
                &[("M.x", 1), ("B.x", -1)],
                -6,
                "M at most 30 nm left of B",
                &[]
            ),
            ruled_row(
                &[("A.x", 1), ("M.x", -1)],
                -4,
                "A at most 20 nm left of M",
                &[]
            ),
            ruled_row(
                &[("C.x", 1), ("A.x", -1)],
                20,
                "order A left of C",
                &["A", "C"]
            ),
        ]
    );
    assert_eq!(r.conflict.excess(), BigInt::from(30));
}

#[test]
fn a_pair_with_a_relation_left_is_stated_or_chosen_and_never_reported() {
    use Direction::LEFT_TO_RIGHT;
    // By line alone bounded, both relations by line are ruled out (as in
    // the case above) and both across are left: a choice of the two, not
    // reported. With A.x >= B.x - 50 too, A left of B is ruled out and B
    // left of A, the one left, is stated: not reported either, though
    // three of its four relations are ruled out.
    for (across, chosen) in [(false, 2), (true, 0)] {
        let mut c = ruled_constraints(false, true);
        if across {
            c.add("B.x", "M.x", -30, "M at most 30 nm left of B", &[], "")
                .expect("held");
            c.add("M.x", "A.x", -20, "A at most 20 nm left of M", &[], "")
                .expect("held");
        }
        let Completed {
            opened,
            ruled,
            explained,
        } = open_orders(
            &mut c,
            &[],
            &[offered(Rule::Rule, "A", "B")],
            &ruled_differences,
            10_000,
            true,
            &|_| true,
        )
        .expect("opened");
        assert!(ruled.is_empty() && explained.is_none(), "{ruled:?}");
        let options: Vec<usize> = opened.choices.iter().map(Vec::len).collect();
        if chosen > 0 {
            assert_eq!((options, opened.stated.len()), (vec![chosen], 0));
        } else {
            assert!(options.is_empty());
            assert_eq!(
                opened.stated,
                [order_of(
                    LEFT_TO_RIGHT,
                    ["B", "A"],
                    "completed: B left of A".into()
                )]
            );
        }
    }
}

thread_local! {
    /// What `kept_spaces` reads, each reading counted: an object's spaces
    /// on a layer of the routing's, a pair of an object and a routing
    /// shape, and an object joined to the routing's shapes made.
    static KEPT: std::cell::Cell<(usize, usize, usize)> =
        const { std::cell::Cell::new((0, 0, 0)) };
}

/// Counts an object's spaces read on a layer (`kept_spaces`).
pub(super) fn count_spaces() {
    KEPT.with(|k| k.set((k.get().0 + 1, k.get().1, k.get().2)));
}

/// Counts a pair of an object and a routing shape read (`kept_spaces`).
pub(super) fn count_pair() {
    KEPT.with(|k| k.set((k.get().0, k.get().1 + 1, k.get().2)));
}

/// Counts an object made joined to the routing's shapes (`kept_spaces`).
pub(super) fn count_joined() {
    KEPT.with(|k| k.set((k.get().0, k.get().1, k.get().2 + 1)));
}

/// `Object::space_from` as it read its spaces for each shape: the
/// reference's.
fn space_from_each(o: &Object, layer: &str, net: &str) -> Option<i64> {
    if !o.net.is_empty()
        && o.net == net
        && let Some(&nm) = o.net_spaces.get(layer)
    {
        return Some(nm);
    }
    o.spaces.get(layer).copied()
}

/// [`kept_spaces`] as `order_candidates` read every object against every
/// routing shape, its loop as it was: the reference that it is held to.
fn kept_spaces_of_every_pair<E>(
    objects: &Ordered<String, Object>,
    extents: &Ordered<String, Vec<Footprint>>,
    object_joints: &Ordered<String, BTreeSet<String>>,
    routing: &[Footprint],
    one: &dyn Fn(&Footprint, &Footprint) -> bool,
    mut offer: impl FnMut(&Footprint, &Footprint, i64) -> Result<(), E>,
) -> Result<(), E> {
    for (name, o) in objects.iter() {
        if o.no_layers || o.spaces.iter().all(|(_, &nm)| nm <= 0) {
            continue;
        }
        let Some([object]) = extents.get(name.as_str()).map(Vec::as_slice) else {
            continue;
        };
        for a in routing {
            let Some(space) = space_from_each(o, &a.layer, &a.net) else {
                continue;
            };
            // An object that the route joins, as a cell's pin's metal on a
            // layer that it leaves open is joined to a via that lands on the
            // pin, keeps nothing from it, as the proof takes the two as one
            // conductor; another of the route's net keeps its space.
            let mut joined = object.clone();
            joined.net = o.net.clone();
            if let Some(joints) = object_joints.get(name.as_str()) {
                joined.joins = joints.clone();
            }
            if space > 0 && a.owner != *name && !one(a, &joined) {
                offer(a, object, space)?;
            }
        }
    }
    Ok(())
}

/// What `kept_spaces` is given.
#[derive(Default)]
struct KeptCase {
    objects: Ordered<String, Object>,
    extents: Ordered<String, Vec<Footprint>>,
    object_joints: Ordered<String, BTreeSet<String>>,
    routing: Vec<Footprint>,
    /// The call of `offer`, counted from 0, that fails, if any.
    failing: Option<usize>,
}

type KeptReading = fn(
    &Ordered<String, Object>,
    &Ordered<String, Vec<Footprint>>,
    &Ordered<String, BTreeSet<String>>,
    &[Footprint],
    &dyn Fn(&Footprint, &Footprint) -> bool,
    &mut dyn FnMut(&Footprint, &Footprint, i64) -> Result<(), String>,
) -> Result<(), String>;

/// Each pair that `one` was asked of, with the second's net and joints,
/// each that `offer` was given, with the space, and the answer, of
/// `reading` on `case`.
type KeptRead = (
    Vec<(String, String, String, BTreeSet<String>)>,
    Vec<(String, String, i64)>,
    Result<(), String>,
);

fn kept_read(reading: KeptReading, case: &KeptCase) -> KeptRead {
    let ones = std::cell::RefCell::new(Vec::new());
    let one = |a: &Footprint, b: &Footprint| {
        ones.borrow_mut().push((
            a.owner.clone(),
            b.owner.clone(),
            b.net.clone(),
            b.joins.clone(),
        ));
        let mut h: u64 = 1_469_598_103_934_665_603;
        for byte in [&a.owner, &b.owner, &a.layer]
            .iter()
            .flat_map(|s| s.bytes().chain([0]))
        {
            h = (h ^ u64::from(byte)).wrapping_mul(1_099_511_628_211);
        }
        h.is_multiple_of(3) || a.joins.iter().any(|j| b.joins.contains(j))
    };
    let mut offers = Vec::new();
    let mut offer = |a: &Footprint, b: &Footprint, space: i64| {
        if case.failing == Some(offers.len()) {
            return Err(format!("offer {}", offers.len()));
        }
        offers.push((a.owner.clone(), b.owner.clone(), space));
        Ok(())
    };
    let answer = reading(
        &case.objects,
        &case.extents,
        &case.object_joints,
        &case.routing,
        &one,
        &mut offer,
    );
    (ones.into_inner(), offers, answer)
}

fn kept_new(
    objects: &Ordered<String, Object>,
    extents: &Ordered<String, Vec<Footprint>>,
    object_joints: &Ordered<String, BTreeSet<String>>,
    routing: &[Footprint],
    one: &dyn Fn(&Footprint, &Footprint) -> bool,
    offer: &mut dyn FnMut(&Footprint, &Footprint, i64) -> Result<(), String>,
) -> Result<(), String> {
    kept_spaces(objects, extents, object_joints, routing, one, offer)
}

fn kept_old(
    objects: &Ordered<String, Object>,
    extents: &Ordered<String, Vec<Footprint>>,
    object_joints: &Ordered<String, BTreeSet<String>>,
    routing: &[Footprint],
    one: &dyn Fn(&Footprint, &Footprint) -> bool,
    offer: &mut dyn FnMut(&Footprint, &Footprint, i64) -> Result<(), String>,
) -> Result<(), String> {
    kept_spaces_of_every_pair(objects, extents, object_joints, routing, one, offer)
}

/// A footprint of `owner` fixed at `x` on `layer`, of `net`, joined to
/// `joins`.
fn kept_box(owner: &str, layer: &str, net: &str, x: i64, joins: &[&str]) -> Footprint {
    let mut f = placing::fixed(
        owner,
        &Shape::new(layer, Rect::new(x, 0, x + 100, 100), net),
    );
    f.joins = joins.iter().map(|j| j.to_string()).collect();
    f
}

#[test]
fn the_kept_spaces_are_those_that_reading_every_pair_kept() {
    // Generated objects of spaces by layer and by net, of one footprint, of
    // none and of two, some joined, against routing shapes of their
    // layers, of their nets and of none, some their own; and now and then
    // an offer that fails: each pair that `one` is asked of, with the
    // object as it is joined, each offer, and the answer are the
    // reference's.
    let layers = ["m1", "m2", "m3", "via1"];
    let nets = ["a", "b", ""];
    let mut seed: u64 = 11;
    let mut below = |n: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from((seed >> 33) % u64::try_from(n).unwrap()).unwrap()
    };
    let (mut offered, mut failed) = (0, 0);
    for case_number in 0..500 {
        let mut case = KeptCase::default();
        let n_objects = below(10);
        for k in 0..n_objects {
            let name = format!("o{k}");
            let mut o = Object::of(Rect::new(0, 0, 100, 100));
            o.net = nets[below(3)].to_string();
            o.no_layers = below(10) == 0;
            for _ in 0..below(4) {
                o.spaces
                    .insert(layers[below(4)].to_string(), [-5, 0, 100, 300][below(4)]);
            }
            for _ in 0..below(3) {
                o.net_spaces
                    .insert(layers[below(4)].to_string(), [0, 40, 200][below(3)]);
            }
            let x = i64::try_from(below(10_000)).unwrap();
            let extent = match below(8) {
                0 => Vec::new(),
                1 => vec![kept_box(&name, "m1", "", x, &[]); 2],
                _ => vec![kept_box(&name, layers[below(4)], "", x, &[])],
            };
            case.extents.insert(name.clone(), extent);
            if below(3) == 0 {
                case.object_joints
                    .insert(name.clone(), ["j0".to_string()].into_iter().collect());
            }
            case.objects.insert(name, o);
        }
        for i in 0..below(40) {
            let owner = if n_objects > 0 && below(8) == 0 {
                format!("o{}", below(n_objects))
            } else {
                format!("f{i}")
            };
            let joins: &[&str] = [&[][..], &["j0"][..]][below(2)];
            case.routing.push(kept_box(
                &owner,
                layers[below(4)],
                nets[below(3)],
                i64::try_from(below(10_000)).unwrap(),
                joins,
            ));
        }
        if below(4) == 0 {
            case.failing = Some(below(10));
        }
        let new = kept_read(kept_new, &case);
        let old = kept_read(kept_old, &case);
        offered += new.1.len();
        failed += usize::from(new.2.is_err());
        assert_eq!(new, old, "case {case_number}");
    }
    assert!(offered > 1_000 && failed > 20, "{offered} {failed}");
}

#[test]
fn kept_spaces_reads_each_objects_spaces_once_for_each_layer() {
    // 300 objects that keep 100 nm on m1, of a routing of 40 m1 shapes among
    // 1,000 on 5 layers: each object's spaces are read for each of the 5
    // layers, 1,500 readings where reading every pair read 300,000, each
    // object reads the 40 m1 shapes, and each is joined to the routing's
    // shapes once, where it was for each of the 40 pairs; each pair is
    // offered but the one in three that `one` takes. One more, of the
    // routing's net, keeps 100 nm on m2 from other nets and 0 from its
    // own: it reads the 240 m2 shapes, and is joined for none, as each asks
    // it nothing.
    let mut case = KeptCase::default();
    for k in 0..300 {
        let name = format!("o{k}");
        let mut o = Object::of(Rect::new(0, 0, 100, 100));
        o.spaces.insert("m1".into(), 100);
        case.extents
            .insert(name.clone(), vec![kept_box(&name, "m1", "", -1_000, &[])]);
        case.objects.insert(name, o);
    }
    let mut quiet = Object::of(Rect::new(0, 0, 100, 100));
    quiet.net = "a".into();
    quiet.spaces.insert("m2".into(), 100);
    quiet.net_spaces.insert("m2".into(), 0);
    case.extents.insert(
        "quiet".into(),
        vec![kept_box("quiet", "m2", "", -1_000, &[])],
    );
    case.objects.insert("quiet".into(), quiet);
    let layers = ["m1", "m2", "m3", "m4", "via1"];
    for i in 0..1_000 {
        let layer = if i % 25 == 0 { "m1" } else { layers[1 + i % 4] };
        case.routing
            .push(kept_box(&format!("f{i}"), layer, "a", 0, &[]));
    }
    KEPT.with(|k| k.set((0, 0, 0)));
    let (ones, offers, answer) = kept_read(kept_new, &case);
    let m2 = case.routing.iter().filter(|f| f.layer == "m2").count();
    assert_eq!(m2, 240);
    assert_eq!(
        KEPT.with(std::cell::Cell::get),
        (301 * 5, 300 * 40 + 240, 300)
    );
    assert_eq!(ones.len(), 300 * 40);
    assert!(
        answer.is_ok() && offers.len() > 300 * 20,
        "{}",
        offers.len()
    );
}

#[test]
fn open_orders_evaluates_differences_once_for_forced_and_unique_options() {
    use Direction::LEFT_TO_RIGHT;
    // Set up constraints so A left of B is ruled out, both y-orders are ruled
    // out, leaving B left of A as the sole holding option for pair (A, B),
    // alongside a single forced order A left of C that holds.
    let mut c = ruled_constraints(false, true);
    c.add("B.x", "M.x", -30, "M at most 30 nm left of B", &[], "")
        .expect("held");
    c.add("M.x", "A.x", -20, "A at most 20 nm left of M", &[], "")
        .expect("held");
    let forced_order = order_of(LEFT_TO_RIGHT, ["A", "C"], "forced: A left of C".into());
    let calls = std::cell::Cell::new(0_usize);
    let counted = |o: &SpatialOrder| -> Result<Vec<Wide>, Error> {
        calls.set(calls.get() + 1);
        ruled_differences(o)
    };
    let Completed {
        opened,
        ruled,
        explained,
    } = open_orders(
        &mut c,
        std::slice::from_ref(&forced_order),
        &[offered(Rule::Rule, "A", "B")],
        &counted,
        10_000,
        true,
        &|_| true,
    )
    .expect("opened");
    assert!(ruled.is_empty() && explained.is_none());
    assert!(opened.choices.is_empty());
    assert_eq!(
        opened.stated,
        vec![
            forced_order,
            order_of(LEFT_TO_RIGHT, ["B", "A"], "completed: B left of A".into()),
        ]
    );
    // 1 call for the forced order + 4 calls for the 4 offered relations of
    // (A, B) = 5 total; neither stated order recomputes `differences`.
    assert_eq!(calls.get(), 5);
}

#[test]
fn order_candidates_skips_given_orders_with_empty_or_matching_layers() {
    let tech = Tech::new(request_testing::descriptor("gf180mcuD")).unwrap();
    let a = placing::fixed("a", &Shape::new("m2", Rect::new(0, 0, 200, 200), "n1"));
    let b = placing::fixed("b", &Shape::new("m2", Rect::new(250, 0, 450, 200), "n2"));
    let mut places = Places::default();
    places.graph.insert("a".into(), 0);
    places.graph.insert("b".into(), 0);
    let relations = |lack: &Lack| {
        Ok(vec![SpatialOrder {
            direction: EnumValue::from(Direction::LEFT_TO_RIGHT),
            items: vec![lack.first.clone(), lack.second.clone()],
            layers: vec![lack.first_layer.clone()],
            ..Default::default()
        }])
    };
    for (given, expected_forced) in [
        // Empty layers on a given order with matching item order covers m2.
        (vec![order(Direction::LEFT_TO_RIGHT, ["a", "b"], &[])], 0),
        // Reversed item order does not match ["a", "b"].
        (vec![order(Direction::LEFT_TO_RIGHT, ["b", "a"], &[])], 1),
        // Matching layer m2 covers the m2 lack.
        (
            vec![order(Direction::LEFT_TO_RIGHT, ["a", "b"], &["m1", "m2"])],
            0,
        ),
        // Different layer m3 does not cover the m2 lack.
        (
            vec![order(Direction::LEFT_TO_RIGHT, ["a", "b"], &["m3"])],
            1,
        ),
    ] {
        let mut c = Constraints::new(tech.grid(), &[], metric::Native);
        let (forced, choices) = order_candidates(
            &mut c,
            &[a.clone(), b.clone()],
            &[],
            &[],
            &[],
            &Candidating {
                tech: &tech,
                ways: &Ordered::new(),
                room_ways: &Ordered::new(),
                spaced: &Asked::default(),
                clustered: &Clusters::default(),
                one: &|_, _| false,
                given: &given,
                relations: &relations,
                rule: Rule::Rule,
                run_ends: &Ordered::new(),
                places: &places,
                objects: &Ordered::new(),
                extents: &Ordered::new(),
                object_joints: &Ordered::new(),
                widths: &PieceWidths::default(),
                deck: &[],
                vias: &BTreeSet::new(),
                skip_overlapping_netless_bounds: false,
            },
        )
        .expect("candidates");
        assert!(choices.is_empty());
        assert_eq!(forced.len(), expected_forced, "given={given:?}");
    }
}

#[test]
fn opposing_rail_straps_need_no_order_while_same_side_straps_still_do() {
    // Three vertical m1 straps landing on one default-height (360 nm) tap
    // rail: top1 and top2 enter from above, bot enters from below.
    // order_candidates must offer no order between opposing straps (top1/bot
    // or top2/bot) while still offering an order to keep the two same-side
    // straps (top1/top2) apart by m1 min_space.
    use request_testing::graph::segment::Direction::{DOWN, UP};
    use request_testing::{junction, rail_rows};
    let mut m = first("gf180mcuD");
    rail_rows(&mut m, -180, 180);
    let req = request(&m);
    let tech = Tech::new(request_testing::descriptor("gf180mcuD")).unwrap();
    let rail_rect = Rect::new(-1000, -180, 1000, 180);
    let graph = Graph {
        nodes: vec![
            pin("r_top1", "tap.rail", NativeArea::OFF),
            pin("r_top2", "tap.rail", NativeArea::OFF),
            pin("r_bot", "tap.rail", NativeArea::OFF),
            junction("j_top1", "m1", false),
            junction("j_top2", "m1", false),
            junction("j_bot", "m1", false),
        ],
        ..Default::default()
    };
    let mut terminals = Ordered::new();
    let mut sources = Ordered::new();
    for p in ["r_top1", "r_top2", "r_bot"] {
        terminals.insert(p.into(), Shape::new("m1", rail_rect, "vss"));
        sources.insert(p.into(), "tap.rail".into());
    }
    let runs = vec![
        vec![segment("top1", "m1", "j_top1", "r_top1", DOWN, 240, false)],
        vec![segment("top2", "m1", "j_top2", "r_top2", DOWN, 240, false)],
        vec![segment("bot", "m1", "j_bot", "r_bot", UP, 240, false)],
    ];
    let rail_sides = proofs::rail_sides(&req, &graph, &runs, &terminals, &sources, &tech);
    let none = Ordered::new();
    let held = Ordered::new();
    let pieces = proofs::pin_pieces(&terminals, &[Shape::new("m1", rail_rect, "vss")], &[]).0;
    let one = |a: &Footprint, b: &Footprint| {
        one_conductor(a, b, &none, &sources, &held, &pieces, &rail_sides)
    };
    let relation = |lack: &Lack| {
        Ok(vec![order(
            Direction::LEFT_TO_RIGHT,
            [&lack.first, &lack.second],
            &["m1"],
        )])
    };
    let footprints = [
        at(
            "top1",
            "top1",
            &Shape::new("m1", Rect::new(0, -60, 240, 800), "vss"),
            BTreeSet::from(["r_top1".into(), "j_top1".into()]),
        ),
        at(
            "top2",
            "top2",
            &Shape::new("m1", Rect::new(100, -60, 340, 800), "vss"),
            BTreeSet::from(["r_top2".into(), "j_top2".into()]),
        ),
        at(
            "bot",
            "bot",
            &Shape::new("m1", Rect::new(0, -800, 240, 60), "vss"),
            BTreeSet::from(["r_bot".into(), "j_bot".into()]),
        ),
    ];
    let mut cs = Constraints::new(tech.grid(), &[], metric::Native);
    let (forced, choices) = order_candidates(
        &mut cs,
        &footprints,
        &[],
        &[],
        &[],
        &Candidating {
            tech: &tech,
            ways: &Ordered::new(),
            room_ways: &Ordered::new(),
            spaced: &Asked::default(),
            clustered: &Clusters::default(),
            one: &one,
            given: &[],
            relations: &relation,
            rule: Rule::Rule,
            run_ends: &Ordered::new(),
            places: &places(&[("top1", 0), ("top2", 1), ("bot", 2)]),
            objects: &Ordered::new(),
            extents: &Ordered::new(),
            object_joints: &Ordered::new(),
            widths: &PieceWidths::default(),
            deck: &[],
            vias: &BTreeSet::new(),
            skip_overlapping_netless_bounds: false,
        },
    )
    .unwrap();
    assert!(choices.is_empty());
    assert_eq!(
        forced,
        vec![SpatialOrder {
            own: true,
            ..order(Direction::LEFT_TO_RIGHT, ["top1", "top2"], &["m1"])
        }]
    );
}

#[test]
fn thin_cell_rail_below_wide_metal_space_keeps_opposing_straps_ordered() {
    // Reproduces the sky130A m1.3a attached-edge counterexample: a 230 nm
    // horizontal cell rail (< 280 nm m1 wide_space) with opposing straps
    // (0, 10, 220, 880) and (355, -800, 495, 140) (135 nm horizontal gap,
    // overlapping in y). order_candidates must retain a separation order
    // instead of exempting the pair.
    use request_testing::graph::segment::Direction::{DOWN, UP};
    use request_testing::{junction, rail_rows};
    let mut m = first("sky130A");
    rail_rows(&mut m, 0, 230);
    let req = request(&m);
    let tech = Tech::new(request_testing::descriptor("sky130A")).unwrap();
    let rail_rect = Rect::new(0, 0, 1000, 230);
    let graph = Graph {
        nodes: vec![
            pin("r_top", "tap.rail", NativeArea::OFF),
            pin("r_bot", "tap.rail", NativeArea::OFF),
            junction("j_top", "m1", false),
            junction("j_bot", "m1", false),
        ],
        ..Default::default()
    };
    let mut terminals = Ordered::new();
    let mut sources = Ordered::new();
    for p in ["r_top", "r_bot"] {
        terminals.insert(p.into(), Shape::new("m1", rail_rect, "vss"));
        sources.insert(p.into(), "tap.rail".into());
    }
    let runs = vec![
        vec![segment("top", "m1", "j_top", "r_top", DOWN, 220, false)],
        vec![segment("bot", "m1", "j_bot", "r_bot", UP, 140, false)],
    ];
    let rail_sides = proofs::rail_sides(&req, &graph, &runs, &terminals, &sources, &tech);
    assert!(rail_sides.is_empty());
    let none = Ordered::new();
    let held = Ordered::new();
    let pieces = proofs::pin_pieces(&terminals, &[Shape::new("m1", rail_rect, "vss")], &[]).0;
    let one = |a: &Footprint, b: &Footprint| {
        one_conductor(a, b, &none, &sources, &held, &pieces, &rail_sides)
    };
    let relation = |lack: &Lack| {
        Ok(vec![order(
            Direction::LEFT_TO_RIGHT,
            [&lack.first, &lack.second],
            &["m1"],
        )])
    };
    let footprints = [
        at(
            "top",
            "top",
            &Shape::new("m1", Rect::new(0, 10, 220, 880), "vss"),
            BTreeSet::from(["r_top".into(), "j_top".into()]),
        ),
        at(
            "bot",
            "bot",
            &Shape::new("m1", Rect::new(355, -800, 495, 140), "vss"),
            BTreeSet::from(["r_bot".into(), "j_bot".into()]),
        ),
    ];
    let mut cs = Constraints::new(tech.grid(), &[], metric::Native);
    let (forced, choices) = order_candidates(
        &mut cs,
        &footprints,
        &[],
        &[],
        &[],
        &Candidating {
            tech: &tech,
            ways: &Ordered::new(),
            room_ways: &Ordered::new(),
            spaced: &Asked::default(),
            clustered: &Clusters::default(),
            one: &one,
            given: &[],
            relations: &relation,
            rule: Rule::Rule,
            run_ends: &Ordered::new(),
            places: &places(&[("top", 0), ("bot", 1)]),
            objects: &Ordered::new(),
            extents: &Ordered::new(),
            object_joints: &Ordered::new(),
            widths: &PieceWidths::default(),
            deck: &[],
            vias: &BTreeSet::new(),
            skip_overlapping_netless_bounds: false,
        },
    )
    .unwrap();
    assert!(choices.is_empty());
    assert_eq!(
        forced,
        vec![SpatialOrder {
            own: true,
            ..order(Direction::LEFT_TO_RIGHT, ["top", "bot"], &["m1"])
        }]
    );
}

#[test]
fn open_orders_with_captures_choice_bounds_before_held_open_bars_options() {
    // Pinning a matching order in `held` bars the choice's other option in
    // `held_open`, but `Opened.choice_bounds` is captured by `open_orders_with`
    // from the discovery problem beforehand so pinning a matching order never
    // alters which near pairs `sides::without_dominated` drops.
    let tech = Tech::new(request_testing::descriptor("gf180mcuD")).expect("the rules");
    let pad_a = at(
        "A",
        "A",
        &Shape::new("m1", Rect::new(-100, -100, 100, 100), "na"),
        BTreeSet::new(),
    );
    let pad_b = at(
        "B",
        "B",
        &Shape::new("m1", Rect::new(-100, -100, 100, 100), "nb"),
        BTreeSet::new(),
    );
    let mut extents = Ordered::new();
    extents.insert("A".into(), vec![pad_a]);
    extents.insert("B".into(), vec![pad_b]);
    let objects = Ordered::new();
    let widened_by = Ordered::new();
    let spaced = Asked::default();
    let clustered = Clusters::default();
    let widths = PieceWidths::default();
    let spaces = OrderSpaces {
        tech: &tech,
        extents,
        own: Ordered::new(),
        rooms: Ordered::new(),
        objects: &objects,
        default_space: 230,
        widened_by: &widened_by,
        spaced: &spaced,
        clustered,
        widths,
        gaps: Default::default(),
        wide: Default::default(),
    };
    let pair = vec![
        order(Direction::LEFT_TO_RIGHT, ["A", "B"], &["m1"]),
        order(Direction::BOTTOM_TO_TOP, ["A", "B"], &["m1"]),
    ];
    let run = |held: &[SpatialOrder]| {
        let mut c = Constraints::new(tech.grid(), &[], metric::Native);
        let differences =
            |o: &SpatialOrder, collect: bool| -> Result<(Vec<Wide>, Vec<OrderBound>), Error> {
                let label = labelled(o, 0);
                if collect {
                    Ok(order_differences_with(&spaces, o, &label)?)
                } else {
                    Ok((order_differences(&spaces, o, &label)?, Vec::new()))
                }
            };
        let completed = open_orders_with(
            &mut c,
            &[],
            std::slice::from_ref(&pair),
            &differences,
            10_000,
            true,
            None,
            &|_| false,
        )
        .expect("opened");
        held_open(
            completed.opened,
            held,
            &[],
            std::slice::from_ref(&pair),
            true,
            &mut c,
            &spaces,
        )
        .expect("held_open")
    };
    let unpinned = run(&[]);
    let pinned = run(&[pair[0].clone()]);
    assert_eq!(unpinned.choice_bounds.len(), 1);
    assert_eq!(unpinned.choice_bounds[0].len(), 2);
    assert_eq!(
        pinned.choice_bounds, unpinned.choice_bounds,
        "pinning a stated order must leave choice_bounds unchanged"
    );
    // And `held_open` still barred the non-stated option in `pinned.rows`.
    assert!(pinned.rows.len() > unpinned.rows.len());
}

#[test]
fn netless_bound_overlap_skips_bound_only_when_always_overlapping_and_keeps_base_shapes() {
    // Sol round-1 P2 on PR #445:
    // 1. When a routing shape always overlaps a netless bound in every
    //    placement `constraints` admit (moving with the same row and frame),
    //    `kept_spaces` skips the netless bound rectangle itself.
    // 2. If a physical base shape owned by that same bound faces the routing
    //    shape on another net, the pair is STILL offered (not dropped after
    //    merging by object name).
    // 3. If the routing shape and the netless bound move with independent
    //    frame variables, even though nominally overlapping at 0, the bound
    //    candidate is NOT skipped.
    let tech = Tech::new(request_testing::descriptor("sky130A")).unwrap();
    let one = |_a: &Footprint, _b: &Footprint| false;
    let relation = |lack: &Lack| {
        Ok(vec![
            order(
                Direction::LEFT_TO_RIGHT,
                [&lack.first, &lack.second],
                &["m3"],
            ),
            order(
                Direction::TOP_TO_BOTTOM,
                [&lack.first, &lack.second],
                &["m3"],
            ),
        ])
    };
    let mut obj = Object::of(Rect::new(0, 0, 1000, 1000));
    obj.spaces.insert("m3".into(), 300);
    let mut objects = Ordered::new();
    objects.insert("row.upper".into(), obj);

    let moving_box = |owner: &str, net: &str, r: Rect, frame: &str, row: &str| {
        let mut f = placing::fixed(owner, &Shape::new("m3", r, net));
        f.x0 = placing::Expr::new(frame, i128::from(r.x0));
        f.y0 = placing::Expr::new(row, i128::from(r.y0));
        f.x1 = placing::Expr::new(frame, i128::from(r.x1));
        f.y1 = placing::Expr::new(row, i128::from(r.y1));
        f
    };

    let run_case = |stub: Footprint,
                    bound: Footprint,
                    base: &[Footprint],
                    skip_overlapping_netless_bounds: bool| {
        let mut extents = Ordered::new();
        extents.insert("row.upper".into(), vec![bound]);
        let mut cs = Constraints::new(tech.grid(), &[], metric::Native);
        let (forced, choices) = order_candidates(
            &mut cs,
            &[stub],
            &[],
            base,
            base,
            &Candidating {
                tech: &tech,
                ways: &Ordered::new(),
                room_ways: &Ordered::new(),
                spaced: &Asked::default(),
                clustered: &Clusters::default(),
                one: &one,
                given: &[],
                relations: &relation,
                rule: Rule::Rule,
                run_ends: &Ordered::new(),
                places: &places(&[("stub", 0), ("row.upper", 1)]),
                objects: &objects,
                extents: &extents,
                object_joints: &Ordered::new(),
                widths: &PieceWidths::default(),
                deck: &[],
                vias: &BTreeSet::new(),
                skip_overlapping_netless_bounds,
            },
        )
        .expect("candidates");
        forced.len() + choices.len()
    };

    // Case 1: stub inside netless bound, both moving with ($frame.f, $row.r)
    // and no physical base shape -> skipped for sites (`true`), kept for plain
    // graphs (`false`, preserving ruled-out diagnostics such as plate_reach).
    let bound_f = moving_box(
        "row.upper",
        "",
        Rect::new(0, 0, 1000, 1000),
        "$frame.f",
        "$row.r",
    );
    let stub_same = moving_box(
        "stub",
        "vss",
        Rect::new(400, -200, 600, 200),
        "$frame.f",
        "$row.r",
    );
    assert_eq!(run_case(stub_same.clone(), bound_f.clone(), &[], true), 0);
    assert_eq!(run_case(stub_same.clone(), bound_f.clone(), &[], false), 1);

    // Case 2: same always-overlapping stub and bound, PLUS a physical
    // different-net base shape held by `row.upper` -> pair is STILL offered.
    let phys = moving_box(
        "row.upper",
        "other",
        Rect::new(100, 100, 300, 300),
        "$frame.f",
        "$row.r",
    );
    assert_eq!(run_case(stub_same, bound_f.clone(), &[phys], true), 1);

    // Case 3: stub moves with a different frame `$frame.other` than the bound
    // `$frame.f` -> overlap is NOT invariant under frame motion, so offered.
    let stub_other_frame = moving_box(
        "stub",
        "vss",
        Rect::new(400, -200, 600, 200),
        "$frame.other",
        "$row.r",
    );
    assert_eq!(run_case(stub_other_frame, bound_f, &[], true), 1);
}

#[test]
fn holding_orders_matches_stated_orders_by_items_and_same_order() {
    use Direction::{BOTTOM_TO_TOP, LEFT_TO_RIGHT, TOP_TO_BOTTOM};

    // Two candidate pairs:
    // - Pair 1 has two item aliases for a run (`a`/`b` and `a_end`/`b`), with
    //   `opened.stated` holding an exact match on `a_end`/`b` plus a decoy
    //   order on the same items with a different direction and another on the
    //   reversed item order.
    // - Pair 2 has a stated order on the same item slice but on a different
    //   layer (`m1` vs `m2`), so `same_order` must NOT match it.
    let p1_match = spatial_order(LEFT_TO_RIGHT, ["a_end", "b"], &["m2"], true, "stated", "p1");
    let p1_decoy_dir = spatial_order(TOP_TO_BOTTOM, ["a_end", "b"], &["m2"], true, "d1", "p1");
    let p1_decoy_rev = spatial_order(LEFT_TO_RIGHT, ["b", "a_end"], &["m2"], true, "d2", "p1");
    let p1_other_end = spatial_order(LEFT_TO_RIGHT, ["a", "b"], &["m2"], true, "other", "p1");

    let p2_stated = spatial_order(BOTTOM_TO_TOP, ["c", "d"], &["m1"], true, "s2", "p2");
    let p2_option = spatial_order(BOTTOM_TO_TOP, ["c", "d"], &["m2"], true, "o2", "p2");

    let opened = Opened {
        stated: vec![p1_decoy_dir, p1_decoy_rev, p1_match.clone(), p2_stated],
        choices: Vec::new(),
        choice_bounds: Vec::new(),
        rows: Vec::new(),
        held: Vec::new(),
    };
    let pairs = vec![
        vec![p1_other_end.clone(), p1_match.clone()],
        vec![p2_option.clone()],
    ];

    // Held order on `a_end`/`b` with matching side must match `p1_match` via
    // the indexed `stated_by_items` lookup rather than becoming a late order;
    // held order on `a`/`b` (`p1_other_end`) has a different side than
    // `p1_match` (and its pair is populated via `stated.setdefault` from the
    // indexed match); held order on `c`/`d` (`m2`) has no matching `same_order`
    // (`p2_stated` is on `m1`) so it stays late.
    let held_a_end_b = spatial_order(LEFT_TO_RIGHT, ["a_end", "b"], &["m2"], false, "h0", "");
    let held_a_b = spatial_order(LEFT_TO_RIGHT, ["a", "b"], &["m2"], false, "h1", "");
    let held_c_d = spatial_order(BOTTOM_TO_TOP, ["c", "d"], &["m2"], false, "h2", "");

    let (rows, late, holding) = holding_orders(
        &opened,
        &[held_a_end_b, held_a_b.clone(), held_c_d.clone()],
        &[],
        &pairs,
        true,
    );
    assert!(rows.is_empty());
    assert_eq!(late.len(), 2);
    assert!(same_order(&late[0], &held_a_b));
    assert!(same_order(&late[1], &held_c_d));
    assert_eq!(holding.len(), 3);
    assert!(
        holding[0]
            .as_ref()
            .is_some_and(|o| same_order(o, &p1_match))
    );
    assert!(
        holding[1]
            .as_ref()
            .is_some_and(|o| same_order(o, &held_a_b))
    );
    assert!(
        holding[2]
            .as_ref()
            .is_some_and(|o| same_order(o, &held_c_d))
    );

    // With `choose = false` (draw pass) and a held order on `a`/`b` whose side
    // differs from `p1_match`, `stated` still records `p1_match` for `{"a","b"}`,
    // whereas an unmatched `pairs` option leaves `holding` as `None`.
    let p3_option = spatial_order(LEFT_TO_RIGHT, ["e", "f"], &["m2"], true, "o3", "p3");
    let held_e_f = spatial_order(LEFT_TO_RIGHT, ["e", "f"], &["m2"], false, "h3", "");
    let (rows_draw, late_draw, holding_draw) = holding_orders(
        &opened,
        &[held_a_b, held_e_f],
        &[],
        &[pairs[0].clone(), vec![p3_option]],
        false,
    );
    assert!(rows_draw.is_empty());
    assert_eq!(late_draw.len(), 1);
    assert!(holding_draw[0].is_some());
    assert!(holding_draw[1].is_none());
}

#[test]
fn keep_open_preserves_multi_option_choice_when_one_direction_already_holds() {
    let mut c = Constraints::new(5, &[], metric::Native);
    // `a` is already left of `b` by 500 nm, while `a` and `b` are still free
    // in Y (so `below`/`above` are also open).
    c.add("a.x", "b.x", 500, "a left of b", &[], "").unwrap();
    use graph_rust_proto::ledare::routing::spatial_order::Direction::{
        BOTTOM_TO_TOP, LEFT_TO_RIGHT,
    };
    let pair = vec![
        spatial_order(LEFT_TO_RIGHT, ["a", "b"], &["m4"], true, "left", ""),
        spatial_order(BOTTOM_TO_TOP, ["a", "b"], &["m4"], true, "below", ""),
        spatial_order(BOTTOM_TO_TOP, ["b", "a"], &["m4"], true, "above", ""),
    ];
    let diffs = |o: &SpatialOrder, _collect: bool| -> Result<(Vec<Wide>, Vec<OrderBound>), Error> {
        let d = match (o.direction.as_known(), o.items[0].as_str()) {
            (Some(LEFT_TO_RIGHT), "a") => Wide::new("a.x", "b.x", 300, "x sep", &["a", "b"]),
            (Some(BOTTOM_TO_TOP), "a") => Wide::new("a.y", "b.y", 300, "y sep", &["a", "b"]),
            _ => Wide::new("b.y", "a.y", 300, "y sep rev", &["b", "a"]),
        };
        Ok((vec![d], Vec::new()))
    };
    let collapsed = open_orders_with(
        &mut c.copy_of_differences(),
        &[],
        std::slice::from_ref(&pair),
        &diffs,
        10_000,
        true,
        None,
        &|_| false,
    )
    .unwrap();
    assert_eq!(collapsed.opened.stated.len(), 1);
    assert!(collapsed.opened.choices.is_empty());

    let keep = BTreeSet::from(["a".to_string()]);
    let kept = open_orders_with(
        &mut c.copy_of_differences(),
        &[],
        std::slice::from_ref(&pair),
        &diffs,
        10_000,
        true,
        Some(&keep),
        &|_| false,
    )
    .unwrap();
    assert!(kept.opened.stated.is_empty());
    assert_eq!(kept.opened.choices.len(), 1);
    assert_eq!(kept.opened.choices[0].len(), 3);
    let sum_row = kept.opened.rows.last().expect("one-hot sum row");
    assert_eq!(sum_row.lower, 1);
    assert_eq!(sum_row.upper, Some(1));
}
