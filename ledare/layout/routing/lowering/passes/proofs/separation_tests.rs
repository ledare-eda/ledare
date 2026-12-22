// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The proof of one pair's space, including numeric refusals, and what its
//! lacks say.

use std::cell::Cell;
use std::collections::BTreeSet;

use placing::Expr;

use crate::merged_metal::{Metal, unfilled};
use crate::testing::{
    COUNTS, Counts, boxed, fixed_box, lacked_text, named_lack, names, optional_lack, tech,
};

use super::*;

#[test]
fn the_proofs_widths_past_64_bits_are_refused() {
    // Two nets' shapes on m2, the first 2^63 nm high and as wide, or a nm
    // less, and of one conductor: a width past the 64 bits in which the
    // rules take it is refused before they take it.
    let tech = tech("sky130A");
    let coordinates: placing::Coordinates = [("$zero".to_string(), 0)].into();
    let at = |f: &Footprint| f.shape(&coordinates);
    for (size, refused) in [
        (i128::from(i64::MAX), false),
        (i128::from(i64::MAX) + 1, true),
    ] {
        let edge = |v: i128| i64::try_from(v).expect("an edge");
        let corner = edge(i128::from(i64::MIN) + size);
        let big = fixed_box(
            "big",
            "m2",
            "x",
            (i64::MIN, i64::MIN, corner, corner),
            &["j"],
        );
        let x = edge(i128::from(i64::MIN) + size + 100);
        let near = (x, 0, x + 500, 500);
        let said = refused.then(|| {
            format!(
                "the proof of big and small: big's m2 {}: {size} nm wide, past the 64 bits in \
                 which the rules take a width",
                at(&big).expect("a shape").rect
            )
        });
        let refusal = |found: Result<Vec<Lacked>, Failed>| match found {
            Ok(_) => None,
            Err(Failed::Layout(text)) => Some(text),
            Err(error) => panic!("not a refusal: {error:?}"),
        };
        let mut c = Constraints::new(tech.grid(), &[], metric::Native);
        let other = fixed_box("small", "m2", "y", near, &["j"]);
        let found = check_separation(&tech, &mut c, &big, &other, &at, &Separation::default());
        assert_eq!(refusal(found), said, "separation {size}");
        let same = fixed_box("small", "m2", "x", near, &["j"]);
        let both = [big.clone(), same.clone()];
        let metal = Metal::new(&both, &[], &at);
        assert_eq!(
            refusal(unfilled(&tech, &big, &same, &at, &metal)),
            said,
            "unfilled {size}"
        );
    }
}

#[test]
fn a_fills_lack_names_its_objects() {
    // A fill between two vias' pads that the proof lacks apart from a
    // third via's, of another net: one lack for each of the fill's objects
    // against it, marked a fill's; and a native end's fill from a run's
    // pad, which it lacks apart from another net's native rail: the lack
    // names the fill's pad's via. On gf180mcuD; recorded answers.
    let tech = tech("gf180mcuD");
    let boxed = |owner: &str, net: &str, r: (i64, i64, i64, i64), of: &[&str]| {
        let (x, y) = (format!("{owner}.x"), format!("{owner}.y"));
        Footprint {
            owner: owner.into(),
            layer: "m2".into(),
            net: net.into(),
            x0: Expr::new(&x, r.0.into()),
            y0: Expr::new(&y, r.1.into()),
            x1: Expr::new(&x, r.2.into()),
            y1: Expr::new(&y, r.3.into()),
            joins: BTreeSet::new(),
            of: of.iter().map(|o| o.to_string()).collect(),
        }
    };
    let rail = placing::fixed("rail", &Shape::new("m2", Rect::new(300, 0, 800, 500), "m"));
    let cases = [
        (
            "fill",
            boxed(
                "$pad_join:via.a:via.b:0",
                "n",
                (0, 0, 200, 500),
                &["via.a", "via.b"],
            ),
            boxed("via.c", "m", (300, 0, 800, 500), &[]),
        ),
        (
            "native fill",
            boxed("$native_end:run.p:via.p", "n", (0, 0, 200, 500), &["via.p"]),
            rail,
        ),
    ];
    let mut found = Vec::new();
    for (name, a, b) in cases {
        let mut coordinates = placing::Coordinates::new();
        for f in [&a, &b] {
            for e in [&f.x0, &f.y0, &f.x1, &f.y1] {
                coordinates.insert(e.variable.clone(), 0);
            }
        }
        let at = |f: &Footprint| f.shape(&coordinates);
        let mut c = Constraints::new(tech.grid(), &[], metric::Native);
        let lacks =
            check_separation(&tech, &mut c, &a, &b, &at, &Separation::default()).expect("a proof");
        found.push((name, lacked_text(&lacks).join("\n")));
    }
    let expected: Vec<(&str, String)> = [
    ("fill", "via.a m2 via.c m2 [$pad_join:via.a:via.b:0] [] | unseparated $pad_join:via.a:via.b:0 m2 n via.c m2 m [] 0 [] False\nvia.b m2 via.c m2 [$pad_join:via.a:via.b:0] [] | unseparated $pad_join:via.a:via.b:0 m2 n via.c m2 m [] 0 [] False"),
    ("native fill", "via.p m2 rail m2 [$native_end:run.p:via.p] [] | unseparated $native_end:run.p:via.p m2 n rail m2 m [] 0 [] False"),
    ]
    .iter()
    .map(|(n, t): &(&str, &str)| (*n, t.to_string()))
    .collect();
    assert_eq!(found, expected);
}

