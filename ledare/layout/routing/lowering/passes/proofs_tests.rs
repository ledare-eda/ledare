// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The proofs of two shapes apart, and lengths as um past 64 bits.

use std::collections::BTreeSet;

use crate::testing::fixed_box;

use super::*;

#[test]
fn lengths_past_64_bits_format_as_um_with_six_significant_digits() {
    // Convert nm to um, round to six significant decimal digits, and
    // use scientific notation for decimal exponent >=6 or <-4, stripping
    // trailing zeros. None of these is near a decimal halfway point, so
    // the correctly rounded binary64 division cannot change the shown
    // six digits. Each large row below spells out its decimal rounding;
    // retaining six places after the point instead of six significant
    // digits would disagree, as would formatting the nm before dividing.
    for (nm, written) in [
        (0, "0"),
        (1, "0.001"),
        (-1, "-0.001"),
        (140, "0.14"),
        (345, "0.345"),
        // 999999/1000 = 999.999, already six significant digits.
        (999999, "999.999"),
        // 1000000/1000 = 1000; strip insignificant fractional zeros.
        (1000000, "1000"),
        // 123456.789 -> 123457 (seventh digit 7 rounds upward).
        (123456789, "123457"),
        // (2^53+1)/1000 = 9.007199254740993e12 -> 9.00720e12.
        (9007199254740993, "9.0072e+12"),
        // (2^63-1)/1000 = 9.223372036854775807e15 -> 9.22337e15.
        (9223372036854775807, "9.22337e+15"),
        // -2^63/1000 has the same first seven digits, with a minus sign.
        (-9223372036854775808, "-9.22337e+15"),
        // (2^64-6)/1000 = 1.8446744073709551610e16 -> 1.84467e16.
        (18446744073709551610, "1.84467e+16"),
        // Adding 5 nm changes no digit among those first six.
        (18446744073709551615, "1.84467e+16"),
        // Negation preserves magnitude and adds the minus sign.
        (-18446744073709551615, "-1.84467e+16"),
        // (2^100+7)/1000 = 1.267650600228229401496703205383e27 -> 1.26765e27.
        (1267650600228229401496703205383, "1.26765e+27"),
    ] {
        assert_eq!(um(nm), written, "{nm}");
    }
}

// ---------------------------------------------------------------------------
// The proofs of two shapes apart, `proven` and `separated`, each answer
// recorded: by the differences, and by the metric of a solve whose
// reflection the differences can't see through.

/// The cases' relations: b at least 100 past a, a between 0 and 400, and
/// c its mirror image about 500.
fn proof_constraints() -> Constraints<metric::Native> {
    let mut cs = Constraints::new(5, &[], metric::Native);
    cs.add("a", "b", 100, "r", &[], "").expect("added");
    cs.add("$zero", "a", 0, "a above 0", &[], "")
        .expect("added");
    cs.add("a", "$zero", -400, "a below 400", &[], "")
        .expect("added");
    cs.reflected(
        "a",
        "c",
        1000,
        "mirror",
        &["a".to_string(), "c".to_string()],
        &[],
        "",
    )
    .expect("a reflection on the grid");
    cs
}

fn py_bool(b: bool) -> &'static str {
    if b { "True" } else { "False" }
}

#[test]
fn two_points_are_proven_apart_by_the_differences_or_the_metric() {
    let mut cs = proof_constraints();
    let cases = [
        (Expr::new("b", 0), Expr::new("a", 0), 100),
        (Expr::new("b", 0), Expr::new("a", 0), 101),
        (Expr::new("b", 10), Expr::new("a", 5), 95),
        (Expr::new("c", 0), Expr::new("a", 0), 150),
        (Expr::new("c", 0), Expr::new("a", 0), 200),
        (Expr::new("c", 0), Expr::new("a", 0), 201),
        (Expr::new("a", 0), Expr::new("c", 0), -1000),
        (Expr::new("q", 0), Expr::new("a", 0), 0),
    ];
    let answers = |cs: &mut Constraints<metric::Native>,
                   cases: &[(Expr, Expr, i128)],
                   metric: bool| {
        let found: Vec<&str> = cases
            .iter()
            .map(|(low, high, gap)| py_bool(proven(cs, low, high, *gap, metric).expect("a proof")))
            .collect();
        found.join(" ")
    };
    let mut lines = vec![format!("differences {}", answers(&mut cs, &cases, false))];
    cs.solve().expect("a point");
    // The metric holds no variable that no relation names.
    let known = &cases[..cases.len() - 1];
    lines.push(format!("metric {}", answers(&mut cs, known, true)));
    lines.push(format!("no metric {}", answers(&mut cs, known, false)));
    assert_eq!(lines.join("\n"), PROVEN);
}

