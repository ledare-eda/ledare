// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use signoff_table_rust_proto::ledare::signoff::table::sentence::Of as SentenceOf;

use super::*;
use crate::words::ratio;

fn at(found: &[(&str, f64, bool)], of: &Of) -> String {
    at_worst(&worst(found).unwrap().unwrap(), of).words
}

/// table_test.py's "the items at the worst ratio": those over their
/// figures first, each in natural order, M9 before M10, and the supply, at
/// its figure exactly, last (here as the gate and channel row's items).
#[test]
fn the_items_at_the_worst_ratio() {
    let found = [
        ("M2: V_GS", 0.46, false),
        ("M10: V_DS", 1.02, true),
        ("M9: V_DS", 1.02, true),
        ("core: supply", 0.99949, false),
    ];
    let worst = worst(&found).unwrap().unwrap();
    assert_eq!(worst.items, ["M9: V_DS", "M10: V_DS", "core: supply"]);
    assert_eq!(
        at_worst(&worst, &Of::words("1.95 V")).words,
        "Worst 1.0 of 1.95 V, `M9: V_DS`, `M10: V_DS` and `core: supply`"
    );
    assert!(
        at(&found[..3], &Of::words("1.95 V"))
            .starts_with("Worst 1.0 of 1.95 V, `M9: V_DS` and `M10: V_DS`")
    );
}

/// table_test.py's "a Not OK line's worst is of what falls short": the
/// worst of those over their figures, not an item that meets its figure
/// within the tolerance of the analysis that gave it at a higher ratio.
#[test]
fn a_not_ok_line_s_worst_is_of_what_falls_short() {
    let words = at(
        &[
            ("M2: V_GS", 0.46, false),
            ("M9: V_DS", 1.02, true),
            ("M3: forward V_DB", 1.07, false),
        ],
        &Of::words("1.95 V"),
    );
    assert_eq!(words, "Worst 1.0 of 1.95 V, `M9: V_DS`");
}

/// table_test.py's "a worst within its tolerance says that it meets it":
/// alone at a ratio that reads above 1, beside items at most their figures
/// at one that reads 1.0, and named nowhere where an item is over.
#[test]
fn a_worst_within_its_tolerance_says_that_it_meets_it() {
    let reverse = ("M1: reverse V_DB", 0.99949, false);
    assert_eq!(
        at(
            &[reverse, ("M3: forward V_DB", 1.07, false)],
            &Of::figure("0.1 V", 0.1, "V")
        ),
        "Worst 1.1 of 0.1 V, `M3: forward V_DB`, which meets it within the tolerance \
         of the analysis that gave it"
    );
    assert_eq!(
        at(
            &[reverse, ("M3: forward V_DB", 1.004, false)],
            &Of::words("their figures")
        ),
        "Worst 1.0 of their figures, `M1: reverse V_DB` and `M3: forward V_DB`; \
         `M3: forward V_DB` meets it within the tolerance of the analysis that gave it"
    );
    let words = at(
        &[
            reverse,
            ("M3: forward V_DB", 1.07, false),
            ("M4: forward V_DB", 1.12, true),
        ],
        &Of::words("0.1 V"),
    );
    assert_eq!(words, "Worst 1.1 of 0.1 V, `M4: forward V_DB`");
}

#[test]
fn several_within_and_many_items() {
    let found: Vec<(String, f64, bool)> = (1..=6).map(|i| (format!("M{i}"), 1.04, false)).collect();
    assert_eq!(
        at_worst(&worst(&found).unwrap().unwrap(), &Of::words("its limit")).words,
        "Worst 1.0 of its limit, 6 items, `M1`, `M2`, `M3` and 3 more, which meet it \
         within the tolerances of the analyses that gave them"
    );
}

