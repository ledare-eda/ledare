// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The arguments' reading held to listing.py's on arguments made up for it;
//! listing_parity in scratch held the binding to listing.py on every block's
//! and fixture's files and on mutations of them, until 16i-15k deleted both.

use buffa::Message;
use exceptions_rust_proto::ledare::{
    CheckExceptions, EstimateReasons, ExtractedEstimateDecline, ExtractedEstimateFigure,
    ExtractedEstimateOverride, ExtractedItem, ExtractedTransientFigure, TransientFigures,
};

use super::*;

/// A reader of files by their rlocations, `files`, that names a file's
/// path "/runfiles/<rlocation>".
fn reader(
    files: Vec<(&'static str, Vec<u8>)>,
) -> impl FnMut(&str) -> Result<Read, Unread<&'static str>> {
    move |rlocation: &str| {
        files
            .iter()
            .find(|(name, _)| *name == rlocation)
            .map(|(name, bytes)| (format!("/runfiles/{name}"), bytes.clone()))
            .ok_or(Unread {
                cause: "OSError",
                words: Some("[Errno 2] No such file or directory".to_owned()),
            })
    }
}

fn exceptions(check: &str, items: &[(&str, &str, Option<f64>)], why: Option<&str>) -> Vec<u8> {
    CheckExceptions {
        check: check.into(),
        items: items
            .iter()
            .map(|&(name, why, at_most)| ExtractedItem {
                name: name.into(),
                why: why.into(),
                at_most,
                ..Default::default()
            })
            .collect(),
        unchecked_why: why.map(str::to_string),
        ..Default::default()
    }
    .encode_to_vec()
}

fn words<E: std::fmt::Debug>(failure: Failure<E>) -> String {
    match failure {
        Failure::Value(words)
        | Failure::Unreadable { words, .. }
        | Failure::Corrupt { words, .. } => words,
        Failure::Raised(error) => format!("raised {error:?}"),
    }
}

#[test]
fn the_listed_entries_are_each_check_s_in_order() {
    let mut read = reader(vec![
        (
            "a.binpb",
            exceptions(
                "symmetry",
                &[
                    ("M1/M2: equal_coupling_per_unit", "why", None),
                    ("x", "y", Some(1.5)),
                ],
                None,
            ),
        ),
        ("b.binpb", exceptions("drops", &[], Some("no DC state"))),
    ]);
    let (entries, unchecked) = listed(
        &["symmetry|a.binpb", "drops|b.binpb"],
        &["drops", "symmetry", "matching"],
        &mut read,
    )
    .unwrap();
    let checks: Vec<&str> = entries.items.iter().map(|(c, _)| c.as_str()).collect();
    assert_eq!(checks, ["drops", "symmetry", "matching"]);
    let symmetry = entries.get("symmetry").unwrap();
    assert_eq!(symmetry.len(), 2);
    assert_eq!(
        symmetry.get("x"),
        Some(&Entry {
            why: "y".into(),
            at_most: Some(1.5)
        })
    );
    assert_eq!(
        unchecked.get("drops").map(String::as_str),
        Some("no DC state")
    );
}

#[test]
fn a_listing_is_refused_in_listing_py_s_words() {
    let file = exceptions("symmetry", &[("a", "", None), ("a", "", None)], None);
    let cases: Vec<(&str, &str)> = vec![
        ("symmetry", "--listed=symmetry isn't <check>|<rlocation>"),
        ("symmetry|", "--listed=symmetry| isn't <check>|<rlocation>"),
        (
            "mα|x",
            "--listed=mα|x names 'mα', which this test doesn't read: it reads drops, symmetry",
        ),
        (
            "drops|missing",
            "cannot read CheckExceptions for drops from missing: [Errno 2] No such file or directory",
        ),
        (
            "drops|bad",
            "corrupt CheckExceptions for drops in /runfiles/bad: Error parsing message with type 'ledare.CheckExceptions'",
        ),
        (
            "drops|a",
            "--listed=drops|a names drops, but a is for 'symmetry'",
        ),
        ("symmetry|a", "--listed=symmetry|a lists symmetry's a twice"),
    ];
    for (argument, expected) in cases {
        let mut read = reader(vec![("a", file.clone()), ("bad", vec![0xff])]);
        let found = listed(&[argument], &["symmetry", "drops"], &mut read).unwrap_err();
        assert_eq!(words(found), expected, "{argument}");
    }
    let mut twice = reader(vec![("e", exceptions("drops", &[], None))]);
    assert_eq!(
        words(listed(&["drops|e", "drops|e"], &["drops"], &mut twice).unwrap_err()),
        "--listed names drops twice"
    );
    // A reader's error that isn't an OSError is its own.
    let mut raising = |_: &str| -> Result<Read, Unread<&'static str>> {
        Err(Unread {
            cause: "KeyError",
            words: None,
        })
    };
    assert!(matches!(
        listed(&["drops|e"], &["drops"], &mut raising),
        Err(Failure::Raised("KeyError"))
    ));
}

