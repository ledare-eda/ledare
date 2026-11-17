//! Conditional option feasibility and named joint-site limits, derived on
//! small inputs. The footprints', windows' and regions' checks against
//! recorded texts are apart from these solved contracts; no recorded pick
//! or joint row is their oracle.

use std::collections::BTreeSet;

use buffa::Message;
use exact::Ordered;
use graph_rust_proto::ledare::routing::{Node, Via};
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

/// What `two_cuts` gives on these cases, as recorded.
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
// sides of its boundary (decisions/authored_routing.md, "The lowering's
// requests and its results ... are messages ...").

const MOST: i128 = i64::MAX as i128;

#[test]
fn a_near_pairs_relaxation_past_64_bits_is_refused_where_its_row_is_made() {
    // A choice of two options with no differences, and a pad near a shape
    // whose first side the differences leave open, its row relaxed by
    // `big`, and whose second side already holds, which drops that row:
    // refused where `big`'s grid steps pass 64 bits, as the row holds them
    // as a coefficient.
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