#[test]
fn a_proof_that_a_minimums_point_refutes_asks_no_solve() {
    // `proof_constraints` with b held 100 past a: c - a = 1000 - 2a and
    // c - b = 900 - 2a, a within 0 and 400, which no path of differences
    // bounds from below.
    let mut cs = proof_constraints();
    cs.add("b", "a", -100, "b at most 100 past a", &[], "")
        .expect("added");
    cs.solve().expect("a point");
    let solves = |cs: &Constraints<metric::Native>| cs.metric.as_ref().expect("a metric").solves;
    let first = solves(&cs);
    // c 200 past a: the metric's least, 200, at a = 400 alone, (a, b, c) =
    // (400, 500, 600), a solve.
    let (a, b, c) = (Expr::new("a", 0), Expr::new("b", 0), Expr::new("c", 0));
    assert!(proven(&mut cs, &c, &a, 200, true).expect("a proof"));
    assert_eq!(solves(&cs), first + 1);
    // c 150 past b: 100 there, so not proven, without a solve.
    assert!(!proven(&mut cs, &c, &b, 150, true).expect("a proof"));
    assert_eq!(solves(&cs), first + 1);
}

#[test]
fn two_footprints_are_separated_on_a_side_that_a_proof_holds() {
    let mut cs = proof_constraints();
    cs.solve().expect("a point");
    let footprint =
        |owner: &str, net: &str, x: (&str, i128, i128), y: (&str, i128, i128)| Footprint {
            owner: owner.into(),
            layer: "m1".into(),
            net: net.into(),
            x0: Expr::new(x.0, x.1),
            y0: Expr::new(y.0, y.1),
            x1: Expr::new(x.0, x.2),
            y1: Expr::new(y.0, y.2),
            joins: BTreeSet::new(),
            of: Vec::new(),
        };
    let fa = footprint("fa", "x", ("a", -10, 10), ("$zero", 0, 100));
    let fc = footprint("fc", "y", ("c", -10, 10), ("$zero", 0, 100));
    let fb = footprint("fb", "y", ("$zero", 0, 50), ("b", -10, 10));
    let (left, right) = (
        geometry::Rect::new(0, 0, 20, 100),
        geometry::Rect::new(600, 0, 620, 100),
    );
    let tiny = geometry::Rect::new(0, 0, 1, 1);
    let cases = [
        (&fa, &fc, 100, None),
        (&fa, &fc, 180, None),
        (&fa, &fc, 181, None),
        (&fc, &fa, 150, None),
        (&fa, &fc, 150, Some((&left, &right))),
        (&fa, &fc, 150, Some((&right, &left))),
        (&fa, &fb, 10, None),
        (&fb, &fa, 30, None),
        (&fa, &fb, 10, Some((&tiny, &tiny))),
    ];
    let lines: Vec<String> = cases
        .iter()
        .map(|&(a, b, space, at)| {
            let found = separated(&mut cs, a, b, space, at).expect("a proof");
            format!(
                "{} {} {space} {}: {}",
                a.owner,
                b.owner,
                py_bool(at.is_some()),
                py_bool(found)
            )
        })
        .collect();
    assert_eq!(lines.join("\n"), SEPARATED);
}

/// What `proven` gives on these cases, recorded: the differences prove
/// what b's 100 past a gives, the metric what c's reflection gives too.
const PROVEN: &str = r#"differences True False True False False False False False
metric True False True True True False True
no metric True False True False False False False"#;

/// What `separated` gives on these cases, recorded.
const SEPARATED: &str = r#"fa fc 100 False: True
fa fc 180 False: True
fa fc 181 False: False
fc fa 150 False: True
fa fc 150 True: True
fa fc 150 True: False
fa fb 10 False: False
fb fa 30 False: False
fa fb 10 True: False"#;

#[test]
fn separated_with_point_filters_directions_without_false_positives() {
    let mut c = Constraints::new(5, &[], metric::Native);
    let a = fixed_box("a", "m1", "x", (0, 0, 100, 100), &[]);
    let b_overlap = fixed_box("b", "m1", "y", (50, 50, 150, 150), &[]);
    let b_right = fixed_box("b", "m1", "y", (200, 0, 300, 100), &[]);
    let b_diag = fixed_box("b", "m1", "y", (200, 200, 300, 300), &[]);
    let r_a = Rect::new(0, 0, 100, 100);
    let r_overlap = Rect::new(50, 50, 150, 150);
    let r_right = Rect::new(200, 0, 300, 100);
    let r_diag = Rect::new(200, 200, 300, 300);
    // Overlapping boxes are unseparated with or without `at`.
    assert!(!separated(&mut c, &a, &b_overlap, 100, None).unwrap());
    assert!(!separated(&mut c, &a, &b_overlap, 100, Some((&r_a, &r_overlap))).unwrap());
    // Separated along x (and diagonally) holds both with and without `at`.
    assert!(separated(&mut c, &a, &b_right, 100, None).unwrap());
    assert!(separated(&mut c, &a, &b_right, 100, Some((&r_a, &r_right))).unwrap());
    assert!(separated(&mut c, &a, &b_diag, 100, Some((&r_a, &r_diag))).unwrap());
    // When `at` reports overlapping rectangles, `separated` checks 0 directions
    // even if footprints would otherwise be separated.
    assert!(!separated(&mut c, &a, &b_right, 100, Some((&r_a, &r_overlap))).unwrap());
}
