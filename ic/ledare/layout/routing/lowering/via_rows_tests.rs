//! via_rows.py's rooms of the vias, each answer the Python's: the options'
//! footprints, the differences that every option holds, the sites' picks,
//! the free groups and their picks, the pins' windows by option, the
//! choices as rows of the solve, the chosen footprints, and the regions of
//! two cuts and the squares within a matched pin, on both PDKs. Each case's
//! answer is written as text, as scratch/vias/probe.py writes the Python's
//! on the same inputs; a case's header is `--`.

use std::collections::BTreeSet;

use buffa::Message;
use exact::Ordered;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::{Graph, Node, Pin, Segment, Via};
use pdk_rust_proto::ledare::Pdk;
use python_format::repr;

use super::*;

fn tech(pdk: &str) -> Tech {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(pdk.to_uppercase()).expect("an rlocation path");
    let bytes = std::fs::read(runfiles.rlocation(&path).expect("the file")).expect("its bytes");
    Tech::new(Pdk::decode_from_slice(&bytes).expect("a descriptor")).expect("its rules")
}

fn shape(layer: &str, r: (i64, i64, i64, i64), net: &str) -> Shape {
    Shape::new(layer, Rect::new(r.0, r.1, r.2, r.3), net)
}

fn s(layer: &str, x0: i64, y0: i64, x1: i64, y1: i64) -> Shape {
    shape(layer, (x0, y0, x1, y1), "n")
}

fn d(a: &str, b: &str, distance: i128, why: &str, names: &[&str]) -> Wide {
    Wide::new(a, b, distance, why, names)
}

fn ordered<K: Clone + Eq + std::hash::Hash, V>(entries: Vec<(K, V)>) -> Ordered<K, V> {
    let mut found = Ordered::new();
    for (k, v) in entries {
        found.insert(k, v);
    }
    found
}

fn way_of(word: Option<&str>) -> Way {
    match word {
        Some("x") => Way::X,
        Some("y") => Way::Y,
        _ => Way::One,
    }
}

/// A choice of `members`' cuts `cuts` by `ways`, as the probe's `choice`.
fn choice(name: &str, members: &[&str], ways: &[Option<&str>], cuts: &[&str]) -> CutChoice {
    let cuts_set: BTreeSet<String> = cuts.iter().map(|c| c.to_string()).collect();
    CutChoice {
        name: name.into(),
        members: members
            .iter()
            .map(|v| (v.to_string(), cuts_set.clone()))
            .collect(),
        options: ways
            .iter()
            .map(|&w| cuts.iter().map(|c| (c.to_string(), way_of(w))).collect())
            .collect(),
        axis: None,
        line: None,
        left_out: BTreeSet::new(),
        free: String::new(),
    }
}

const ALL: [Option<&str>; 3] = [Some("x"), Some("y"), None];

// ---------------------------------------------------------------------------
// The text of the answers, as the probe writes the Python's.

fn w(d: &Wide) -> String {
    format!(
        "{} -> {} {} {} [{}]",
        d.before,
        d.after,
        d.distance,
        repr(&d.reason),
        d.names.join(", ")
    )
}

fn expr(e: &Expr) -> String {
    format!("{}{:+}", e.variable, e.offset)
}

fn fp(f: &Footprint) -> String {
    let joins: Vec<&str> = f.joins.iter().map(String::as_str).collect();
    format!(
        "{} {} {} {} {} {} {} joins=[{}] of=[{}]",
        f.owner,
        f.layer,
        f.net,
        expr(&f.x0),
        expr(&f.y0),
        expr(&f.x1),
        expr(&f.y1),
        joins.join(", "),
        f.of.join(", ")
    )
}

fn row_text(r: &Row) -> String {
    let terms: Vec<String> = r.terms.iter().map(|(n, k)| format!("{n}*{k}")).collect();
    let upper = r.upper.map_or("None".to_string(), |u| u.to_string());
    format!(
        "{} [{}, {upper}] {} [{}]",
        terms.join(" "),
        r.lower,
        repr(&r.reason),
        r.names.join(", ")
    )
}

fn pick_text(p: &Pick) -> String {
    let entries: Vec<String> = p.iter().map(|(n, k)| format!("{n}:{k}")).collect();
    format!("{{{}}}", entries.join(", "))
}

fn edge_text(e: &constraints::Edge) -> String {
    format!(
        "{} -> {} {} {} [{}] {}",
        e.before,
        e.after,
        e.distance,
        repr(&e.reason),
        e.names.join(", "),
        repr(&e.source)
    )
}

fn terms_text(terms: &Ordered<String, i64>) -> String {
    let entries: Vec<String> = terms.iter().map(|(n, k)| format!("{n}={k}")).collect();
    entries.join(", ")
}

fn state<S: Solver + Clone>(cs: &Constraints<S>) -> Vec<String> {
    let mut out = vec!["edges:".to_string()];
    out.extend(cs.edges.iter().map(|e| format!("  {}", edge_text(e))));
    out.push("sums:".into());
    out.extend(cs.sums().iter().map(|r| format!("  {}", row_text(r))));
    out.push(format!("objective: {}", terms_text(&cs.objective)));
    out.push(format!("extent: {}", terms_text(&cs.extent)));
    out
}

fn failure(e: &Error) -> String {
    match e {
        Error::Layout(text) => format!("LayoutError: {text}"),
        Error::Geometry(text) => format!("UnspecifiedGeometry: {text}"),
        Error::Constraint(e) => format!("ConstraintError {e:?}"),
        Error::Rules(e) => format!("TechError: {e:?}"),
    }
}

fn option_rows_text(o: &OptionRows) -> Vec<String> {
    let mut out = Vec::new();
    for (name, options) in o.by.iter() {
        for (k, ds) in options.iter().enumerate() {
            out.push(format!("by {name}.{k}:"));
            out.extend(ds.iter().map(|d| format!("  {}", w(d))));
        }
    }
    for (p, ds) in &o.joint {
        out.push(format!("joint {}:", pick_text(p)));
        out.extend(ds.iter().map(|d| format!("  {}", w(d))));
    }
    for (name, ks) in o.dropped.iter() {
        for (k, why) in ks.iter() {
            out.push(format!("dropped {name}.{k}: {why}"));
        }
    }
    for (p, why) in &o.barred {
        out.push(format!("barred {}: {why}", pick_text(p)));
    }
    out
}

/// `lines` against the Python's `expected`, line by line.
fn check(lines: &[String], expected: &str) {
    let found = lines.join("\n");
    if found != expected {
        for (i, (a, b)) in found.lines().zip(expected.lines()).enumerate() {
            assert_eq!(a, b, "line {i}");
        }
        assert_eq!(found.lines().count(), expected.lines().count(), "{found}");
    }
}

fn region_text(r: &Region) -> String {
    format!("({}, {}, {}, {})", r.x0, r.y0, r.x1, r.y1)
}

// ---------------------------------------------------------------------------
// The cases.

#[test]
fn an_options_footprints_vary_where_its_shapes_do() {
    let one = vec![
        s("via1", -75, -75, 75, 75),
        s("m1", -100, -130, 100, 130),
        s("m2", -130, -100, 130, 100),
    ];
    let two = vec![
        s("via1", -200, -75, -50, 75),
        s("via1", 50, -75, 200, 75),
        s("m1", -233, -100, 232, 100),
        s("m2", -130, -100, 130, 100),
    ];
    let mut lines = Vec::new();
    for options in [
        vec![one.clone(), two.clone()],
        vec![one.clone(), one.clone()],
        vec![two.clone(), one.clone(), two.clone()],
    ] {
        let (fps, variables, rows) = choice_footprints("v", "n", &options, "pa", 5);
        lines.push("--".to_string());
        lines.extend(fps.iter().map(fp));
        lines.push(format!("variables {}", variables.join(", ")));
        for (k, ds) in rows.iter().enumerate() {
            lines.push(format!("option {k}:"));
            lines.extend(ds.iter().map(|x| format!("  {}", w(x))));
        }
    }
    check(&lines, CHOICE_FOOTPRINTS);
}

#[test]
fn the_bounds_that_every_option_holds_are_the_least_of_each_pair() {
    let r = |a: &str, b: &str, distance: i128| d(a, b, distance, "r", &["v"]);
    let mut lines = Vec::new();
    for rows in [
        vec![
            vec![r("a", "b", 10), r("c", "d", 5)],
            vec![r("a", "b", 3), r("e", "f", 1)],
            vec![r("a", "b", 7), r("c", "d", 2)],
        ],
        vec![
            vec![r("x", "y", 5), r("a", "b", 9)],
            vec![r("a", "b", 1), r("x", "y", 2)],
        ],
        vec![
            vec![d("x", "y", 5, "first", &["v"])],
            vec![d("x", "y", 5, "second", &["v"])],
        ],
        vec![],
        vec![vec![]],
    ] {
        lines.push("--".to_string());
        lines.extend(edge_bounds(&rows).iter().map(w));
    }
    check(&lines, EDGE_BOUNDS);
}