#[test]
fn the_worst_keeps_its_structure() {
    let worst = worst(&[("M1", 0.88, false), ("M2", f64::NAN, true)])
        .unwrap()
        .unwrap();
    // A NaN is none: the line has no item over.
    assert_eq!(worst.items, ["M1"]);
    let sentence = at_worst(&worst, &Of::least_figure("6 µm", 6.0, "µm"));
    assert_eq!(sentence.words, "Worst 0.88 of at least 6 µm, `M1`");
    let Some(SentenceOf::Worst(data)) = sentence.of else {
        panic!("a worst")
    };
    assert_eq!(data.ratio_words, "0.88");
    assert_eq!(data.ratio, 0.88);
    assert!(data.least);
    assert_eq!(data.figure_words, "6 µm");
    assert_eq!(data.figure, 6.0);
    assert_eq!(data.unit, "µm");
    assert_eq!(data.items, ["M1"]);
    assert_eq!(worst_none(), None);
}

fn worst_none() -> Option<Worst> {
    worst::<&str>(&[("M1", f64::NAN, false)]).unwrap()
}

/// An item found twice is at the worst once, at its first place, whether
/// over by its last finding, as table.py's dict keeps it.
#[test]
fn an_item_found_twice_is_named_once() {
    let worst = worst(&[("M2", 1.0, false), ("M1", 1.0, false), ("M2", 1.0, true)])
        .unwrap()
        .unwrap();
    assert_eq!(worst.items, ["M2", "M1"]);
}

#[test]
fn a_ratio_that_table_py_refuses_is_refused() {
    assert_eq!(
        worst(&[("M1", f64::MAX, false)]),
        Err("rounded value too large to represent".to_string())
    );
    // Non-ASCII superscripts are plain text in ASCII natural order, not an error.
    let found = worst(&[("M1²", 1.0, false)]).unwrap().unwrap();
    assert_eq!(found.items, ["M1²"]);
}

/// Least figures that differ are "their figures", without "at least ", as
/// table.py's `signoff_line` names them, and the structure keeps that they
/// are leasts: two passing tap contacts' findings, 6.6 of at least 6 and
/// 8.8 of at least 8, both 1.1 (the review of MR 3).
#[test]
fn least_figures_that_differ_are_their_figures() {
    let worst = Worst {
        top: ratio(6.6 / 6.0).unwrap(),
        value: 6.6 / 6.0,
        items: vec!["M1".into(), "M2".into()],
        within: Vec::new(),
    };
    let sentence = at_worst(&worst, &Of::least_words("their figures"));
    assert_eq!(sentence.words, "Worst 1.1 of their figures, `M1` and `M2`");
    let Some(SentenceOf::Worst(data)) = sentence.of else {
        panic!("a worst")
    };
    assert!(data.least);
    assert_eq!(data.figure_words, "their figures");
    assert_eq!((data.figure, data.unit.as_str()), (0.0, ""));
    // One figure that is a least says so; one that is a most doesn't.
    let one = at_worst(&worst, &Of::least_figure("6 %", 6.0, "%"));
    assert_eq!(one.words, "Worst 1.1 of at least 6 %, `M1` and `M2`");
    let most = at_worst(&worst, &Of::figure("6 %", 6.0, "%"));
    assert_eq!(most.words, "Worst 1.1 of 6 %, `M1` and `M2`");
    let Some(SentenceOf::Worst(data)) = most.of else {
        panic!("a worst")
    };
    assert!(!data.least);
}

/// A figure holds an item where its report gives one, 0 of none, and,
/// where the item says why none does, never.
#[test]
fn whether_a_figure_holds_an_item() {
    assert!(limit_holds(1.5) && limit_holds(-0.5) && limit_holds(f64::NAN));
    assert!(!limit_holds(0.0) && !limit_holds(-0.0));
    assert!(figure_holds("", 1.5));
    assert!(!figure_holds("", 0.0));
    assert!(!figure_holds("no figure", 1.5));
}

/// The distinct figures as a Python set of floats keeps them: in the order
/// first found, a 0 and a -0 alike, the first kept, and each NaN apart.
#[test]
fn the_distinct_figures() {
    let found = distinct([2.0, -0.0, f64::NAN, 2.0, 0.0, f64::NAN, 1.0]);
    let bits: Vec<u64> = found.iter().map(|f| f.to_bits()).collect();
    let expected: Vec<u64> = [2.0, -0.0, f64::NAN, f64::NAN, 1.0]
        .iter()
        .map(|f: &f64| f.to_bits())
        .collect();
    assert_eq!(bits, expected);
    assert!(distinct([]).is_empty());
}