/// Feasible points with a deliberately false optimality claim: maximize
/// the requested expression but label that feasible value its minimum.
#[derive(Clone)]
struct Overclaim;

impl metric::Solver for Overclaim {
    fn minimize(
        &mut self,
        rows: &cpsat::Rows<'_>,
        objective: &cpsat::Objective<'_>,
        hint: &[i64],
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solution, cpsat::Fault> {
        let costs: Vec<_> = objective.costs.iter().map(|c| -c).collect();
        let mut answer = cpsat::minimize(
            rows,
            &cpsat::Objective {
                columns: objective.columns,
                costs: &costs,
            },
            hint,
            budget,
            limits,
        )?;
        answer.objective = -answer.objective;
        Ok(answer)
    }
    fn solve(
        &mut self,
        rows: &cpsat::Rows<'_>,
        levels: &cpsat::Levels<'_>,
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solved, cpsat::Fault> {
        cpsat::solve(rows, levels, budget, limits)
    }
    fn narrow(
        &mut self,
        rows: &cpsat::Rows<'_>,
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Conflict, cpsat::Fault> {
        cpsat::narrow(rows, budget, limits)
    }
}

#[test]
fn an_overclaiming_solver_cannot_prove_clearance_missing_at_the_chosen_point() {
    let t = tech("gf180mcuD");
    let a = placing::at(
        "a",
        "a",
        &Shape::new("m2", Rect::new(0, 0, 500, 500), "a"),
        BTreeSet::new(),
    );
    let b = placing::at(
        "b",
        "b",
        &Shape::new("m2", Rect::new(0, 0, 500, 500), "b"),
        BTreeSet::new(),
    );
    let mut cs = Constraints::new(t.grid(), &[], Overclaim);
    for v in ["a.x", "a.y", "b.x", "b.y"] {
        cs.add("$zero", v, 0, "lower box edge", &[], "").unwrap();
        cs.add(v, "$zero", -10000, "upper box edge", &[], "")
            .unwrap();
    }
    cs.summed(
        &[("a.x".into(), 1), ("b.x".into(), 1)],
        10000,
        "box sum",
        &[],
    )
    .unwrap();
    cs.solve().unwrap();
    // The real minimum of b.x-a.x is -10000. This solver returns +10000,
    // a feasible point but a false lower bound, large enough for clearance.
    assert_eq!(cs.bound("a.x", "b.x").unwrap(), Some(10000));
    for (x, legal) in [(0, false), (5000, true)] {
        let coordinates = [
            ("a.x".into(), (10000 - x) / 2),
            ("a.y".into(), 0),
            ("b.x".into(), (10000 + x) / 2),
            ("b.y".into(), 0),
        ]
        .into();
        let found = check_separation(
            &t,
            &mut cs,
            &a,
            &b,
            &|f| f.shape(&coordinates),
            &Separation::default(),
        )
        .unwrap();
        // At x=0 rectangles coincide; no claimed bound can prove them
        // apart there. x=5000 is the separated control for the same solver.
        assert_eq!(
            names(&found),
            optional_lack(!legal, named_lack("a", "m2", "b"))
        );
    }
}

#[test]
fn check_separation_clears_bottom_plate_statement_when_array_wins() {
    let tech = tech("sky130A");
    let a = fixed_box("va", "m1", "n", (0, 0, 100, 100), &[]);
    let b = fixed_box("vb", "m1", "n", (50, 0, 150, 100), &[]);
    let coordinates: HashMap<String, i128> = HashMap::from([("$zero".into(), 0)]);
    let at = |f: &Footprint| f.shape(&coordinates);
    let mut clustered = Clusters::default();
    clustered
        .pairs
        .insert(("m1".into(), BTreeSet::from(["va".into(), "vb".into()])));
    clustered.gaps.insert("m1".into(), (500, 500));

    // layer_space (140) < plate (300) < array (500): By::Array wins and must
    // NOT inherit the bottom plate's "whatever the net" statement.
    let mut c = Constraints::new(tech.grid(), &[], metric::Native);
    let lacks = check_separation(
        &tech,
        &mut c,
        &a,
        &b,
        &at,
        &Separation {
            clustered: Some(&clustered),
            plate: 300,
            ..Separation::default()
        },
    )
    .unwrap();
    assert_eq!(lacks.len(), 1);
    match &lacks[0].1 {
        Lacking::Unseparated(u) => {
            assert_eq!(u.by, By::Array);
            assert_eq!(u.gap, 500);
            assert_eq!(u.statement, "");
        }
        other => panic!("expected Unseparated, got {other:?}"),
    }

    // When plate (600) > array (500), By::BottomPlate wins and keeps the
    // same-net "whatever the net" statement.
    let lacks = check_separation(
        &tech,
        &mut c,
        &a,
        &b,
        &at,
        &Separation {
            clustered: Some(&clustered),
            plate: 600,
            ..Separation::default()
        },
    )
    .unwrap();
    assert_eq!(lacks.len(), 1);
    match &lacks[0].1 {
        Lacking::Unseparated(u) => {
            assert_eq!(u.by, By::BottomPlate);
            assert_eq!(u.gap, 600);
            assert_eq!(u.statement, "whatever the net");
        }
        other => panic!("expected Unseparated, got {other:?}"),
    }
}

#[test]
fn a_pairs_words_are_made_only_where_a_width_is_refused() {
    // Two nets' shapes on sky130A's m2, 140 nm apart, and two of one net
    // with a gap that no fill closes: the proof says nothing of them that
    // it makes words for; of a shape 2^63 nm wide, it says the one that
    // the rules can't take.
    let tech = tech("sky130A");
    let coordinates: placing::Coordinates = [("$zero".to_string(), 0)].into_iter().collect();
    let at = |f: &Footprint| f.shape(&coordinates);
    let a = boxed("a", "m2", "x", Rect::new(0, 0, 500, 500), &[]);
    let b = boxed("b", "m2", "y", Rect::new(640, 0, 900, 500), &[]);
    let c = boxed("c", "m2", "x", Rect::new(560, 0, 900, 500), &[]);
    let both = [a.clone(), c.clone()];
    let metal = Metal::new(&both, &[], &at);
    let mut constraints = Constraints::new(tech.grid(), &[], metric::Native);
    COUNTS.with(|counts| counts.set(Counts::default()));
    let found = check_separation(&tech, &mut constraints, &a, &b, &at, &Separation::default());
    assert!(found.is_ok_and(|lacks| lacks.is_empty()));
    let found = unfilled(&tech, &a, &c, &at, &metal);
    assert!(found.is_ok_and(|lacks| !lacks.is_empty()));
    assert_eq!(COUNTS.with(Cell::get).labels, 0);
    let big = boxed("big", "m2", "x", Rect::new(i64::MIN, i64::MIN, 0, 0), &[]);
    let near = boxed("near", "m2", "y", Rect::new(200, 0, 700, 500), &[]);
    let found = check_separation(
        &tech,
        &mut constraints,
        &big,
        &near,
        &at,
        &Separation::default(),
    );
    assert!(matches!(found, Err(Failed::Layout(_))));
    assert_eq!(COUNTS.with(Cell::get).labels, 1);
}

#[test]
fn a_refused_width_names_its_shape_first_or_second() {
    // A shape 2^63 nm wide on sky130A's m2, a nm past the 64 bits in which
    // the rules take a width, beside another net's and its own net's, as
    // the first of the pair and as the second: the refusal names the wide
    // one, with its place among the two.
    let tech = tech("sky130A");
    let coordinates: placing::Coordinates = [("$zero".to_string(), 0)].into_iter().collect();
    let at = |f: &Footprint| f.shape(&coordinates);
    let big = boxed("big", "m2", "x", Rect::new(i64::MIN, i64::MIN, 0, 0), &[]);
    let near = boxed("near", "m2", "y", Rect::new(200, 0, 700, 500), &[]);
    let own = boxed("own", "m2", "x", Rect::new(200, 0, 700, 500), &[]);
    let width = i128::from(i64::MAX) + 1;
    let said = |first: &str, second: &str, f: &Footprint| {
        Err(Failed::Layout(format!(
            "the proof of {first} and {second}: {}'s m2 {}: {width} nm wide, past the 64 \
             bits in which the rules take a width",
            f.owner,
            at(f).expect("a shape").rect
        )))
    };
    let mut constraints = Constraints::new(tech.grid(), &[], metric::Native);
    for (a, b) in [(&big, &near), (&near, &big)] {
        let found = check_separation(&tech, &mut constraints, a, b, &at, &Separation::default());
        assert_eq!(
            found,
            said(&a.owner, &b.owner, &big),
            "{} {}",
            a.owner,
            b.owner
        );
    }
    for (a, b) in [(&big, &own), (&own, &big)] {
        let both = [a.clone(), b.clone()];
        let metal = Metal::new(&both, &[], &at);
        let found = unfilled(&tech, a, b, &at, &metal);
        assert_eq!(
            found,
            said(&a.owner, &b.owner, &big),
            "{} {}",
            a.owner,
            b.owner
        );
    }
}