#[test]
fn a_sites_picks_are_its_choices_options_combined_but_too_many() {
    let a = choice("a", &["va", "vb"], &ALL, &["via1"]);
    let b = choice("b", &["vc"], &[Some("x"), None], &["via1"]);
    let c = CutChoice {
        left_out: BTreeSet::from([Way::Y]),
        ..choice("c", &["vd"], &ALL, &["via1"])
    };
    let mut lines = Vec::new();
    for (choices, kept) in [
        (vec![a.clone(), b.clone()], false),
        (vec![a.clone(), c.clone()], false),
        (vec![a.clone(), c.clone()], true),
        (vec![], false),
        (vec![c.clone()], true),
        (vec![a.clone(); 5], false),
        (vec![a.clone(); 5], true),
        (
            vec![a.clone(), a.clone(), a.clone(), a.clone(), b.clone()],
            false,
        ),
    ] {
        lines.push("--".to_string());
        match site_picks(&choices, "site", kept) {
            Ok(picks) => lines.extend(picks.iter().map(pick_text)),
            Err(e) => lines.push(failure(&e)),
        }
    }
    check(&lines, SITE_PICKS);
}

/// The probe's free choices: f1 and f2 of group g, f3 alone, f4 and f5 of
/// group h, which share no way.
fn free_choices() -> [CutChoice; 5] {
    let free = |c: CutChoice, g: &str| CutChoice {
        free: g.into(),
        ..c
    };
    [
        free(choice("f1", &["v1"], &ALL, &["via1"]), "g"),
        free(choice("f2", &["v2"], &[Some("y"), None], &["via1"]), "g"),
        choice("f3", &["v3"], &ALL, &["via1"]),
        free(choice("f4", &["v4"], &[Some("x")], &["via1"]), "h"),
        free(choice("f5", &["v5"], &[Some("y")], &["via1"]), "h"),
    ]
}

#[test]
fn the_free_groups_take_their_common_ways_else_every_combination() {
    let [f1, f2, f3, f4, f5] = free_choices();
    let mut lines = Vec::new();
    for choices in [
        vec![f1.clone(), f2.clone(), f3.clone()],
        vec![f4.clone(), f5.clone()],
        vec![f1.clone(), f4.clone(), f5.clone(), f3.clone()],
        vec![],
    ] {
        lines.push("--".to_string());
        match free_groups(&choices, "site") {
            Ok(groups) => {
                for (members, picks) in groups {
                    let names: Vec<&str> = members.iter().map(|c| c.name.as_str()).collect();
                    let picks: Vec<String> = picks.iter().map(pick_text).collect();
                    lines.push(format!("group {}: {}", names.join(" "), picks.join(" ")));
                }
            }
            Err(e) => lines.push(failure(&e)),
        }
    }
    check(&lines, FREE_GROUPS);
}

#[test]
fn the_free_picks_combine_the_groups_but_too_many() {
    let [f1, f2, f3, f4, f5] = free_choices();
    let many: Vec<CutChoice> = (0..5)
        .map(|i| CutChoice {
            free: format!("m{i}"),
            ..choice(&format!("m{i}"), &[&format!("w{i}")], &ALL, &["via1"])
        })
        .collect();
    let mut lines = Vec::new();
    for choices in [
        vec![f1.clone(), f2.clone(), f3.clone()],
        vec![f4.clone(), f5.clone(), f3.clone()],
        many,
        vec![f1.clone(), f4.clone(), f5.clone()],
    ] {
        lines.push("--".to_string());
        match free_picks(&choices, "site") {
            Ok(picks) => lines.extend(picks.iter().map(pick_text)),
            Err(e) => lines.push(failure(&e)),
        }
    }
    check(&lines, FREE_PICKS);
}

/// A pin's window's differences as the probe's `window_of` gives them: by
/// the sum of the pick's options, its window contradictory where it is 2.
fn window_of(name: &str, terminal: &Shape, pick: &Pick) -> Result<Vec<Wide>, Error> {
    let total: i128 = pick.iter().map(|&(_, k)| k as i128).sum();
    let r = terminal.rect;
    let mut out = vec![
        d(
            "$row.r",
            &format!("{name}.x"),
            i128::from(r.x0) - 10 * total,
            &format!("{name}: lower x"),
            &[name],
        ),
        d(
            &format!("{name}.x"),
            "$row.r",
            -(i128::from(r.x1) - 10 * total),
            &format!("{name}: upper x"),
            &[name],
        ),
    ];
    if total == 2 {
        out.push(d(
            "$row.r",
            &format!("{name}.x"),
            i128::from(r.x1) + 1,
            &format!("{name}: too wide"),
            &[name],
        ));
    }
    Ok(out)
}

#[test]
fn each_pins_window_holds_by_option_and_its_least_always() {
    let terminals = ordered(vec![
        ("pa".to_string(), shape("m1", (0, 0, 400, 200), "a")),
        ("pb".to_string(), shape("m1", (1000, 0, 1400, 200), "b")),
        (
            "rail".to_string(),
            shape("m1", (-2000, -500, 2000, -300), "vss"),
        ),
        ("pe".to_string(), shape("m1", (3000, 0, 3200, 200), "e")),
        ("pf".to_string(), shape("m1", (4000, 0, 4400, 200), "f")),
    ]);
    let ca = choice("ca", &["va"], &ALL, &["via1"]);
    let cr1 = CutChoice {
        free: "cr1".into(),
        ..choice("cr1", &["vr1"], &ALL, &["via1"])
    };
    let cr2 = CutChoice {
        free: "cr2".into(),
        ..choice("cr2", &["vr2"], &[Some("x"), None], &["via1"])
    };
    let landings = |n: &str| -> Vec<CutChoice> {
        match n {
            "pa" => vec![ca.clone()],
            "rail" => vec![cr1.clone(), cr2.clone()],
            "pf" => vec![cr2.clone(), ca.clone()],
            _ => vec![],
        }
    };
    let caps = ordered(vec![
        ("pa".to_string(), vec![shape("m1", (-50, -50, 50, 50), "a")]),
        ("pb".to_string(), vec![shape("m1", (-50, -50, 50, 50), "b")]),
        (
            "rail".to_string(),
            vec![shape("m1", (-50, -50, 50, 50), "vss")],
        ),
        ("pe".to_string(), vec![shape("m2", (-50, -50, 50, 50), "e")]),
        ("pf".to_string(), vec![shape("m1", (-50, -50, 50, 50), "f")]),
    ]);
    let rails = BTreeSet::from(["rail".to_string()]);
    let mut lines = Vec::new();
    for exported in [BTreeSet::from(["pe".to_string()]), BTreeSet::new()] {
        lines.push("--".to_string());
        let mut cs = Constraints::new(5, &[("$row.r", 100)], metric::Native);
        let mut option_rows = OptionRows {
            by: ordered(
                [&ca, &cr1, &cr2]
                    .iter()
                    .map(|c| (c.name.clone(), vec![Vec::new(); c.options.len()]))
                    .collect(),
            ),
            ..OptionRows::default()
        };
        if let Err(e) = pin_windows(
            &terminals,
            &landings,
            &caps,
            &exported,
            &rails,
            &window_of,
            &mut option_rows,
            &mut cs,
        ) {
            lines.push(failure(&e));
        }
        lines.extend(state(&cs));
        lines.extend(option_rows_text(&option_rows));
    }
    check(&lines, PIN_WINDOWS);
}

fn node(kind: Kind) -> Node {
    Node {
        kind: Some(kind),
        ..Default::default()
    }
}

fn via(name: &str) -> Node {
    node(Kind::Via(Box::new(Via {
        name: name.into(),
        bottom: "m1".into(),
        top: "m2".into(),
        ..Default::default()
    })))
}