#[test]
fn a_parent_s_children_are_by_their_targets() {
    let mut read = reader(vec![
        (
            "c1",
            exceptions("electromigration", &[("vdd: m3", "w", None)], None),
        ),
        ("c2", exceptions("electromigration", &[], Some("nothing"))),
    ]);
    let (entries, unchecked) = listed_children(
        &["//a:x|electromigration|c1", "//b:y|electromigration|c2"],
        &["electromigration"],
        &mut read,
    )
    .unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(unchecked.len(), 1);
    assert!(unchecked.get("//b:y").is_some());
    assert_eq!(
        words(
            listed_children(&["|electromigration|c1"], &["electromigration"], &mut read)
                .unwrap_err()
        ),
        "--listed-child=|electromigration|c1 isn't <target>|<check>|<rlocation>"
    );
}

/// An override of an extraction's: its estimate, why and its figures, each
/// by its name.
type Override<'a> = (&'a str, &'a str, &'a [(&'a str, f64)]);

/// An extraction's `EstimateReasons` of `declined`, each an estimate and
/// why, and `overridden`.
fn reasons_bytes(declined: &[(&str, &str)], overridden: &[Override<'_>]) -> Vec<u8> {
    EstimateReasons {
        declined: declined
            .iter()
            .map(|&(estimate, why)| ExtractedEstimateDecline {
                estimate: estimate.into(),
                why: why.into(),
                ..Default::default()
            })
            .collect(),
        overridden: overridden
            .iter()
            .map(|&(estimate, why, figures)| ExtractedEstimateOverride {
                estimate: estimate.into(),
                why: why.into(),
                figures: figures
                    .iter()
                    .map(|&(name, value)| ExtractedEstimateFigure {
                        name: name.into(),
                        value,
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
    .encode_to_vec()
}

#[test]
fn the_estimates_taken_are_read_from_the_extractions_files() {
    let mut read = reader(vec![
        (
            "gf.binpb",
            reasons_bytes(&[("x", "no")], &[("e", "own", &[("", 1.0)])]),
        ),
        (
            "sky.binpb",
            reasons_bytes(&[], &[("e", "a|b", &[("peak", 2000.0), ("", 3.0)])]),
        ),
    ]);
    let found = taken(&["gf|gf.binpb"], "gf", &mut read).unwrap();
    assert!(found.declined.contains("x") && found.overridden.contains("e"));
    assert_eq!(found.figures.get("e").unwrap().get(""), Some(&1.0));
    // The why keeps its bars, and a figure of several by its name.
    let both = estimates(&["gf|gf.binpb", "sky|sky.binpb"], &mut read).unwrap();
    let sky = both.on("sky");
    assert_eq!(sky.overridden.get("e").map(String::as_str), Some("a|b"));
    assert_eq!(sky.figures.get("e").unwrap().get("peak"), Some(&2000.0));
    assert!(sky.declined.is_empty());
    // A process that none names takes nothing.
    assert_eq!(both.on("other"), Taken::default());
    let held: Dict<bool> = {
        let mut held = Dict::new();
        held.set("e", false);
        held
    };
    let problems = stale(&found, &held, "voltages", "gf");
    assert_eq!(
        problems,
        [
            "the target overrides e on gf, but the voltages check held nothing in the block to it: remove it",
            "the target declines x on gf, which the voltages check didn't hold: remove it",
        ]
    );
}

/// What no extraction writes is refused, and a file that can't be read or
/// doesn't decode, as a listing's is.
#[test]
fn estimates_refuse_what_no_extraction_writes() {
    let mut read = reader(vec![
        ("gf.binpb", reasons_bytes(&[("x", "no")], &[])),
        ("twice.binpb", reasons_bytes(&[("x", "a"), ("x", "b")], &[])),
        (
            "both.binpb",
            reasons_bytes(&[("x", "a")], &[("x", "b", &[])]),
        ),
        (
            "figures.binpb",
            reasons_bytes(&[], &[("e", "a", &[("", 1.0), ("", 2.0)])]),
        ),
        ("bad.binpb", vec![0xff]),
    ]);
    for (arguments, expected) in [
        (
            vec!["gf.binpb"],
            "--estimates=gf.binpb isn't <pdk>|<rlocation>",
        ),
        (vec!["gf|"], "--estimates=gf| isn't <pdk>|<rlocation>"),
        (
            vec!["gf|gf.binpb", "gf|gf.binpb"],
            "--estimates names gf twice",
        ),
        (
            vec!["gf|twice.binpb"],
            "--estimates=gf|twice.binpb takes x on gf twice",
        ),
        (
            vec!["gf|both.binpb"],
            "--estimates=gf|both.binpb takes x on gf twice",
        ),
        (
            vec!["gf|figures.binpb"],
            "--estimates=gf|figures.binpb gives e's figure on gf twice",
        ),
        (
            vec!["gf|missing.binpb"],
            "cannot read EstimateReasons from missing.binpb: [Errno 2] No such file or directory",
        ),
        (
            vec!["gf|bad.binpb"],
            "corrupt EstimateReasons in /runfiles/bad.binpb: Error parsing message with type 'ledare.EstimateReasons'",
        ),
    ] {
        assert_eq!(
            words(estimates(&arguments, &mut read).unwrap_err()),
            expected,
            "{arguments:?}"
        );
    }
    assert_eq!(estimates(&[], &mut read).unwrap(), Estimates::default());
}

fn transient_figures_bytes(items: &[(&str, f64, f64, &str)]) -> Vec<u8> {
    TransientFigures {
        figures: items
            .iter()
            .map(|&(class, peak, duty, why)| ExtractedTransientFigure {
                device_class: class.into(),
                peak,
                duty,
                why: why.into(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
    .encode_to_vec()
}

#[test]
fn transient_figures_from_files_and_by_pdk() {
    let mut read = reader(vec![
        (
            "gf.binpb",
            transient_figures_bytes(&[("io", 1.5, 0.25, "the pads|ring")]),
        ),
        (
            "dup.binpb",
            transient_figures_bytes(&[("io", 1.1, 0.1, "a"), ("io", 1.2, 0.2, "b")]),
        ),
        ("bad.binpb", vec![0xff]),
    ]);
    let one = transient_figures(&["gf.binpb"], &mut read).unwrap();
    let figure = one.get("io").unwrap();
    assert_eq!((figure.peak, figure.duty), (1.5, 0.25));
    assert_eq!(figure.why, "the pads|ring");
    assert_eq!(
        words(transient_figures(&[""], &mut read).unwrap_err()),
        "--transient-figures= names no file"
    );
    assert_eq!(
        words(transient_figures(&["dup.binpb"], &mut read).unwrap_err()),
        "--transient-figures=dup.binpb names io twice"
    );
    assert_eq!(
        words(transient_figures(&["gf.binpb", "gf.binpb"], &mut read).unwrap_err()),
        "--transient-figures=gf.binpb names io twice"
    );
    assert_eq!(
        words(transient_figures(&["missing.binpb"], &mut read).unwrap_err()),
        "cannot read TransientFigures from missing.binpb: [Errno 2] No such file or directory"
    );
    assert_eq!(
        words(transient_figures(&["bad.binpb"], &mut read).unwrap_err()),
        "corrupt TransientFigures in /runfiles/bad.binpb: Error parsing message with type 'ledare.TransientFigures'"
    );

    let found = transient_figures_by_pdk(&["gf|gf.binpb"], &mut read).unwrap();
    let figure = found.get("gf").unwrap().get("io").unwrap();
    assert_eq!((figure.peak, figure.duty), (1.5, 0.25));
    assert_eq!(figure.why, "the pads|ring");
    assert_eq!(
        words(transient_figures_by_pdk(&["gf|gf.binpb", "gf|gf.binpb"], &mut read).unwrap_err()),
        "--transient-figures names gf twice"
    );
    assert_eq!(
        words(transient_figures_by_pdk(&["gf|dup.binpb"], &mut read).unwrap_err()),
        "--transient-figures=gf|dup.binpb names io on gf twice"
    );
}

// The cases that listing_test.py held of the reading through the binding,
// each as it held it, moved here before 16i-15k's second MR deleted the
// binding.

/// A PDK's figures by class, as text.
type Classes = Vec<(String, f64, f64, String)>;

/// The block's own figures for its transients, by PDK and then class, each
/// with its reason, which keeps every `|`; none given, none read.
#[test]
fn transient_figures_by_pdk_and_class() {
    let mut read = reader(vec![
        (
            "gf.binpb",
            transient_figures_bytes(&[("core", 1.05, 0.05, "why, with | in it")]),
        ),
        (
            "sky.binpb",
            transient_figures_bytes(&[
                ("core", 1.1, 0.05, "another"),
                ("thick_oxide", 1.2, 0.1, "a third"),
            ]),
        ),
    ]);
    let found =
        transient_figures_by_pdk(&["gf180mcuD|gf.binpb", "sky130A|sky.binpb"], &mut read).unwrap();
    let all: Vec<(String, Classes)> = found
        .items
        .iter()
        .map(|(pdk, classes)| {
            let classes = classes
                .items
                .iter()
                .map(|(class, f)| (class.clone(), f.peak, f.duty, f.why.clone()))
                .collect();
            (pdk.clone(), classes)
        })
        .collect();
    let figure = |class: &str, peak: f64, duty: f64, why: &str| {
        (class.to_string(), peak, duty, why.to_string())
    };
    assert_eq!(
        all,
        [
            (
                "gf180mcuD".to_string(),
                vec![figure("core", 1.05, 0.05, "why, with | in it")]
            ),
            (
                "sky130A".to_string(),
                vec![
                    figure("core", 1.1, 0.05, "another"),
                    figure("thick_oxide", 1.2, 0.1, "a third"),
                ]
            ),
        ]
    );
    assert!(
        transient_figures_by_pdk(&[], &mut read)
            .unwrap()
            .items
            .is_empty()
    );
}

/// An argument without its PDK or file, a PDK named twice, an unreadable file
/// or a corrupt file is refused.
#[test]
fn transient_figures_refuse_what_no_rule_writes() {
    let mut read = reader(vec![
        (
            "sky.binpb",
            transient_figures_bytes(&[("core", 1.1, 0.05, "a")]),
        ),
        ("corrupt.binpb", vec![0xff, 0xff]),
    ]);
    for argument in ["sky130A", "|sky.binpb", "sky130A|"] {
        assert_eq!(
            words(transient_figures_by_pdk(&[argument], &mut read).unwrap_err()),
            format!("--transient-figures={argument} isn't <pdk>|<rlocation>")
        );
    }
    assert_eq!(
        words(
            transient_figures_by_pdk(&["sky130A|sky.binpb", "sky130A|sky.binpb"], &mut read)
                .unwrap_err()
        ),
        "--transient-figures names sky130A twice"
    );
    assert_eq!(
        words(transient_figures_by_pdk(&["sky130A|missing.binpb"], &mut read).unwrap_err()),
        "cannot read TransientFigures from missing.binpb: [Errno 2] No such file or directory"
    );
    assert_eq!(
        words(transient_figures_by_pdk(&["sky130A|corrupt.binpb"], &mut read).unwrap_err()),
        "corrupt TransientFigures in /runfiles/corrupt.binpb: Error parsing message with type 'ledare.TransientFigures'"
    );
}

/// A check's entries by their items' names, as text.
type Named = Vec<(String, Entry)>;

/// A target's entries by check, as text.
type ByCheck = Vec<(String, Named)>;

fn entry(why: &str, at_most: Option<f64>) -> Entry {
    Entry {
        why: why.into(),
        at_most,
    }
}

/// Each check's entries, whole, in the order of the checks that the test
/// reads, an entry's reason keeping its `|` and newline and an explicit
/// bound of nought apart from none; and a check's opt-out.
#[test]
fn entries_and_the_unchecked_of_each_check() {
    let mut read = reader(vec![
        (
            "em.binpb",
            exceptions(
                "electromigration",
                &[("vdd: m3", "why | with pipe\nand newline", Some(1.3))],
                None,
            ),
        ),
        (
            "matching.binpb",
            exceptions(
                "matching",
                &[("M1/M2: end_dummies", "accepted", None)],
                None,
            ),
        ),
        (
            "zero.binpb",
            exceptions(
                "voltages",
                &[("outp: overshoot", "explicit zero", Some(0.0))],
                None,
            ),
        ),
        (
            "drops.binpb",
            exceptions("drops", &[], Some("clocked comparator")),
        ),
    ]);
    let (entries, unchecked) = listed(
        &[
            "electromigration|em.binpb",
            "matching|matching.binpb",
            "voltages|zero.binpb",
            "drops|drops.binpb",
        ],
        &[
            "electromigration",
            "matching",
            "voltages",
            "drops",
            "symmetry",
        ],
        &mut read,
    )
    .unwrap();
    let all: Vec<(String, Named)> = entries
        .items
        .iter()
        .map(|(check, items)| (check.clone(), items.items.clone()))
        .collect();
    assert_eq!(
        all,
        [
            (
                "electromigration".to_string(),
                vec![(
                    "vdd: m3".to_string(),
                    entry("why | with pipe\nand newline", Some(1.3))
                )]
            ),
            (
                "matching".to_string(),
                vec![("M1/M2: end_dummies".to_string(), entry("accepted", None))]
            ),
            (
                "voltages".to_string(),
                vec![(
                    "outp: overshoot".to_string(),
                    entry("explicit zero", Some(0.0))
                )]
            ),
            ("drops".to_string(), vec![]),
            ("symmetry".to_string(), vec![]),
        ]
    );
    assert_eq!(
        unchecked.items,
        [("drops".to_owned(), "clocked comparator".to_string())]
    );
}

/// A parent's children's entries and opt-outs, whole, by their targets; and
/// a child's argument without its target, a file that can't be read and one
/// that doesn't decode, each refused.
#[test]
fn a_parent_s_children_entries_and_unchecked() {
    let mut read = reader(vec![
        (
            "inv.binpb",
            exceptions(
                "electromigration",
                &[("vdd: m1", "why | child", Some(1.5))],
                None,
            ),
        ),
        (
            "buf.binpb",
            exceptions("electromigration", &[], Some("no DC state")),
        ),
        ("corrupt.binpb", vec![0xff, 0xff, 0xff, 0xff]),
    ]);
    let (entries, unchecked) = listed_children(
        &[
            "//t:inverter|electromigration|inv.binpb",
            "//t:buffer|electromigration|buf.binpb",
        ],
        &["electromigration"],
        &mut read,
    )
    .unwrap();
    let all: Vec<(String, ByCheck)> = entries
        .items
        .iter()
        .map(|(target, checks)| {
            let checks = checks
                .items
                .iter()
                .map(|(check, items)| (check.clone(), items.items.clone()))
                .collect();
            (target.clone(), checks)
        })
        .collect();
    assert_eq!(
        all,
        [
            (
                "//t:inverter".to_string(),
                vec![(
                    "electromigration".to_string(),
                    vec![("vdd: m1".to_string(), entry("why | child", Some(1.5)))]
                )]
            ),
            (
                "//t:buffer".to_string(),
                vec![("electromigration".to_string(), vec![])]
            ),
        ]
    );
    let opted: Vec<(String, Vec<(String, String)>)> = unchecked
        .items
        .iter()
        .map(|(target, checks)| (target.clone(), checks.items.clone()))
        .collect();
    assert_eq!(
        opted,
        [(
            "//t:buffer".to_string(),
            vec![("electromigration".to_string(), "no DC state".to_string())]
        )]
    );
    let refused = |argument: &str, read: &mut Reader<'_, &'static str>| {
        words(listed_children(&[argument], &["electromigration"], read).unwrap_err())
    };
    assert_eq!(
        refused("no_separator", &mut read),
        "--listed-child=no_separator isn't <target>|<check>|<rlocation>"
    );
    assert_eq!(
        refused("//t:inverter|electromigration|missing.binpb", &mut read),
        "cannot read CheckExceptions for electromigration from missing.binpb: [Errno 2] No such \
         file or directory"
    );
    assert_eq!(
        refused("//t:inverter|electromigration|corrupt.binpb", &mut read),
        "corrupt CheckExceptions for electromigration in /runfiles/corrupt.binpb: Error parsing \
         message with type 'ledare.CheckExceptions'"
    );
}
