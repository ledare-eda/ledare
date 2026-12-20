// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Conditional option feasibility and named joint-site limits, derived on
//! small inputs. The remaining footprints' and windows' checks against
//! recorded texts are apart from these solved contracts; no recorded pick
//! or joint row is their oracle.

use std::collections::BTreeSet;

use buffa::Message;
use exact::Ordered;
use graph_rust_proto::ledare::routing::{Node, Via};
use ledare_literals::quoted;
use pdk_rust_proto::ledare::Pdk;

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

/// A choice of `members`' cuts `cuts`, an option for each of `ways`.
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

#[path = "via_rows_choice_tests.rs"]
mod choice_tests;

// ---------------------------------------------------------------------------
// The text of the answers, as the recorded texts write them.

fn w(d: &Wide) -> String {
    format!(
        "{} -> {} {} {} [{}]",
        d.before,
        d.after,
        d.distance,
        quoted(&d.reason),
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
        quoted(&r.reason),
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
        quoted(&e.reason),
        e.names.join(", "),
        quoted(&e.source)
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
        Error::Budget(text) => format!("BudgetExhausted: {text}"),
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

/// `lines` against the recorded `expected`, line by line.
fn check(lines: &[String], expected: &str) {
    let found = lines.join("\n");
    if found != expected {
        for (i, (a, b)) in found.lines().zip(expected.lines()).enumerate() {
            assert_eq!(a, b, "line {i}");
        }
        assert_eq!(found.lines().count(), expected.lines().count(), "{found}");
    }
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
        let (fps, variables, rows) = choice_footprints("v", "n", &options, "pa", 5, "pad");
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

/// A pin's window's differences, a stand-in for the lowering's: by the sum
/// of the pick's options, its window contradictory where it is 2.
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
fn cut_regions_and_matched_squares_enclose_the_drawn_cuts_on_odd_grids() {
    use pdk_rust_proto::ledare::{CutEnclosure, MatchedCutRules, matched_cuts};
    // Preserve the 1 nm case: 2*5+3=13 by 5, with 2 nm insets.
    // On a 3 nm grid, 2*3+3=9 by 3 has ideal lows (-4,-1),
    // snapped to (-6,-3); its drawn bound is (-6,-3)-(3,0).
    // Test zero and nonzero insets: each region must contain what is
    // actually drawn, and each matched square must enclose those cuts.
    for (grid, size, space, inset, least, bound) in [
        (1, 5, 3, 2, 2, (-6, -2, 7, 3)),
        (3, 3, 3, 0, 9, (-6, -3, 3, 0)),
        (3, 3, 3, 9, 9, (-6, -3, 3, 0)),
    ] {
        let mut pdk = tech("sky130A").pdk().clone();
        pdk.grid_nm = grid;
        let layout = pdk.layout.get_or_insert_default();
        let cut = layout
            .cuts
            .iter_mut()
            .find(|c| c.name == "via1")
            .expect("via1");
        cut.size_nm = size;
        cut.space_nm = space;
        for rule in &mut layout.rules {
            if rule.other == "via1" && ["m1", "m2"].contains(&rule.layer.as_str()) {
                rule.enclosure_nm = Some(inset);
                rule.end_enclosure_nm = Some(inset);
            }
        }
        pdk.signoff
            .get_or_insert_default()
            .matched_cuts
            .get_or_insert_default()
            .answer = Some(matched_cuts::Answer::Limits(Box::new(MatchedCutRules {
            enclosures: vec![CutEnclosure {
                cut: "via1".into(),
                layer: "m1".into(),
                enclosure_nm: least,
                ..Default::default()
            }],
            ..Default::default()
        })));
        let tech = Tech::new(pdk).expect("odd-grid rules");
        let via = Via {
            name: "v".into(),
            bottom: "m1".into(),
            top: "m2".into(),
            at: Some("p".into()),
            ..Default::default()
        };
        let terminals = ordered(vec![("p".to_string(), s("m1", -100, -100, 100, 100))]);
        for axis in [Way::X, Way::Y] {
            let axes = ordered(vec![("via1".to_string(), axis)]);
            let regions = two_cuts(&tech, &via, &Ordered::new(), &axes, None).expect("two cuts");
            let region = *regions.get("via1").expect("cut region");
            let stack = primitives::Stack {
                regions: vec![("via1".into(), region.rect().expect("small region"))],
                ..Default::default()
            };
            let drawn = primitives::via(&tech, "m1", "m2", 0, 0, "n", &stack).expect("drawn via");
            let cuts: Vec<_> = drawn.iter().filter(|s| s.layer == "via1").collect();
            assert_eq!(cuts.len(), 2);
            let (x0, y0, x1, y1) = if axis == Way::X {
                bound
            } else {
                (bound.1, bound.0, bound.3, bound.2)
            };
            let expected = Region::of(&Rect::new(x0, y0, x1, y1));
            let mut within = ordered(vec![("p".to_string(), Vec::new())]);
            within_two(&tech, &via, &terminals, &axes, &mut within).expect("matched square");
            let square = within.get("p").expect("matched pin")[0];
            for cut in cuts {
                // All four edges, rather than a cut count or helper
                // coordinates alone, hold each caller to the drawing.
                for (window, margin) in [(region, inset), (square, least)] {
                    let r = cut.rect;
                    assert!(i128::from(r.x0) - window.x0 >= i128::from(margin));
                    assert!(i128::from(r.y0) - window.y0 >= i128::from(margin));
                    assert!(window.x1 - i128::from(r.x1) >= i128::from(margin));
                    assert!(window.y1 - i128::from(r.y1) >= i128::from(margin));
                }
            }
            assert_eq!(region, expected.grown(inset.into()));
            assert_eq!(square, expected.grown(least.into()));
        }
    }
}

#[test]
fn two_cut_regions_and_matched_pin_squares_follow_stack_axes_and_insets() {
    // Each tuple gives cut name, size, space, and maximum end enclosure
    // of its two conductors. SKY130: via2.1/.2=200/200, m2's end=85
    // exceeds m3's 65; via3.1/.2=200/200, m3's end=90 exceeds m4's 65;
    // via.1/.2=150/170, m1/m2's end=85. GF180: Vn.1/.2a=260/260,
    // Vn.3/.4's end enclosure=60. An around figure of 60 on the top
    // conductor never increases any of those maxima.
    type CutRule<'a> = (&'a str, i128, i128, i128);
    let cases: [(&str, &str, &str, &[CutRule<'_>], i128); 4] = [
        (
            "sky130A",
            "m2",
            "m4",
            &[("via2", 200, 200, 85), ("via3", 200, 200, 90)],
            0,
        ),
        ("sky130A", "m1", "m2", &[("via1", 150, 170, 85)], 0),
        (
            "gf180mcuD",
            "m2",
            "m4",
            &[("via2", 260, 260, 60), ("via3", 260, 260, 60)],
            0,
        ),
        // GF180 matched_vias: m1 around via1 encloses it by 120.
        ("gf180mcuD", "m1", "m2", &[("via1", 260, 260, 60)], 120),
    ];
    // On the 5 nm grid all cut spans are even multiples of 5: their
    // centred low edge is already on grid. For two cuts the along span
    // is 2*size+space+2*inset; across is size+2*inset. Computing the
    // inset only once or confusing X and Y changes the full rectangle.
    let two = |size: i128, space: i128, inset: i128, axis: Way| {
        let (long, short) = (2 * size + space + 2 * inset, size + 2 * inset);
        let (w, h) = if axis == Way::X {
            (long, short)
        } else {
            (short, long)
        };
        Region {
            x0: -w / 2,
            y0: -h / 2,
            x1: w / 2,
            y1: h / 2,
        }
    };
    for (pdk, bottom, top, rules, matched) in cases {
        let tech = tech(pdk);
        let v = Via {
            name: "v".into(),
            bottom: bottom.into(),
            top: top.into(),
            at: Some("pa".into()),
            ..Default::default()
        };
        let (first, size, space, inset) = rules[0];
        let last = rules.last().expect("a stack").0;
        let axes = |cut: &str, axis: Way| ordered(vec![(cut.to_string(), axis)]);
        let around = vec![(last.to_string(), vec![(top.to_string(), 60)])];
        let larger = vec![(last.to_string(), vec![(top.to_string(), 120)])];
        for (given, chosen, figure, expected) in [
            // No room given: construct just the named cut, in stack order.
            (
                Ordered::new(),
                axes(first, Way::X),
                None,
                ordered(vec![(first.to_string(), two(size, space, inset, Way::X))]),
            ),
            (Ordered::new(), axes(last, Way::Y), Some(&around), {
                let (cut, s, p, e) = *rules.last().expect("a cut");
                ordered(vec![(cut.to_string(), two(s, p, e, Way::Y))])
            }),
            // 120 exceeds every default inset here. SKY130 via3 along Y:
            // width=200+2*120=440, height=2*200+200+2*120=840,
            // hence (-220,-420,220,420), rather than default
            // (-190,-390,190,390). Ignoring `around` must change it.
            (Ordered::new(), axes(last, Way::Y), Some(&larger), {
                let (cut, s, p, e) = *rules.last().expect("a cut");
                ordered(vec![(cut.to_string(), two(s, p, e.max(120), Way::Y))])
            }),
            // A 2000-square holds at least two cuts after both insets.
            (
                ordered(vec![(
                    first.to_string(),
                    Region::of(&Rect::new(-1000, -1000, 1000, 1000)),
                )]),
                axes(first, Way::X),
                None,
                ordered(vec![(
                    first.to_string(),
                    Region::of(&Rect::new(-1000, -1000, 1000, 1000)),
                )]),
            ),
            // A 200-square cannot hold two: replace it and add other cuts.
            (
                ordered(vec![(
                    first.to_string(),
                    Region::of(&Rect::new(-100, -100, 100, 100)),
                )]),
                ordered(rules.iter().map(|r| (r.0.to_string(), Way::Y)).collect()),
                None,
                ordered(
                    rules
                        .iter()
                        .map(|&(c, s, p, e)| (c.to_string(), two(s, p, e, Way::Y)))
                        .collect(),
                ),
            ),
            (Ordered::new(), Ordered::new(), None, Ordered::new()),
        ] {
            let found = two_cuts(&tech, &v, &given, &chosen, figure).expect("regions");
            assert_eq!(
                found.iter().collect::<Vec<_>>(),
                expected.iter().collect::<Vec<_>>(),
                "{pdk} {bottom}"
            );
        }
        // Preserve all 28 original widths, including odd spans: the input
        // rectangle uses floor(-w/2) and w-floor(w/2), hence width w+1
        // for odd w. Its height is 400. In every stack 400-2*inset holds
        // one cut but not two, so two fit iff width-2*inset >= 2*size+space.
        // The original region is kept verbatim, never recentered, once it
        // suffices. Equality (GF180 w=900) must pass; a strict > fails it.
        for w in (300i64..1000).step_by(25) {
            let given = Region::of(&Rect::new(
                (-w).div_euclid(2),
                -200,
                w - w.div_euclid(2),
                200,
            ));
            // Derive width from the input parameter, independently of
            // Region::width: odd w makes the two rounded edges span w+1.
            let width = i128::from(w + w % 2);
            let expected = if width - 2 * inset >= 2 * size + space && 400 - 2 * inset >= size {
                given
            } else {
                two(size, space, inset, Way::X)
            };
            let found = two_cuts(
                &tech,
                &v,
                &ordered(vec![(first.to_string(), given)]),
                &axes(first, Way::X),
                None,
            )
            .expect("a region");
            assert_eq!(
                found
                    .iter()
                    .map(|(k, r)| (k.as_str(), *r))
                    .collect::<Vec<_>>(),
                vec![(first, expected)],
                "{pdk} {bottom} w={w}"
            );
            if pdk == "gf180mcuD" && w == 900 {
                // Available width=900-2*60=780=2*260+260 exactly;
                // height=400-2*60=280>=260. Keep the input rectangle,
                // including its extra height; recomputing would give
                // (-450,-190,450,190). A width short by 1 must fail.
                assert_eq!(
                    found.get(first),
                    Some(&Region {
                        x0: -450,
                        y0: -200,
                        x1: 450,
                        y1: 200
                    })
                );
            }
        }
        let terminals = ordered(vec![("pa".to_string(), s(bottom, -500, -500, 500, 500))]);
        let seed = Region::of(&Rect::new(0, 0, 1, 1));
        for axis in [Some(Way::X), Some(Way::Y), None] {
            let chosen = axis.map_or_else(Ordered::new, |axis| axes(first, axis));
            let mut within = ordered(vec![("pa".to_string(), vec![seed])]);
            within_two(&tech, &v, &terminals, &chosen, &mut within).expect("squares");
            let mut expected = vec![seed];
            if let Some(axis) = axis.filter(|_| matched > 0) {
                // Same cut span, now grown by matched enclosure 120;
                // via1 gives (780+240)x(260+240)=1020x500, or rotated.
                expected.push(two(size, space, matched, axis));
            }
            assert_eq!(within.get("pa"), Some(&expected), "{pdk} {bottom} {axis:?}");
        }
        let mut within = ordered(vec![("pa".to_string(), Vec::new())]);
        // Neither an unknown attachment pz nor an attachment whose layer
        // is below this via's bottom can receive a matched window.
        for elsewhere in [
            Via {
                at: Some("pz".into()),
                ..v.clone()
            },
            Via {
                bottom: top.into(),
                top: "m5".into(),
                ..v.clone()
            },
        ] {
            within_two(
                &tech,
                &elsewhere,
                &terminals,
                &axes(first, Way::X),
                &mut within,
            )
            .expect("no square");
            assert!(within.get("pa").expect("pa").is_empty());
        }
    }
}

// ---------------------------------------------------------------------------
// The answers, as recorded.

/// What `choice_footprints` gives on these cases, as recorded.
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

/// What `edge_bounds` gives on these cases, as recorded.
const EDGE_BOUNDS: &str = r#"--
a -> b 3 'r' [v]
--
x -> y 2 'r' [v]
a -> b 1 'r' [v]
--
x -> y 5 'first' [v]
--
--"#;

/// What `pin_windows` gives on these cases, as recorded.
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

/// What `chosen_footprints` gives on these cases, as recorded.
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

// ---------------------------------------------------------------------------
// Values past 64 bits, refused where a 64-bit type takes them, each on both
// sides of its boundary (decisions/routing.md, "The lowering's
// requests and its results ... are messages ...").

const MOST: i128 = i64::MAX as i128;

#[test]
fn a_near_pairs_relaxation_past_64_bits_is_refused_where_its_row_is_made() {
    // A choice of two options with no differences, and a pad near a shape
    // whose one side the differences leave open, a grid step that nothing
    // bounds, its row relaxed by `big`: refused where `big`'s grid steps
    // pass 64 bits, as the row holds them as a coefficient; else the
    // choice's row, the side's and the one that takes a side where the way
    // is taken.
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
        sides: vec![d("a", "b", 5, "first", &["v"])],
        why: "near".into(),
        layer: String::new(),
        other: None,
        base: None,
        open: vec![sides::Open {
            side: 0,
            before: "a".into(),
            after: "b".into(),
            units: 1,
            least: None,
        }],
        stated: false,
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
            assert_eq!(found.map(|d| d.rows.len()), Ok(3));
        }
    }
}

#[test]
fn two_cuts_region_left_empty_is_refused() {
    // On sky130A, via1's cuts 150 nm wide, their pads' inset 85 nm: two
    // cuts side by side 470 nm apart below 0 leave a region 0 nm long,
    // refused, and 465 nm 5 nm.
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

/// Two vias choosing together, a of the cut via1 and b of via2, whose
/// options are the cuts of both, x, y and one cut, their cuts standing on
/// a line along x and their wires along y.
fn across() -> CutChoice {
    let mut c = choice("a", &["a", "b"], &ALL, &["via1", "via2"]);
    c.members = vec![
        ("a".into(), BTreeSet::from(["via1".to_string()])),
        ("b".into(), BTreeSet::from(["via2".to_string()])),
    ];
    c.line = Some("x".into());
    c.axis = Some("y".into());
    c
}

#[test]
fn an_options_levels_count_its_members_own_cuts() {
    let c = across();
    // Two along x: along the line, so no line ends, and not along the
    // wires, y, so not preferred; no cut single.
    assert_eq!(
        option_levels(&c, 0),
        OptionLevels {
            singles: 0,
            line_ends: None,
            not_preferred: true,
        }
    );
    // Two along y: across the line, each member's cut the end of a short
    // line, a's via1 and b's via2, 2, not every cut of the option at each
    // member (4); along the wires, preferred.
    assert_eq!(
        option_levels(&c, 1),
        OptionLevels {
            singles: 0,
            line_ends: Some(2),
            not_preferred: false,
        }
    );
    // One cut: each member's own cut single, 2 (an option's cuts counted at
    // each member would give 4); no line, as one cut makes none; not two
    // along y, so not preferred.
    assert_eq!(
        option_levels(&c, 2),
        OptionLevels {
            singles: 2,
            line_ends: None,
            not_preferred: true,
        }
    );
    // Where the PDK asks for no end pads, no line, no room counts; where
    // the wires run along both axes or none, no room is preferred.
    let mut free = across();
    free.line = None;
    free.axis = None;
    assert_eq!(
        option_levels(&free, 1),
        OptionLevels {
            singles: 0,
            line_ends: None,
            not_preferred: false,
        }
    );
}

#[test]
fn the_levels_at_a_drawing_add_up_its_choices_but_the_stated_single_cuts() {
    // Three choices at the options that the solve took: `across` at two
    // along y, 2 line ends; a group of c and d along x, preferring y, at
    // one cut, its two vias' via1 single and not preferred; and s, a via
    // that a statement of single cuts names, its own choice at one cut.
    let mut cd = choice("c", &["c", "d"], &ALL, &["via1"]);
    cd.axis = Some("y".into());
    let s = choice("s", &["s"], &[None], &["via1"]);
    let choices = [across(), cd, s];
    let chosen = ordered(vec![
        ("a".to_string(), 1),
        ("c".to_string(), 2),
        ("s".to_string(), 0),
    ]);
    // s's single cut is the block's, which the definition doesn't count:
    // 2 single cuts, c's and d's, where counting s would give 3; c's group
    // counts once among the choices not preferred, where counting each via
    // would give 2.
    assert_eq!(
        levels_at(&choices, &chosen, &BTreeSet::from(["s".to_string()])),
        RoomLevels {
            singles: 2,
            line_ends: 2,
            not_preferred: 1,
        }
    );
    // Unstated, s's single cut counts as any other.
    assert_eq!(levels_at(&choices, &chosen, &BTreeSet::new()).singles, 3);
    // Each choice at its chosen option, not its first: at a's first, two
    // along x, a counts no line end and is not preferred.
    let first = ordered(vec![
        ("a".to_string(), 0),
        ("c".to_string(), 2),
        ("s".to_string(), 0),
    ]);
    assert_eq!(
        levels_at(&choices, &first, &BTreeSet::from(["s".to_string()])),
        RoomLevels {
            singles: 2,
            line_ends: 0,
            not_preferred: 2,
        }
    );
    // Two vias s and t of one group without statements, g, whose wires run
    // along x, each a choice of its own at one cut, as a statement of
    // single cuts at both makes them: their connections by one cut the
    // block's, 0, and the group not preferred once, 1, as the group at one
    // cut unstated counts (not 2, a count of choices; not 0, a count that
    // left the stated vias out).
    let split: Vec<CutChoice> = ["s", "t"]
        .iter()
        .map(|v| {
            let mut c = choice(v, &[v], &[None], &["via1"]);
            c.axis = Some("x".into());
            c.free = "g".into();
            c
        })
        .collect();
    let at_one = ordered(vec![("s".to_string(), 0), ("t".to_string(), 0)]);
    let stated = BTreeSet::from(["s".to_string(), "t".to_string()]);
    assert_eq!(
        levels_at(&split, &at_one, &stated),
        RoomLevels {
            singles: 0,
            line_ends: 0,
            not_preferred: 1,
        }
    );
    // Unstated, of two groups of their own, each counts: 2 single, 2 not
    // preferred.
    let apart: Vec<CutChoice> = split
        .iter()
        .map(|c| CutChoice {
            free: c.name.clone(),
            ..c.clone()
        })
        .collect();
    assert_eq!(
        levels_at(&apart, &at_one, &BTreeSet::new()),
        RoomLevels {
            singles: 2,
            line_ends: 0,
            not_preferred: 2,
        }
    );
}

fn via(name: &str, bottom: &str, top: &str) -> Via {
    Via {
        name: name.into(),
        bottom: bottom.into(),
        top: top.into(),
        ..Default::default()
    }
}

/// A via1's shapes about its point at one cut on gf180mcuD, as the lowering
/// draws one at an m1 pin: its m2 pad and its cut.
fn one_via1() -> Vec<Shape> {
    vec![
        s("m1", -130, -190, 130, 190),
        s("m2", -190, -140, 190, 140),
        s("via1", -130, -130, 130, 130),
    ]
}

fn leaving(along: Way, forward: bool, width: i64) -> Leaving {
    Leaving {
        along,
        forward,
        width,
        far: Vec::new(),
        open: (false, false),
    }
}

/// A wire right from the via, 280 nm wide, to a via1 whose m2 pad is
/// `one_via1`'s, from which the routing turns off below or above
/// (`open`), by a wire at most 400 nm wide, which the walk of the routing
/// gives as its span about the line too.
fn to_a_via(open: (bool, bool)) -> Leaving {
    let mut far = vec![(-140, 140)];
    if open != (false, false) {
        far.push((-200, 200));
    }
    Leaving {
        far,
        open,
        ..leaving(Way::X, true, 280)
    }
}

#[test]
fn a_runs_end_takes_the_room_of_the_pad_that_g13_draws_there() {
    // On gf180mcuD an m2 run, 280 nm wide, leaves a via1 at one cut to the
    // right: G13 widens it to 310 and pads its end at the cut by via1's end
    // enclosure, 60 nm, either side of the line and past the cut along it,
    // 380 by 430 nm about the via's point; the room is that pad grown by the
    // 15 nm that G13 widens each edge of another net's line, 410 by 460 nm,
    // the via's pad, 380 by 280, within it.
    let tech = tech("gf180mcuD");
    let v = via("v", "m1", "m2");
    let room = end_room(&tech, &v, &one_via1(), "m2", &[leaving(Way::X, true, 280)]);
    assert_eq!(room, Ok(Some(s("m2", -205, -230, 205, 230))));
    // Up, the same turned.
    let room = end_room(&tech, &v, &one_via1(), "m2", &[leaving(Way::Y, true, 280)]);
    assert_eq!(room, Ok(Some(s("m2", -230, -205, 230, 205))));
}

#[test]
fn a_run_through_or_too_wide_takes_no_room() {
    // A run that goes on both sides ends at no cut, and one wider than
    // twice the cut, 520 nm, is no narrow line.
    let tech = tech("gf180mcuD");
    let v = via("v", "m1", "m2");
    let through = [leaving(Way::X, true, 280), leaving(Way::X, false, 280)];
    assert_eq!(end_room(&tech, &v, &one_via1(), "m2", &through), Ok(None));
    let wide = [leaving(Way::X, true, 600)];
    assert_eq!(end_room(&tech, &v, &one_via1(), "m2", &wide), Ok(None));
    // A pad of one cut that no wire leaves is no line.
    assert_eq!(end_room(&tech, &v, &one_via1(), "m2", &[]), Ok(None));
}

#[test]
fn the_far_cut_of_two_along_a_pad_takes_a_room_without_a_wire() {
    // A via2's two cuts along x on gf180mcuD, its m3 pad 800 by 380 nm and
    // no wire on m3: the pad is a line of its own past each cut, which
    // ends at the other, G13's pad 500 nm across it there, its room 15 nm
    // more on each side.
    let tech = tech("gf180mcuD");
    let v = via("v", "m2", "m3");
    let pads = vec![
        s("m2", -445, -140, 455, 140),
        s("m3", -395, -190, 405, 190),
        s("via2", -385, -130, -125, 130),
        s("via2", 135, -130, 395, 130),
    ];
    assert_eq!(
        end_room(&tech, &v, &pads, "m3", &[]),
        Ok(Some(s("m3", -460, -265, 470, 265)))
    );
}

#[test]
fn sky130a_asks_for_no_end_pad_and_takes_no_room() {
    let tech = tech("sky130A");
    let v = via("v", "m1", "m2");
    let pads = vec![s("m2", -165, -140, 165, 140), s("via1", -75, -75, 75, 75)];
    assert_eq!(
        end_room(&tech, &v, &pads, "m2", &[leaving(Way::X, true, 140)]),
        Ok(None)
    );
}

#[test]
fn the_room_holds_the_pad_over_the_metal_that_the_far_station_may_hold() {
    // The run of `a_runs_end_takes_the_room_...` to a via1 from which a
    // branch goes up: G13's far station, 630 nm right of the via's point,
    // may hold the branch, whose span up from the drawn run's lower edge,
    // -140 nm, it pads as far as twice the cut's width, 520 nm, and 60 nm
    // more; the room 15 nm more again. Below, the branch's own 400 nm
    // about the line, as it is drawn past its point, 60 and 15 nm more.
    // Without the branch, the far via's pad is no wider than the run.
    let tech = tech("gf180mcuD");
    let v = via("v", "m1", "m2");
    let up = end_room(&tech, &v, &one_via1(), "m2", &[to_a_via((false, true))]);
    assert_eq!(up, Ok(Some(s("m2", -205, -275, 205, 455))));
    let down = end_room(&tech, &v, &one_via1(), "m2", &[to_a_via((true, false))]);
    assert_eq!(down, Ok(Some(s("m2", -205, -455, 205, 275))));
    let alone = end_room(&tech, &v, &one_via1(), "m2", &[to_a_via((false, false))]);
    assert_eq!(alone, Ok(Some(s("m2", -205, -230, 205, 230))));
}

#[test]
fn every_pad_that_g13_asks_at_small_routing_lies_within_the_room() {
    // The run from `one_via1` right to a via1 at `d`, its cut at least the
    // cuts' space, 260 nm, from the near one's, drawn 280 nm wide past
    // its ends by half its width, as the lowering draws it, or 310 as G13
    // widens it; at the far via a branch below or above, `length` long and
    // `wide` wide, a wire on past it, or nothing more: every pad that G13's
    // reading asks at the near via's cut lies within the room that the
    // lowering keeps for its routing.
    let tech = tech("gf180mcuD");
    let v = via("v", "m1", "m2");
    let cut = Rect::new(-130, -130, 130, 130);
    let own = Rect::new(-190, -140, 190, 140);
    let rooms: Vec<(Option<bool>, Rect)> = [None, Some(false), Some(true)]
        .into_iter()
        .map(|branch| {
            let open = (branch == Some(false), branch == Some(true));
            let room = end_room(&tech, &v, &one_via1(), "m2", &[to_a_via(open)])
                .expect("the rules")
                .expect("a room");
            (branch, room.rect)
        })
        .collect();
    let mut asked = 0;
    for d in (520..=1500).step_by(10) {
        for run in [280, 310] {
            let half = run / 2;
            let wire = Rect::new(-half, -half, d + half, run - half);
            let far = Rect::new(d - 190, -140, d + 190, 140);
            let mut shapes: Vec<(Option<bool>, Vec<Rect>)> = vec![(None, vec![own, wire, far])];
            shapes.push((
                None,
                vec![own, wire, far, Rect::new(d, -half, d + 3000, run - half)],
            ));
            for wide in [280, 310, 400] {
                let w = wide / 2;
                for length in (0..=900).step_by(20) {
                    let up = Rect::new(d - w, -w, d + wide - w, length + wide - w);
                    let down = Rect::new(d - w, -length - w, d + wide - w, wide - w);
                    shapes.push((Some(true), vec![own, wire, far, up]));
                    shapes.push((Some(false), vec![own, wire, far, down]));
                }
            }
            for (branch, connected) in shapes {
                let room = rooms
                    .iter()
                    .find(|(b, _)| *b == branch)
                    .map(|(_, r)| *r)
                    .expect("a room");
                for found in end_pads::candidates_at_cut(&tech, "via1", &cut, "m2", &connected)
                    .expect("the rules")
                {
                    asked += 1;
                    let p = found.pad;
                    assert!(
                        room.x0 <= p.x0 && room.y0 <= p.y0 && p.x1 <= room.x1 && p.y1 <= room.y1,
                        "{p:?} past {room:?} at {d} nm, {connected:?}"
                    );
                }
            }
        }
    }
    assert!(asked > 0);
}
