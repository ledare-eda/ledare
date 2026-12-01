// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The arguments' reading held to listing.py's on arguments made up for it;
//! listing_parity in scratch held the binding to listing.py on every block's
//! and fixture's files and on mutations of them, until 16i-15k deleted both.

use buffa::Message;
use exceptions_rust_proto::ledare::{CheckExceptions, ExtractedItem};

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
                &[("M1/M2: same coupling", "why", None), ("x", "y", Some(1.5))],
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

#[test]
fn the_estimates_taken_are_read_as_listing_py_reads_them() {
    let declined_found = declined(&["a|why", "b|"]).unwrap();
    assert_eq!(declined_found.get("b").map(String::as_str), Some(""));
    assert_eq!(
        declined(&["a|x", "a|y"]).unwrap_err(),
        "--declined-estimate names a twice"
    );
    assert_eq!(
        overridden(&["gf|e"]).unwrap_err(),
        "--estimate-override=gf|e isn't <pdk>|<estimate>|<why>"
    );
    // The why keeps its bars: a split of two.
    let over = overridden(&["gf|e|a|b"]).unwrap();
    assert_eq!(
        over.get("gf").unwrap().get("e").map(String::as_str),
        Some("a|b")
    );
    let found = figures(&["gf|e||1000", "gf|e|peak|2e3"]).unwrap();
    assert_eq!(
        found.get("gf").unwrap().get("e").unwrap().get(""),
        Some(&1000.0)
    );
    assert_eq!(
        found.get("gf").unwrap().get("e").unwrap().get("peak"),
        Some(&2000.0)
    );
    // A figure as Rust reads a float, which listing.bzl writes of a number
    // that it checked: no underscore between digits, nor a space around it,
    // which Python's `float` took.
    for (argument, words) in [
        ("gf|e||1.2.3", "'1.2.3' isn't a number"),
        ("gf|e||1_000", "'1_000' isn't a number"),
        ("gf|e|peak| 2e3 ", "' 2e3 ' isn't a number"),
    ] {
        assert_eq!(figures(&[argument]).unwrap_err(), words, "{argument}");
    }
    assert_eq!(
        figures(&["gf|e||1", "gf|e||2"]).unwrap_err(),
        "--estimate-figure names e's figure on gf twice"
    );
    assert_eq!(
        taken(&[], &["gf|f|own"], &["gf|e||1", "gf|d||2"], "gf").unwrap_err(),
        "d, e on gf has a figure without its --estimate-override"
    );
    let found = taken(&["x|no"], &["gf|e|own"], &["gf|e||1"], "gf").unwrap();
    assert!(found.declined.contains("x") && found.overridden.contains("e"));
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

#[test]
fn transient_figures_are_by_pdk_then_class() {
    let found = transient_figures(&["gf|io|1.5|0.25|the pads|ring"]).unwrap();
    let figure = found.get("gf").unwrap().get("io").unwrap();
    assert_eq!((figure.peak, figure.duty), (1.5, 0.25));
    assert_eq!(figure.why, "the pads|ring");
    assert_eq!(
        transient_figures(&["gf|io|x|1|w"]).unwrap_err(),
        "'x' isn't a number"
    );
    assert_eq!(
        transient_figures(&["gf|io|1|1|w", "gf|io|1|1|w"]).unwrap_err(),
        "--transient-figure names io on gf twice"
    );
}

// The cases that listing_test.py held of the reading through the binding,
// each as it held it, moved here before 16i-15k's second MR deleted the
// binding.

/// A PDK's figures by class, as text.
type Classes = Vec<(String, f64, f64, String)>;

/// A decline's reason, the same on every PDK, and an override's, by PDK; a
/// reason keeps every `|`; none given, none read.
#[test]
fn reasons_by_estimate() {
    let found = declined(&["estimated_resistor_mismatch|why, with | in it"]).unwrap();
    assert_eq!(
        found.items,
        [(
            "estimated_resistor_mismatch".to_owned(),
            "why, with | in it".to_owned()
        )]
    );
    let found = overridden(&[
        "gf180mcuD|estimated_resistor_mismatch|why | this",
        "sky130A|estimated_well_bias|another",
    ])
    .unwrap();
    let by_pdk: Vec<(String, Vec<(String, String)>)> = found
        .items
        .iter()
        .map(|(pdk, reasons)| (pdk.clone(), reasons.items.clone()))
        .collect();
    let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(
        by_pdk,
        [
            (
                "gf180mcuD".to_string(),
                vec![pair("estimated_resistor_mismatch", "why | this")]
            ),
            (
                "sky130A".to_string(),
                vec![pair("estimated_well_bias", "another")]
            ),
        ]
    );
    assert!(declined(&[]).unwrap().items.is_empty());
    assert!(overridden(&[]).unwrap().items.is_empty());
}

/// What no rule writes of a decline or an override is refused.
#[test]
fn estimates_refuse_what_no_rule_writes() {
    let cases: Vec<(String, &str)> = vec![
        (
            declined(&["estimated_resistor_mismatch"]).unwrap_err(),
            "--declined-estimate=estimated_resistor_mismatch isn't <estimate>|<why>",
        ),
        (
            declined(&["estimated_x|a", "estimated_x|b"]).unwrap_err(),
            "--declined-estimate names estimated_x twice",
        ),
        (
            overridden(&["estimated_resistor_mismatch|why"]).unwrap_err(),
            "--estimate-override=estimated_resistor_mismatch|why isn't <pdk>|<estimate>|<why>",
        ),
        (
            overridden(&["gf180mcuD|estimated_x|a", "gf180mcuD|estimated_x|b"]).unwrap_err(),
            "--estimate-override names estimated_x on gf180mcuD twice",
        ),
    ];
    for (words, expected) in cases {
        assert_eq!(words, expected);
    }
}

/// The block's own figures for its transients, by PDK and then class, each
/// with its reason, which keeps every `|`; none given, none read.
#[test]
fn transient_figures_by_pdk_and_class() {
    let found = transient_figures(&[
        "gf180mcuD|core|1.05|0.05|why, with | in it",
        "sky130A|core|1.1|0.05|another",
        "sky130A|thick_oxide|1.2|0.1|a third",
    ])
    .unwrap();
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
    assert!(transient_figures(&[]).unwrap().items.is_empty());
}

/// A figure without its reason, its PDK or its class is refused, and so are
/// a class named twice on a PDK and a peak that isn't a number.
#[test]
fn transient_figures_refuse_what_no_rule_writes() {
    for argument in [
        "sky130A|core|1.1|0.05",
        "|core|1.1|0.05|why",
        "sky130A||1.1|0.05|why",
    ] {
        assert_eq!(
            transient_figures(&[argument]).unwrap_err(),
            format!("--transient-figure={argument} isn't <pdk>|<class>|<peak>|<duty>|<why>")
        );
    }
    assert_eq!(
        transient_figures(&["sky130A|core|1.1|0.05|a", "sky130A|core|1.2|0.1|b"]).unwrap_err(),
        "--transient-figure names core on sky130A twice"
    );
    assert!(transient_figures(&["sky130A|core|high|0.05|why"]).is_err());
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
            exceptions("matching", &[("M1/M2: dummies", "accepted", None)], None),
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
                vec![("M1/M2: dummies".to_string(), entry("accepted", None))]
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