/// The probe's choose_cuts graph: a pin, five vias and a segment.
fn cuts_graph() -> Graph {
    Graph {
        nodes: vec![
            node(Kind::Pin(Box::new(Pin {
                name: "p".into(),
                source: "p".into(),
                ..Default::default()
            }))),
            via("v1"),
            via("v2"),
            via("v3"),
            via("v4"),
            via("v5"),
        ],
        segments: vec![Segment {
            name: "s".into(),
            layer: "m2".into(),
            start: "v1".into(),
            end: "v2".into(),
            direction: buffa::EnumValue::from(Direction::RIGHT),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn near(via: &str, ways: &[Option<&str>], sides: Vec<Wide>, why: &str) -> NearPair {
    NearPair {
        via: via.into(),
        ways: ways.iter().map(|&w| way_of(w)).collect(),
        sides,
        why: why.into(),
        layer: String::new(),
        other: None,
        base: None,
    }
}

fn pick(entries: &[(&str, usize)]) -> Pick {
    entries.iter().map(|&(n, k)| (n.to_string(), k)).collect()
}

#[test]
fn the_choices_are_rows_of_the_solve_with_the_objectives_terms() {
    let c1 = CutChoice {
        axis: Some("x".into()),
        line: Some("y".into()),
        ..choice("c1", &["v2", "v1"], &ALL, &["via1"])
    };
    let c2 = CutChoice {
        axis: Some("y".into()),
        ..choice("c2", &["v3"], &[Some("x"), None], &["via1", "via2"])
    };
    let c3 = choice("c3", &["v4"], &[None], &["via1"]);
    let c4 = CutChoice {
        left_out: BTreeSet::from([Way::Y]),
        ..choice("c4", &["v5"], &ALL, &["via1"])
    };
    let choices = vec![c2, c1, c3, c4];
    let by = ordered(vec![
        (
            "c1".to_string(),
            vec![
                vec![
                    d("v1.x", "v2.x", 400, "c1 x", &["v1", "v2"]),
                    d("$row.r", "v1.y", 23, "c1 row", &["v1"]),
                ],
                vec![
                    d("v1.x", "v2.x", 200, "c1 y", &["v1", "v2"]),
                    d("v1.x", "v2.x", 260, "c1 y2", &["v1", "v2"]),
                ],
                vec![
                    d("v1.y", "v1.y", -5, "self", &["v1"]),
                    d("v1.x", "v2.x", 100, "c1 one", &["v1", "v2"]),
                ],
            ],
        ),
        (
            "c2".to_string(),
            vec![
                vec![d("v3.x", "p.x", 50, "c2 x", &["v3"])],
                vec![d("p.x", "v3.x", 7, "c2 one", &["v3"])],
            ],
        ),
        (
            "c3".to_string(),
            vec![vec![d("v4.x", "p.x", 15, "c3", &["v4"])]],
        ),
        (
            "c4".to_string(),
            vec![
                vec![d("v5.y", "p.y", 10, "c4 x", &["v5"])],
                vec![],
                vec![d("v5.y", "p.y", 20, "c4 one", &["v5"])],
            ],
        ),
    ]);
    let near = vec![
        near(
            "v1",
            &[Some("x"), None],
            vec![
                d("v1.x", "q.x", 100, "left", &["v1"]),
                d("q.x", "v1.x", 100, "right", &["v1"]),
                d("v1.y", "q.y", 100, "below", &["v1"]),
                d("q.y", "v1.y", 100, "above", &["v1"]),
            ],
            "v1 near q",
        ),
        near(
            "v3",
            &[Some("y")],
            vec![d("v3.x", "q.x", 10, "never", &["v3"])],
            "v3 never",
        ),
        near(
            "v5",
            &[Some("x")],
            vec![
                d("v5.x", "v5.x", 5, "ruled out", &["v5"]),
                d("v5.y", "q.y", 30, "below q", &["v5"]),
            ],
            "v5 near q",
        ),
        near(
            "v3",
            &[Some("x")],
            vec![d("v3.x", "v3.x", -5, "held", &["v3"])],
            "v3 held",
        ),
        near(
            "v1",
            &[Some("y")],
            vec![
                d("q.x", "v1.x", 100, "ruled out back", &["v1"]),
                d("v1.y", "q.y", 10, "ruled out below", &["v1"]),
            ],
            "v1 ruled out",
        ),
        near(
            "v4",
            &[None],
            vec![d("v4.x", "r.x", 10, "c3 side", &["v4"])],
            "v4 near r",
        ),
        near(
            "v1",
            &[Some("y")],
            vec![
                d("q.x", "v1.x", 100, "ruled out back", &["v1"]),
                d("v1.y", "q2.y", 10, "below q2", &["v1"]),
            ],
            "v1 then q2",
        ),
    ];
    let dropped = |entries: &[(&str, usize, &str)]| {
        let mut found: Ordered<String, Ordered<usize, String>> = Ordered::new();
        for &(name, k, why) in entries {
            found
                .setdefault(name.to_string(), Ordered::new)
                .insert(k, why.to_string());
        }
        found
    };
    let cases = vec![
        (dropped(&[]), vec![], vec![]),
        (
            dropped(&[("c1", 1, "metal over y"), ("c2", 0, "metal over x")]),
            vec![(pick(&[("c1", 0), ("c2", 1)]), "both barred".to_string())],
            vec![
                (
                    pick(&[("c1", 2), ("c2", 1)]),
                    vec![
                        d("v1.x", "v3.x", 30, "joint", &["v1", "v3"]),
                        d("v3.x", "v3.x", 5, "joint self", &["v3"]),
                        d("v1.x", "v1.x", 0, "joint nothing", &["v1"]),
                    ],
                ),
                (
                    pick(&[("c3", 0), ("c4", 0)]),
                    vec![d("v4.x", "v5.x", 12, "joint fixed", &["v4", "v5"])],
                ),
                (
                    pick(&[("c1", 1), ("c4", 0)]),
                    vec![d("v1.x", "v5.x", 9, "never taken", &["v1"])],
                ),
            ],
        ),
        (dropped(&[("c3", 0, "metal at v4")]), vec![], vec![]),
        (
            dropped(&[]),
            vec![
                (pick(&[("c3", 0)]), "c3 barred".to_string()),
                (
                    pick(&[("c3", 0), ("c4", 1)]),
                    "c3 and c4 barred".to_string(),
                ),
            ],
            vec![],
        ),
    ];
    let edges = ordered(vec![
        (
            "v1".to_string(),
            vec!["$pad.v1.m1.x0".to_string(), "$pad.v1.m1.x1".to_string()],
        ),
        ("v3".to_string(), vec![]),
    ]);
    let graph = cuts_graph();
    let mut lines = Vec::new();
    for (dropped, barred, joint) in cases {
        lines.push("--".to_string());
        let mut cs = Constraints::new(5, &[("$row.r", 100)], metric::Native);
        cs.add("v1.x", "q.x", 300, "apart", &["v1".to_string()], "")
            .expect("added");
        cs.add("q.y", "v1.y", 0, "q below", &["v1".to_string()], "")
            .expect("added");
        let option_rows = OptionRows {
            by: by.clone(),
            joint,
            dropped,
            barred,
        };
        let decision = match choose_cuts(
            &mut cs,
            &graph,
            &choices,
            &option_rows,
            &edges,
            &near,
            100_003,
        ) {
            Ok(decision) => decision,
            Err(e) => {
                lines.push(failure(&e));
                continue;
            }
        };
        for (name, terms) in &decision.levels {
            lines.push(format!("level {name}: {}", terms_text(terms)));
        }
        lines.push(format!("preference: {}", terms_text(&decision.preference)));
        lines.push(format!("ties: {}", decision.ties.join(", ")));
        for (name, options) in decision.options.iter() {
            for (k, (binary, ds)) in options.iter() {
                let ds: Vec<String> = ds.iter().map(w).collect();
                lines.push(format!("option {name}.{k} {binary}: {}", ds.join("; ")));
            }
        }
        lines.push("rows:".into());
        lines.extend(decision.rows.iter().map(|r| format!("  {}", row_text(r))));
        lines.push(format!("binaries: {}", decision.binaries.join(", ")));
        let sides: Vec<String> = decision
            .sides
            .iter()
            .map(|(i, s)| {
                let s: Vec<String> = s.iter().map(|(j, b)| format!("{j}={b}")).collect();
                format!("{i}: {}", s.join(", "))
            })
            .collect();
        lines.push(format!("sides: {}", sides.join("; ")));
        let determined: Vec<String> = cs
            .metric_of()
            .determined
            .iter()
            .map(|(a, b)| format!("{} -> {}", repr_list(a), repr_list(b)))
            .collect();
        lines.push(format!("determined: {}", determined.join("; ")));
        assert_eq!(decision.ids.len(), decision.rows.len());
        lines.extend(state(&cs));
    }
    check(&lines, CHOOSE_CUTS);
}

/// A list of strs as Python's repr writes it.
fn repr_list(names: &[String]) -> String {
    let items: Vec<String> = names.iter().map(|n| repr(n)).collect();
    format!("[{}]", items.join(", "))
}

#[test]
fn a_chosen_option_draws_its_shapes_joined_as_its_footprints_were() {
    let fps = vec![
        at(
            "v",
            "v",
            &s("m1", -100, -100, 100, 100),
            BTreeSet::from(["p".to_string()]),
        ),
        at(
            "v",
            "v",
            &s("m1", -50, -150, 50, 150),
            BTreeSet::from(["$run:s".to_string()]),
        ),
        at("v", "v", &s("via1", -75, -75, 75, 75), BTreeSet::new()),
        at(
            "u",
            "u",
            &s("m2", -100, -100, 100, 100),
            BTreeSet::from(["u".to_string()]),
        ),
    ];
    let c = choice("c", &["v", "w"], &[Some("x"), None], &["via1"]);
    let cuts = BTreeSet::from(["via1".to_string()]);
    let chosen_of = ordered(vec![
        ("v".to_string(), (c.clone(), cuts.clone())),
        ("w".to_string(), (c.clone(), cuts.clone())),
    ]);
    let option_pads = ordered(vec![
        (
            "v".to_string(),
            vec![
                vec![
                    s("via1", -200, -75, -50, 75),
                    s("m1", -230, -100, 230, 100),
                    s("m2", -1, -1, 1, 1),
                ],
                vec![s("via1", -75, -75, 75, 75)],
            ],
        ),
        (
            "w".to_string(),
            vec![vec![s("m1", 0, 0, 10, 10)], vec![s("m1", 0, 0, 20, 20)]],
        ),
    ]);
    let alias = ordered(vec![
        ("v".to_string(), "p".to_string()),
        ("w".to_string(), "q".to_string()),
        ("u".to_string(), "u".to_string()),
    ]);
    let mut lines = Vec::new();
    for k in [0, 1] {
        lines.push("--".to_string());
        let chosen = ordered(vec![("c".to_string(), k)]);
        let found = chosen_footprints(&fps, &chosen_of, &chosen, &option_pads, &alias);
        lines.extend(found.iter().map(fp));
    }
    check(&lines, CHOSEN_FOOTPRINTS);
}

#[test]
fn two_cuts_regions_and_the_squares_within_a_matched_pin_are_the_pythons() {
    let mut lines = Vec::new();
    for pdk in ["sky130A", "gf180mcuD"] {
        let tech = tech(pdk);
        let metals = tech.pdk().layout.metals.clone();
        for (bottom, top) in [(&metals[1], &metals[3]), (&metals[0], &metals[1])] {
            let v = Via {
                name: "v".into(),
                bottom: bottom.clone(),
                top: top.clone(),
                at: Some("pa".into()),
                ..Default::default()
            };
            let cuts: Vec<String> = tech
                .stack(bottom, top)
                .expect("a stack")
                .iter()
                .map(|&i| tech.pdk().layout.cuts[i].name.clone())
                .collect();
            let (first, last) = (&cuts[0], cuts.last().expect("a cut"));
            let axes = |entries: &[(&String, Way)]| {
                ordered(entries.iter().map(|&(c, w)| (c.clone(), w)).collect())
            };
            let around: primitives::Around = vec![(last.clone(), vec![(top.clone(), 60)])];
            // The regions given, the axes, and the figures around a cut.
            type Case<'a> = (
                Vec<(String, Rect)>,
                Ordered<String, Way>,
                Option<&'a primitives::Around>,
            );
            let regions_of = |regions: &[(String, Rect)]| -> Ordered<String, Region> {
                ordered(
                    regions
                        .iter()
                        .map(|(c, r)| (c.clone(), Region::of(r)))
                        .collect(),
                )
            };
            let cases: Vec<Case> = vec![
                (vec![], axes(&[(first, Way::X)]), None),
                (vec![], axes(&[(last, Way::Y)]), Some(&around)),
                (
                    vec![(first.clone(), Rect::new(-1000, -1000, 1000, 1000))],
                    axes(&[(first, Way::X)]),
                    None,
                ),
                (
                    vec![(first.clone(), Rect::new(-100, -100, 100, 100))],
                    ordered(cuts.iter().map(|c| (c.clone(), Way::Y)).collect()),
                    None,
                ),
                (vec![], Ordered::new(), None),
            ];
            // Regions about as wide as two cuts and their insets, either side
            // of where two fit.
            let mut cases = cases;
            for w in (300i64..1000).step_by(25) {
                cases.push((
                    vec![(
                        first.clone(),
                        Rect::new((-w).div_euclid(2), -200, w - w.div_euclid(2), 200),
                    )],
                    axes(&[(first, Way::X)]),
                    None,
                ));
            }
            for (regions, axes, around) in cases {
                lines.push("--".to_string());
                match two_cuts(&tech, &v, &regions_of(&regions), &axes, around) {
                    Ok(out) => {
                        for (k, r) in out.iter() {
                            lines.push(format!("{k}: {}", region_text(r)));
                        }
                    }
                    Err(e) => lines.push(failure(&e)),
                }
            }
            let terminals = ordered(vec![("pa".to_string(), s(bottom, -500, -500, 500, 500))]);
            for (axes, words) in [
                (vec![(first.clone(), Way::X)], format!("{{'{first}': 'x'}}")),
                (vec![(first.clone(), Way::Y)], format!("{{'{first}': 'y'}}")),
                (vec![], "{}".to_string()),
            ] {
                let mut within = ordered(vec![(
                    "pa".to_string(),
                    vec![Region::of(&Rect::new(0, 0, 1, 1))],
                )]);
                within_two(&tech, &v, &terminals, &ordered(axes), &mut within)
                    .expect("the squares");
                let squares: Vec<String> = within
                    .get("pa")
                    .expect("pa")
                    .iter()
                    .map(region_text)
                    .collect();
                lines.push(format!(
                    "within {pdk} {bottom} {words}: {}",
                    squares.join("; ")
                ));
            }
            let mut within = ordered(vec![("pa".to_string(), Vec::new())]);
            let elsewhere = Via {
                at: Some("pz".into()),
                ..v.clone()
            };
            within_two(
                &tech,
                &elsewhere,
                &terminals,
                &ordered(vec![(first.clone(), Way::X)]),
                &mut within,
            )
            .expect("no squares");
            let above = Via {
                bottom: top.clone(),
                top: metals.last().expect("a metal").clone(),
                ..v.clone()
            };
            within_two(
                &tech,
                &above,
                &terminals,
                &ordered(vec![(first.clone(), Way::X)]),
                &mut within,
            )
            .expect("no squares");
            lines.push(format!(
                "within elsewhere {pdk} {bottom}: {}",
                within.get("pa").expect("pa").len()
            ));
        }
    }
    check(&lines, TWO_CUTS);
}

// ---------------------------------------------------------------------------
// The Python's answers.

/// What the Python's `choice_footprints` gives on these cases (scratch/vias/probe.py).
const CHOICE_FOOTPRINTS: &str = r#"--
v via1 n $pad.v.via1.x0+0 v.y-75 $pad.v.via1.x1+0 v.y+75 joins=[pa] of=[]
v m1 n $pad.v.m1.x0+0 $pad.v.m1.y0+0 $pad.v.m1.x1+0 $pad.v.m1.y1+0 joins=[pa] of=[]
v m2 n v.x-130 v.y-100 v.x+130 v.y+100 joins=[pa] of=[]
variables $pad.v.via1.x0, $pad.v.via1.x1, $pad.v.m1.x0, $pad.v.m1.y0, $pad.v.m1.x1, $pad.v.m1.y1
option 0:
  v.x -> $pad.v.via1.x0 -75 'v: its via1 by its cuts' [v]
  $pad.v.via1.x0 -> v.x 75 'v: its via1 by its cuts' [v]
  v.x -> $pad.v.via1.x1 75 'v: its via1 by its cuts' [v]
  $pad.v.via1.x1 -> v.x -75 'v: its via1 by its cuts' [v]
  v.x -> $pad.v.m1.x0 -100 'v: its m1 by its cuts' [v]
  $pad.v.m1.x0 -> v.x 100 'v: its m1 by its cuts' [v]
  v.y -> $pad.v.m1.y0 -130 'v: its m1 by its cuts' [v]
  $pad.v.m1.y0 -> v.y 130 'v: its m1 by its cuts' [v]
  v.x -> $pad.v.m1.x1 100 'v: its m1 by its cuts' [v]
  $pad.v.m1.x1 -> v.x -100 'v: its m1 by its cuts' [v]
  v.y -> $pad.v.m1.y1 130 'v: its m1 by its cuts' [v]
  $pad.v.m1.y1 -> v.y -130 'v: its m1 by its cuts' [v]
option 1:
  v.x -> $pad.v.via1.x0 -200 'v: its via1 by its cuts' [v]
  $pad.v.via1.x0 -> v.x 200 'v: its via1 by its cuts' [v]
  v.x -> $pad.v.via1.x1 200 'v: its via1 by its cuts' [v]
  $pad.v.via1.x1 -> v.x -200 'v: its via1 by its cuts' [v]
  v.x -> $pad.v.m1.x0 -235 'v: its m1 by its cuts' [v]
  $pad.v.m1.x0 -> v.x 235 'v: its m1 by its cuts' [v]
  v.y -> $pad.v.m1.y0 -100 'v: its m1 by its cuts' [v]
  $pad.v.m1.y0 -> v.y 100 'v: its m1 by its cuts' [v]
  v.x -> $pad.v.m1.x1 235 'v: its m1 by its cuts' [v]
  $pad.v.m1.x1 -> v.x -235 'v: its m1 by its cuts' [v]
  v.y -> $pad.v.m1.y1 100 'v: its m1 by its cuts' [v]
  $pad.v.m1.y1 -> v.y -100 'v: its m1 by its cuts' [v]
--
v via1 n v.x-75 v.y-75 v.x+75 v.y+75 joins=[pa] of=[]
v m1 n v.x-100 v.y-130 v.x+100 v.y+130 joins=[pa] of=[]
v m2 n v.x-130 v.y-100 v.x+130 v.y+100 joins=[pa] of=[]
variables 
option 0:
option 1:
--
v via1 n $pad.v.via1.x0+0 v.y-75 $pad.v.via1.x1+0 v.y+75 joins=[pa] of=[]
v m1 n $pad.v.m1.x0+0 $pad.v.m1.y0+0 $pad.v.m1.x1+0 $pad.v.m1.y1+0 joins=[pa] of=[]
v m2 n v.x-130 v.y-100 v.x+130 v.y+100 joins=[pa] of=[]
variables $pad.v.via1.x0, $pad.v.via1.x1, $pad.v.m1.x0, $pad.v.m1.y0, $pad.v.m1.x1, $pad.v.m1.y1
option 0:
  v.x -> $pad.v.via1.x0 -200 'v: its via1 by its cuts' [v]
  $pad.v.via1.x0 -> v.x 200 'v: its via1 by its cuts' [v]
  v.x -> $pad.v.via1.x1 200 'v: its via1 by its cuts' [v]
  $pad.v.via1.x1 -> v.x -200 'v: its via1 by its cuts' [v]
  v.x -> $pad.v.m1.x0 -235 'v: its m1 by its cuts' [v]
  $pad.v.m1.x0 -> v.x 235 'v: its m1 by its cuts' [v]
  v.y -> $pad.v.m1.y0 -100 'v: its m1 by its cuts' [v]
  $pad.v.m1.y0 -> v.y 100 'v: its m1 by its cuts' [v]
  v.x -> $pad.v.m1.x1 235 'v: its m1 by its cuts' [v]
  $pad.v.m1.x1 -> v.x -235 'v: its m1 by its cuts' [v]
  v.y -> $pad.v.m1.y1 100 'v: its m1 by its cuts' [v]
  $pad.v.m1.y1 -> v.y -100 'v: its m1 by its cuts' [v]
option 1:
  v.x -> $pad.v.via1.x0 -75 'v: its via1 by its cuts' [v]
  $pad.v.via1.x0 -> v.x 75 'v: its via1 by its cuts' [v]
  v.x -> $pad.v.via1.x1 75 'v: its via1 by its cuts' [v]
  $pad.v.via1.x1 -> v.x -75 'v: its via1 by its cuts' [v]
  v.x -> $pad.v.m1.x0 -100 'v: its m1 by its cuts' [v]
  $pad.v.m1.x0 -> v.x 100 'v: its m1 by its cuts' [v]
  v.y -> $pad.v.m1.y0 -130 'v: its m1 by its cuts' [v]
  $pad.v.m1.y0 -> v.y 130 'v: its m1 by its cuts' [v]
  v.x -> $pad.v.m1.x1 100 'v: its m1 by its cuts' [v]
  $pad.v.m1.x1 -> v.x -100 'v: its m1 by its cuts' [v]
  v.y -> $pad.v.m1.y1 130 'v: its m1 by its cuts' [v]
  $pad.v.m1.y1 -> v.y -130 'v: its m1 by its cuts' [v]
option 2:
  v.x -> $pad.v.via1.x0 -200 'v: its via1 by its cuts' [v]
  $pad.v.via1.x0 -> v.x 200 'v: its via1 by its cuts' [v]
  v.x -> $pad.v.via1.x1 200 'v: its via1 by its cuts' [v]
  $pad.v.via1.x1 -> v.x -200 'v: its via1 by its cuts' [v]
  v.x -> $pad.v.m1.x0 -235 'v: its m1 by its cuts' [v]
  $pad.v.m1.x0 -> v.x 235 'v: its m1 by its cuts' [v]
  v.y -> $pad.v.m1.y0 -100 'v: its m1 by its cuts' [v]
  $pad.v.m1.y0 -> v.y 100 'v: its m1 by its cuts' [v]
  v.x -> $pad.v.m1.x1 235 'v: its m1 by its cuts' [v]
  $pad.v.m1.x1 -> v.x -235 'v: its m1 by its cuts' [v]
  v.y -> $pad.v.m1.y1 100 'v: its m1 by its cuts' [v]
  $pad.v.m1.y1 -> v.y -100 'v: its m1 by its cuts' [v]"#;

/// What the Python's `edge_bounds` gives on these cases (scratch/vias/probe.py).
const EDGE_BOUNDS: &str = r#"--
a -> b 3 'r' [v]
--
x -> y 2 'r' [v]
a -> b 1 'r' [v]
--
x -> y 5 'first' [v]
--
--"#;

/// What the Python's `site_picks` gives on these cases (scratch/vias/probe.py).
const SITE_PICKS: &str = r#"--
{a:0, b:0}
{a:0, b:1}
{a:1, b:0}
{a:1, b:1}
{a:2, b:0}
{a:2, b:1}
--
{a:0, c:0}
{a:0, c:1}
{a:0, c:2}
{a:1, c:0}
{a:1, c:1}
{a:1, c:2}
{a:2, c:0}
{a:2, c:1}
{a:2, c:2}
--
{a:0, c:0}
{a:0, c:2}
{a:1, c:0}
{a:1, c:2}
{a:2, c:0}
{a:2, c:2}
--
{}
--
{c:0}
{c:2}
--
LayoutError: site: the pads of 5 choices' vias meet here, whose bound couples 243 combinations of their ways, more than 81: va, vb (x, y, one cut); va, vb (x, y, one cut); va, vb (x, y, one cut); va, vb (x, y, one cut); va, vb (x, y, one cut); the bound reads every way of each, whatever is stated, so draw fewer vias' pads here, of fewer choices
--
LayoutError: site: the pads of 5 choices' vias meet here, whose bound couples 243 combinations of their ways, more than 81: va, vb (x, y, one cut); va, vb (x, y, one cut); va, vb (x, y, one cut); va, vb (x, y, one cut); va, vb (x, y, one cut); state the rooms of some of their vias (two_cuts, single_cuts), which keep one way each
--
LayoutError: site: the pads of 5 choices' vias meet here, whose bound couples 162 combinations of their ways, more than 81: va, vb (x, y, one cut); va, vb (x, y, one cut); va, vb (x, y, one cut); va, vb (x, y, one cut); vc (x, one cut); the bound reads every way of each, whatever is stated, so draw fewer vias' pads here, of fewer choices"#;

/// What the Python's `free_groups` gives on these cases (scratch/vias/probe.py).
const FREE_GROUPS: &str = r#"--
group f1 f2: {f1:1, f2:0} {f1:2, f2:1}
group f3: {f3:0} {f3:1} {f3:2}
--
group f4 f5: {f4:0, f5:0}
--
group f1: {f1:0} {f1:1} {f1:2}
group f4 f5: {f4:0, f5:0}
group f3: {f3:0} {f3:1} {f3:2}
--"#;

/// What the Python's `free_picks` gives on these cases (scratch/vias/probe.py).
const FREE_PICKS: &str = r#"--
{f1:1, f2:0, f3:0}
{f1:1, f2:0, f3:1}
{f1:1, f2:0, f3:2}
{f1:2, f2:1, f3:0}
{f1:2, f2:1, f3:1}
{f1:2, f2:1, f3:2}
--
{f4:0, f5:0, f3:0}
{f4:0, f5:0, f3:1}
{f4:0, f5:0, f3:2}
--
LayoutError: site: the pads of 5 groups' vias meet here, whose bound before the solve couples 243 combinations of their ways, more than 81: w0 (x, y, one cut); w1 (x, y, one cut); w2 (x, y, one cut); w3 (x, y, one cut); w4 (x, y, one cut); the bound reads every way of each group, whatever is stated, so draw fewer vias' pads here, of fewer groups
--
{f1:0, f4:0, f5:0}
{f1:1, f4:0, f5:0}
{f1:2, f4:0, f5:0}"#;

/// What the Python's `pin_windows` gives on these cases (scratch/vias/probe.py).
const PIN_WINDOWS: &str = r#"--
edges:
  $zero -> pa.x 80 'pa: lower x' [pa] ''
  pa.x -> $zero -500 'pa: upper x' [pa] ''
  $zero -> pb.x 1100 'pb: lower x' [pb] ''
  pb.x -> $zero -1500 'pb: upper x' [pb] ''
  $zero -> rail.x -1930 'rail: lower x' [rail] ''
  rail.x -> $zero -2100 'rail: upper x' [rail] ''
  $zero -> pe.x 3100 'pe: lower x' [pe] ''
  pe.x -> $zero -3300 'pe: upper x' [pe] ''
  $zero -> pf.x 4090 'pf: lower x' [pf] ''
  pf.x -> $zero -4500 'pf: upper x' [pf] ''
sums:
objective: 
extent: 
by ca.0:
  $row.r -> pa.x 0 'pa: lower x' [pa]
  pa.x -> $row.r -400 'pa: upper x' [pa]
  $row.r -> pf.x 4000 'pf: lower x' [pf]
  pf.x -> $row.r -4400 'pf: upper x' [pf]
by ca.1:
  $row.r -> pa.x -10 'pa: lower x' [pa]
  pa.x -> $row.r -390 'pa: upper x' [pa]
  $row.r -> pf.x 3990 'pf: lower x' [pf]
  pf.x -> $row.r -4390 'pf: upper x' [pf]
by ca.2:
  $row.r -> pa.x -20 'pa: lower x' [pa]
  pa.x -> $row.r -380 'pa: upper x' [pa]
  $row.r -> pa.x 401 'pa: too wide' [pa]
  $row.r -> pf.x 3980 'pf: lower x' [pf]
  pf.x -> $row.r -4380 'pf: upper x' [pf]
  $row.r -> pf.x 4401 'pf: too wide' [pf]
by cr1.0:
by cr1.1:
by cr1.2:
by cr2.0:
  $row.r -> pf.x 4000 'pf: lower x' [pf]
  pf.x -> $row.r -4400 'pf: upper x' [pf]
by cr2.1:
  $row.r -> pf.x 3990 'pf: lower x' [pf]
  pf.x -> $row.r -4390 'pf: upper x' [pf]
joint {cr1:0, cr2:0}:
  $row.r -> rail.x -2000 'rail: lower x' [rail]
  rail.x -> $row.r -2000 'rail: upper x' [rail]
joint {cr1:0, cr2:1}:
  $row.r -> rail.x -2010 'rail: lower x' [rail]
  rail.x -> $row.r -1990 'rail: upper x' [rail]
joint {cr1:1, cr2:0}:
  $row.r -> rail.x -2010 'rail: lower x' [rail]
  rail.x -> $row.r -1990 'rail: upper x' [rail]
joint {cr1:1, cr2:1}:
  $row.r -> rail.x -2020 'rail: lower x' [rail]
  rail.x -> $row.r -1980 'rail: upper x' [rail]
  $row.r -> rail.x 2001 'rail: too wide' [rail]
joint {cr1:2, cr2:0}:
  $row.r -> rail.x -2020 'rail: lower x' [rail]
  rail.x -> $row.r -1980 'rail: upper x' [rail]
  $row.r -> rail.x 2001 'rail: too wide' [rail]
joint {cr1:2, cr2:1}:
  $row.r -> rail.x -2030 'rail: lower x' [rail]
  rail.x -> $row.r -1970 'rail: upper x' [rail]
dropped ca.2: pf's native pin window holds no pad of one cut
barred {cr1:1, cr2:1}: rail's native pin window holds no pad of y, one cut
barred {cr1:2, cr2:0}: rail's native pin window holds no pad of one cut, x
--
LayoutError: pe: terminal has no incident segment or via on its layer
edges:
  $zero -> pa.x 80 'pa: lower x' [pa] ''
  pa.x -> $zero -500 'pa: upper x' [pa] ''
  $zero -> pb.x 1100 'pb: lower x' [pb] ''
  pb.x -> $zero -1500 'pb: upper x' [pb] ''
  $zero -> rail.x -1930 'rail: lower x' [rail] ''
  rail.x -> $zero -2100 'rail: upper x' [rail] ''
sums:
objective: 
extent: 
by ca.0:
  $row.r -> pa.x 0 'pa: lower x' [pa]
  pa.x -> $row.r -400 'pa: upper x' [pa]
by ca.1:
  $row.r -> pa.x -10 'pa: lower x' [pa]
  pa.x -> $row.r -390 'pa: upper x' [pa]
by ca.2:
  $row.r -> pa.x -20 'pa: lower x' [pa]
  pa.x -> $row.r -380 'pa: upper x' [pa]
  $row.r -> pa.x 401 'pa: too wide' [pa]
by cr1.0:
by cr1.1:
by cr1.2:
by cr2.0:
by cr2.1:
joint {cr1:0, cr2:0}:
  $row.r -> rail.x -2000 'rail: lower x' [rail]
  rail.x -> $row.r -2000 'rail: upper x' [rail]
joint {cr1:0, cr2:1}:
  $row.r -> rail.x -2010 'rail: lower x' [rail]
  rail.x -> $row.r -1990 'rail: upper x' [rail]
joint {cr1:1, cr2:0}:
  $row.r -> rail.x -2010 'rail: lower x' [rail]
  rail.x -> $row.r -1990 'rail: upper x' [rail]
joint {cr1:1, cr2:1}:
  $row.r -> rail.x -2020 'rail: lower x' [rail]
  rail.x -> $row.r -1980 'rail: upper x' [rail]
  $row.r -> rail.x 2001 'rail: too wide' [rail]
joint {cr1:2, cr2:0}:
  $row.r -> rail.x -2020 'rail: lower x' [rail]
  rail.x -> $row.r -1980 'rail: upper x' [rail]
  $row.r -> rail.x 2001 'rail: too wide' [rail]
joint {cr1:2, cr2:1}:
  $row.r -> rail.x -2030 'rail: lower x' [rail]
  rail.x -> $row.r -1970 'rail: upper x' [rail]
dropped ca.2: pa's native pin window holds no pad of one cut
barred {cr1:1, cr2:1}: rail's native pin window holds no pad of y, one cut
barred {cr1:2, cr2:0}: rail's native pin window holds no pad of one cut, x"#;

/// What the Python's `choose_cuts` gives on these cases (scratch/vias/probe.py).
const CHOOSE_CUTS: &str = r#"--
level the fewest single cuts: $binary.cuts.c1.2=2, $binary.cuts.c2.1=2, $binary.cuts.c4.2=1
level the pads' line ends: $binary.cuts.c1.0=2
preference: $binary.cuts.c1.1=1, $binary.cuts.c1.2=1, $binary.cuts.c2.0=1, $binary.cuts.c2.1=1
ties: $binary.cuts.c1.2, $binary.cuts.c1.1, $binary.cuts.c2.1, $binary.cuts.c4.2
option c1.0 $binary.cuts.c1.0: v1.x -> v2.x 400 'c1 x' [v1, v2]; $row.r -> v1.y 23 'c1 row' [v1]
option c1.1 $binary.cuts.c1.1: v1.x -> v2.x 200 'c1 y' [v1, v2]; v1.x -> v2.x 260 'c1 y2' [v1, v2]
option c1.2 $binary.cuts.c1.2: v1.y -> v1.y -5 'self' [v1]; v1.x -> v2.x 100 'c1 one' [v1, v2]
option c2.0 $binary.cuts.c2.0: v3.x -> p.x 50 'c2 x' [v3]
option c2.1 $binary.cuts.c2.1: p.x -> v3.x 7 'c2 one' [v3]
option c3.0 $binary.cuts.c3.0: 
option c4.0 $binary.cuts.c4.0: v5.y -> p.y 10 'c4 x' [v5]
option c4.2 $binary.cuts.c4.2: v5.y -> p.y 20 'c4 one' [v5]
rows:
  $binary.cuts.c1.0*1 $binary.cuts.c1.1*1 $binary.cuts.c1.2*1 [1, 1] 'c1: one way of its cuts' [v2, v1]
  v2.x*1 v1.x*-1 $binary.cuts.c1.0*-80 $binary.cuts.c1.1*-52 $binary.cuts.c1.2*-20 [0, None] 'c1 x' [v1, v2]
  v1.y*1 $zero*-1 $binary.cuts.c1.0*-25 $binary.cuts.c1.1*20001 $binary.cuts.c1.2*20001 [0, None] 'c1 row' [v1]
  $binary.cuts.c2.0*1 $binary.cuts.c2.1*1 [1, 1] 'c2: one way of its cuts' [v3]
  p.x*1 v3.x*-1 $binary.cuts.c2.0*-10 $binary.cuts.c2.1*20001 [0, None] 'c2 x' [v3]
  v3.x*1 p.x*-1 $binary.cuts.c2.0*20001 $binary.cuts.c2.1*-2 [0, None] 'c2 one' [v3]
  $binary.cuts.c4.0*1 $binary.cuts.c4.2*1 [1, 1] 'c4: one way of its cuts' [v5]
  p.y*1 v5.y*-1 $binary.cuts.c4.0*-2 $binary.cuts.c4.2*-4 [0, None] 'c4 x' [v5]
  q.y*1 v5.y*-1 $binary.side.2.1*-20001 [-19995, None] 'below q' [v5]
  $binary.side.2.1*1 $binary.cuts.c4.0*-1 [0, 0] 'v5 near q' [v5]
  $binary.cuts.c1.1*-1 [0, 0] 'v1 ruled out' [v1]
  r.x*1 v4.x*-1 $binary.side.5.0*-20001 [-19999, None] 'c3 side' [v4]
  $binary.side.5.0*1 [1, 1] 'v4 near r' [v4]
  q2.y*1 v1.y*-1 $binary.side.6.1*-20001 [-19999, None] 'below q2' [v1]
  $binary.side.6.1*1 $binary.cuts.c1.1*-1 [0, 0] 'v1 then q2' [v1]
binaries: $binary.cuts.c1.0, $binary.cuts.c1.1, $binary.cuts.c1.2, $binary.cuts.c2.0, $binary.cuts.c2.1, $binary.cuts.c4.0, $binary.cuts.c4.2, $binary.side.2.1, $binary.side.5.0, $binary.side.6.1
sides: 2: 1=$binary.side.2.1; 5: 0=$binary.side.5.0; 6: 1=$binary.side.6.1
determined: ['$binary.cuts.c1.1', '$binary.cuts.c1.2'] -> ['$binary.cuts.c1.0']; ['v1.x', 'v1.y', '$binary.cuts.c1.0', '$binary.cuts.c1.1', '$binary.cuts.c1.2'] -> ['$pad.v1.m1.x0', '$pad.v1.m1.x1']; ['$binary.cuts.c2.1'] -> ['$binary.cuts.c2.0']; ['$binary.cuts.c4.2'] -> ['$binary.cuts.c4.0']
edges:
  v1.x -> q.x 300 'apart' [v1] ''
  q.y -> v1.y 0 'q below' [v1] ''
  v4.x -> p.x 15 'c3' [v4] ''
sums:
  $binary.cuts.c1.0*1 $binary.cuts.c1.1*1 $binary.cuts.c1.2*1 [1, 1] 'c1: one way of its cuts' [v2, v1]
  v2.x*1 v1.x*-1 $binary.cuts.c1.0*-80 $binary.cuts.c1.1*-52 $binary.cuts.c1.2*-20 [0, None] 'c1 x' [v1, v2]
  v1.y*1 $zero*-1 $binary.cuts.c1.0*-25 $binary.cuts.c1.1*20001 $binary.cuts.c1.2*20001 [0, None] 'c1 row' [v1]
  $binary.cuts.c2.0*1 $binary.cuts.c2.1*1 [1, 1] 'c2: one way of its cuts' [v3]
  p.x*1 v3.x*-1 $binary.cuts.c2.0*-10 $binary.cuts.c2.1*20001 [0, None] 'c2 x' [v3]
  v3.x*1 p.x*-1 $binary.cuts.c2.0*20001 $binary.cuts.c2.1*-2 [0, None] 'c2 one' [v3]
  $binary.cuts.c4.0*1 $binary.cuts.c4.2*1 [1, 1] 'c4: one way of its cuts' [v5]
  p.y*1 v5.y*-1 $binary.cuts.c4.0*-2 $binary.cuts.c4.2*-4 [0, None] 'c4 x' [v5]
  q.y*1 v5.y*-1 $binary.side.2.1*-20001 [-19995, None] 'below q' [v5]
  $binary.side.2.1*1 $binary.cuts.c4.0*-1 [0, 0] 'v5 near q' [v5]
  $binary.cuts.c1.1*-1 [0, 0] 'v1 ruled out' [v1]
  r.x*1 v4.x*-1 $binary.side.5.0*-20001 [-19999, None] 'c3 side' [v4]
  $binary.side.5.0*1 [1, 1] 'v4 near r' [v4]
  q2.y*1 v1.y*-1 $binary.side.6.1*-20001 [-19999, None] 'below q2' [v1]
  $binary.side.6.1*1 $binary.cuts.c1.1*-1 [0, 0] 'v1 then q2' [v1]
objective: 
extent: 
--
level the fewest single cuts: $binary.cuts.c1.2=2, $binary.cuts.c4.2=1
level the pads' line ends: $binary.cuts.c1.0=2
preference: $binary.cuts.c1.2=1
ties: $binary.cuts.c1.2, $binary.cuts.c4.2
option c1.0 $binary.cuts.c1.0: v1.x -> v2.x 400 'c1 x' [v1, v2]; $row.r -> v1.y 23 'c1 row' [v1]
option c1.2 $binary.cuts.c1.2: v1.y -> v1.y -5 'self' [v1]; v1.x -> v2.x 100 'c1 one' [v1, v2]
option c2.1 $binary.cuts.c2.1: 
option c3.0 $binary.cuts.c3.0: 
option c4.0 $binary.cuts.c4.0: v5.y -> p.y 10 'c4 x' [v5]
option c4.2 $binary.cuts.c4.2: v5.y -> p.y 20 'c4 one' [v5]
rows:
  $binary.cuts.c1.0*1 $binary.cuts.c1.2*1 [1, 1] 'c1: one way of its cuts' [v2, v1]
  v2.x*1 v1.x*-1 $binary.cuts.c1.0*-80 $binary.cuts.c1.2*-20 [0, None] 'c1 x' [v1, v2]
  v1.y*1 $zero*-1 $binary.cuts.c1.0*-25 $binary.cuts.c1.2*20001 [0, None] 'c1 row' [v1]
  $binary.cuts.c4.0*1 $binary.cuts.c4.2*1 [1, 1] 'c4: one way of its cuts' [v5]
  p.y*1 v5.y*-1 $binary.cuts.c4.0*-2 $binary.cuts.c4.2*-4 [0, None] 'c4 x' [v5]
  v3.x*1 v1.x*-1 $binary.cuts.c1.2*-20001 [-19995, None] 'joint' [v1, v3]
  $binary.cuts.c1.2*-1 [0, None] 'joint self' [v3]
  v5.x*1 v4.x*-1 $binary.cuts.c4.0*-20001 [-19998, None] 'joint fixed' [v4, v5]
  $binary.cuts.c1.0*-1 [0, None] 'both barred' []
  q.y*1 v5.y*-1 $binary.side.2.1*-20001 [-19995, None] 'below q' [v5]
  $binary.side.2.1*1 $binary.cuts.c4.0*-1 [0, 0] 'v5 near q' [v5]
  r.x*1 v4.x*-1 $binary.side.5.0*-20001 [-19999, None] 'c3 side' [v4]
  $binary.side.5.0*1 [1, 1] 'v4 near r' [v4]
binaries: $binary.cuts.c1.0, $binary.cuts.c1.2, $binary.cuts.c4.0, $binary.cuts.c4.2, $binary.side.2.1, $binary.side.5.0
sides: 2: 1=$binary.side.2.1; 5: 0=$binary.side.5.0
determined: ['$binary.cuts.c1.2'] -> ['$binary.cuts.c1.0']; ['v1.x', 'v1.y', '$binary.cuts.c1.0', '$binary.cuts.c1.2'] -> ['$pad.v1.m1.x0', '$pad.v1.m1.x1']; ['$binary.cuts.c4.2'] -> ['$binary.cuts.c4.0']
edges:
  v1.x -> q.x 300 'apart' [v1] ''
  q.y -> v1.y 0 'q below' [v1] ''
  p.x -> v3.x 10 'c2 one' [v3] ''
  v4.x -> p.x 15 'c3' [v4] ''
sums:
  $binary.cuts.c1.0*1 $binary.cuts.c1.2*1 [1, 1] 'c1: one way of its cuts' [v2, v1]
  v2.x*1 v1.x*-1 $binary.cuts.c1.0*-80 $binary.cuts.c1.2*-20 [0, None] 'c1 x' [v1, v2]
  v1.y*1 $zero*-1 $binary.cuts.c1.0*-25 $binary.cuts.c1.2*20001 [0, None] 'c1 row' [v1]
  $binary.cuts.c4.0*1 $binary.cuts.c4.2*1 [1, 1] 'c4: one way of its cuts' [v5]
  p.y*1 v5.y*-1 $binary.cuts.c4.0*-2 $binary.cuts.c4.2*-4 [0, None] 'c4 x' [v5]
  v3.x*1 v1.x*-1 $binary.cuts.c1.2*-20001 [-19995, None] 'joint' [v1, v3]
  $binary.cuts.c1.2*-1 [0, None] 'joint self' [v3]
  v5.x*1 v4.x*-1 $binary.cuts.c4.0*-20001 [-19998, None] 'joint fixed' [v4, v5]
  $binary.cuts.c1.0*-1 [0, None] 'both barred' []
  q.y*1 v5.y*-1 $binary.side.2.1*-20001 [-19995, None] 'below q' [v5]
  $binary.side.2.1*1 $binary.cuts.c4.0*-1 [0, 0] 'v5 near q' [v5]
  r.x*1 v4.x*-1 $binary.side.5.0*-20001 [-19999, None] 'c3 side' [v4]
  $binary.side.5.0*1 [1, 1] 'v4 near r' [v4]
objective: 
extent: 
--
UnspecifiedGeometry: c3: native metal rules out every room for its cuts: metal at v4
--
UnspecifiedGeometry: c3: c3 barred"#;

/// What the Python's `chosen_footprints` gives on these cases (scratch/vias/probe.py).
const CHOSEN_FOOTPRINTS: &str = r#"--
u m2 n u.x-100 u.y-100 u.x+100 u.y+100 joins=[u] of=[]
v via1 n v.x-200 v.y-75 v.x-50 v.y+75 joins=[] of=[]
v m1 n v.x-230 v.y-100 v.x+230 v.y+100 joins=[$run:s, p] of=[]
v m2 n v.x-1 v.y-1 v.x+1 v.y+1 joins=[p] of=[]
w m1 n w.x+0 w.y+0 w.x+10 w.y+10 joins=[q] of=[]
--
u m2 n u.x-100 u.y-100 u.x+100 u.y+100 joins=[u] of=[]
v via1 n v.x-75 v.y-75 v.x+75 v.y+75 joins=[] of=[]
w m1 n w.x+0 w.y+0 w.x+20 w.y+20 joins=[q] of=[]"#;

/// What the Python's `two_cuts` gives on these cases (scratch/vias/probe.py).
const TWO_CUTS: &str = r#"--
via2: (-385, -185, 385, 185)
--
via3: (-190, -390, 190, 390)
--
via2: (-1000, -1000, 1000, 1000)
--
via2: (-185, -385, 185, 385)
via3: (-190, -390, 190, 390)
--
--
via2: (-385, -185, 385, 185)
--
via2: (-385, -185, 385, 185)
--
via2: (-385, -185, 385, 185)
--
via2: (-385, -185, 385, 185)
--
via2: (-385, -185, 385, 185)
--
via2: (-385, -185, 385, 185)
--
via2: (-385, -185, 385, 185)
--
via2: (-385, -185, 385, 185)
--
via2: (-385, -185, 385, 185)
--
via2: (-385, -185, 385, 185)
--
via2: (-385, -185, 385, 185)
--
via2: (-385, -185, 385, 185)
--
via2: (-385, -185, 385, 185)
--
via2: (-385, -185, 385, 185)
--
via2: (-385, -185, 385, 185)
--
via2: (-385, -185, 385, 185)
--
via2: (-385, -185, 385, 185)
--
via2: (-385, -185, 385, 185)
--
via2: (-385, -185, 385, 185)
--
via2: (-388, -200, 388, 200)
--
via2: (-400, -200, 400, 200)
--
via2: (-413, -200, 413, 200)
--
via2: (-425, -200, 425, 200)
--
via2: (-438, -200, 438, 200)
--
via2: (-450, -200, 450, 200)
--
via2: (-463, -200, 463, 200)
--
via2: (-475, -200, 475, 200)
--
via2: (-488, -200, 488, 200)
within sky130A m2 {'via2': 'x'}: (0, 0, 1, 1)
within sky130A m2 {'via2': 'y'}: (0, 0, 1, 1)
within sky130A m2 {}: (0, 0, 1, 1)
within elsewhere sky130A m2: 0
--
via1: (-320, -160, 320, 160)
--
via1: (-160, -320, 160, 320)
--
via1: (-1000, -1000, 1000, 1000)
--
via1: (-160, -320, 160, 320)
--
--
via1: (-320, -160, 320, 160)
--
via1: (-320, -160, 320, 160)
--
via1: (-320, -160, 320, 160)
--
via1: (-320, -160, 320, 160)
--
via1: (-320, -160, 320, 160)
--
via1: (-320, -160, 320, 160)
--
via1: (-320, -160, 320, 160)
--
via1: (-320, -160, 320, 160)
--
via1: (-320, -160, 320, 160)
--
via1: (-320, -160, 320, 160)
--
via1: (-320, -160, 320, 160)
--
via1: (-320, -160, 320, 160)
--
via1: (-320, -160, 320, 160)
--
via1: (-320, -160, 320, 160)
--
via1: (-325, -200, 325, 200)
--
via1: (-338, -200, 338, 200)
--
via1: (-350, -200, 350, 200)
--
via1: (-363, -200, 363, 200)
--
via1: (-375, -200, 375, 200)
--
via1: (-388, -200, 388, 200)
--
via1: (-400, -200, 400, 200)
--
via1: (-413, -200, 413, 200)
--
via1: (-425, -200, 425, 200)
--
via1: (-438, -200, 438, 200)
--
via1: (-450, -200, 450, 200)
--
via1: (-463, -200, 463, 200)
--
via1: (-475, -200, 475, 200)
--
via1: (-488, -200, 488, 200)
within sky130A m1 {'via1': 'x'}: (0, 0, 1, 1)
within sky130A m1 {'via1': 'y'}: (0, 0, 1, 1)
within sky130A m1 {}: (0, 0, 1, 1)
within elsewhere sky130A m1: 0
--
via2: (-450, -190, 450, 190)
--
via3: (-190, -450, 190, 450)
--
via2: (-1000, -1000, 1000, 1000)
--
via2: (-190, -450, 190, 450)
via3: (-190, -450, 190, 450)
--
--
via2: (-450, -190, 450, 190)
--
via2: (-450, -190, 450, 190)
--
via2: (-450, -190, 450, 190)
--
via2: (-450, -190, 450, 190)
--
via2: (-450, -190, 450, 190)
--
via2: (-450, -190, 450, 190)
--
via2: (-450, -190, 450, 190)
--
via2: (-450, -190, 450, 190)
--
via2: (-450, -190, 450, 190)
--
via2: (-450, -190, 450, 190)
--
via2: (-450, -190, 450, 190)
--
via2: (-450, -190, 450, 190)
--
via2: (-450, -190, 450, 190)
--
via2: (-450, -190, 450, 190)
--
via2: (-450, -190, 450, 190)
--
via2: (-450, -190, 450, 190)
--
via2: (-450, -190, 450, 190)
--
via2: (-450, -190, 450, 190)
--
via2: (-450, -190, 450, 190)
--
via2: (-450, -190, 450, 190)
--
via2: (-450, -190, 450, 190)
--
via2: (-450, -190, 450, 190)
--
via2: (-450, -190, 450, 190)
--
via2: (-450, -190, 450, 190)
--
via2: (-450, -200, 450, 200)
--
via2: (-463, -200, 463, 200)
--
via2: (-475, -200, 475, 200)
--
via2: (-488, -200, 488, 200)
within gf180mcuD m2 {'via2': 'x'}: (0, 0, 1, 1)
within gf180mcuD m2 {'via2': 'y'}: (0, 0, 1, 1)
within gf180mcuD m2 {}: (0, 0, 1, 1)
within elsewhere gf180mcuD m2: 0
--
via1: (-450, -190, 450, 190)
--
via1: (-190, -450, 190, 450)
--
via1: (-1000, -1000, 1000, 1000)
--
via1: (-190, -450, 190, 450)
--
--
via1: (-450, -190, 450, 190)
--
via1: (-450, -190, 450, 190)
--
via1: (-450, -190, 450, 190)
--
via1: (-450, -190, 450, 190)
--
via1: (-450, -190, 450, 190)
--
via1: (-450, -190, 450, 190)
--
via1: (-450, -190, 450, 190)
--
via1: (-450, -190, 450, 190)
--
via1: (-450, -190, 450, 190)
--
via1: (-450, -190, 450, 190)
--
via1: (-450, -190, 450, 190)
--
via1: (-450, -190, 450, 190)
--
via1: (-450, -190, 450, 190)
--
via1: (-450, -190, 450, 190)
--
via1: (-450, -190, 450, 190)
--
via1: (-450, -190, 450, 190)
--
via1: (-450, -190, 450, 190)
--
via1: (-450, -190, 450, 190)
--
via1: (-450, -190, 450, 190)
--
via1: (-450, -190, 450, 190)
--
via1: (-450, -190, 450, 190)
--
via1: (-450, -190, 450, 190)
--
via1: (-450, -190, 450, 190)
--
via1: (-450, -190, 450, 190)
--
via1: (-450, -200, 450, 200)
--
via1: (-463, -200, 463, 200)
--
via1: (-475, -200, 475, 200)
--
via1: (-488, -200, 488, 200)
within gf180mcuD m1 {'via1': 'x'}: (0, 0, 1, 1); (-510, -250, 510, 250)
within gf180mcuD m1 {'via1': 'y'}: (0, 0, 1, 1); (-250, -510, 250, 510)
within gf180mcuD m1 {}: (0, 0, 1, 1)
within elsewhere gf180mcuD m1: 0"#;

// ---------------------------------------------------------------------------
// Values past 64 bits, refused where a 64-bit type takes them, each on both
// sides of its boundary, in the words of past_64_bits_test.py.

const MOST: i128 = i64::MAX as i128;

#[test]
fn a_near_pairs_relaxation_past_64_bits_is_refused_where_its_row_is_made() {
    // A choice of two options with no differences, and a pad near a shape
    // whose first side the differences leave open, its row relaxed by
    // `big`, and whose second side already holds, which drops that row:
    // refused where `big`'s grid steps pass 64 bits, as the row holds them
    // as a coefficient (the review's case, which the Rust narrowed).
    let graph = Graph {
        nodes: vec![Node {
            kind: Some(Kind::Via(Box::new(Via {
                name: "v".into(),
                bottom: "m1".into(),
                top: "m2".into(),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let c = CutChoice {
        name: "v".into(),
        members: vec![("v".into(), BTreeSet::from(["via".to_string()]))],
        options: vec![vec![("via".into(), Way::X)], vec![("via".into(), Way::Y)]],
        axis: None,
        line: None,
        left_out: BTreeSet::new(),
        free: String::new(),
    };
    let near = NearPair {
        via: "v".into(),
        ways: BTreeSet::from([Way::X]),
        sides: vec![
            d("a", "b", 5, "first", &["v"]),
            d("$zero", "$zero", 0, "held", &["v"]),
        ],
        why: "near".into(),
        layer: String::new(),
        other: None,
        base: None,
    };
    for (big, refused) in [(5 * (MOST + 1), false), (5 * (MOST + 1) + 1, true)] {
        let mut options = OptionRows::default();
        options.by.insert("v".into(), vec![vec![], vec![]]);
        let mut cs = Constraints::new(5, &[], metric::Native);
        let found = choose_cuts(
            &mut cs,
            &graph,
            std::slice::from_ref(&c),
            &options,
            &Ordered::new(),
            std::slice::from_ref(&near),
            big,
        );
        if refused {
            assert_eq!(
                found.map(|d| d.rows.len()),
                Err(Error::Layout(format!(
                    "first: $binary.side.0.0's coefficient {}, past the 64 bits in which the \
                     solve holds a row",
                    -MOST - 2
                )))
            );
        } else {
            assert_eq!(found.map(|d| d.rows.len()), Ok(1));
        }
    }
}

#[test]
fn two_cuts_region_left_empty_is_refused() {
    // drawable_test.py's, the Python's answers: sky130A's via1, 150 nm
    // wide, its pads' inset 85 nm: two cuts side by side 470 nm apart below
    // 0 leave a region 0 nm long, refused, and 465 nm 5 nm.
    let v = Via {
        name: "v".into(),
        bottom: "m1".into(),
        top: "m2".into(),
        ..Default::default()
    };
    let axes = ordered(vec![("via1".to_string(), Way::X)]);
    for (space, refused) in [(-470, true), (-465, false)] {
        let mut descriptor = tech("sky130A").pdk().clone();
        for c in descriptor
            .layout
            .get_or_insert_default()
            .cuts
            .iter_mut()
            .filter(|c| c.name == "via1")
        {
            c.space_nm = space;
        }
        let tech = Tech::new(descriptor).expect("the rules");
        let found = two_cuts(&tech, &v, &Ordered::new(), &axes, None);
        if refused {
            assert_eq!(
                found.map(|r| r.len()),
                Err(Error::Layout(
                    "v: two via1 cuts side by side, 150 nm wide and -470 nm apart, and their pads' \
                     inset, 85 nm, leave their region 0 by 320 nm, empty"
                        .into()
                ))
            );
        } else {
            assert_eq!(found.map(|r| r.len()), Ok(1));
        }
    }
}

#[test]
fn a_row_of_cuts_is_counted_in_64_bits() {
    // At 64 bits less a micron the rules count the cuts; past them by one
    // the length is refused.
    let tech = tech("sky130A");
    let v = Via {
        name: "v".into(),
        bottom: "m1".into(),
        top: "m2".into(),
        ..Default::default()
    };
    let index = tech.stack("m1", "m2").expect("a stack")[0];
    let cut = tech.pdk().layout.cuts[index].name.clone();
    let inset = 2 * i128::from(
        ["m1", "m2"]
            .iter()
            .map(|l| tech.enclosure(l, &cut).expect("an enclosure").ends)
            .max()
            .expect("an end"),
    );
    let axes = ordered(vec![(cut.clone(), Way::X)]);
    for (width, refused) in [(MOST - 1_000_000 + inset, false), (MOST + inset + 1, true)] {
        let regions = ordered(vec![(
            cut.clone(),
            Region {
                x0: 0,
                y0: -200,
                x1: width,
                y1: 200,
            },
        )]);
        let found = two_cuts(&tech, &v, &regions, &axes, None);
        if refused {
            assert_eq!(
                found.map(|r| r.len()),
                Err(Error::Layout(format!(
                    "v: a row of {cut} {} nm long, past the 64 bits in which the rules take a \
                     length",
                    MOST + 1
                )))
            );
        } else {
            assert_eq!(found.map(|r| r.len()), Ok(1));
        }
    }
}
