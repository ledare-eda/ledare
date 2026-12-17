// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeSet;

use signoff_table_rust_proto::ledare::signoff::table::sentence::Of;

use super::*;
use crate::words::words;

/// What a block lists, by check: each `<check>|<item>|<at_most>|<why>`, as
/// table_test.py's `known` gives it, `at_most` "" for none.
fn listed(known: &[&str], unfinishing: &[&str]) -> Listed {
    let mut entries: Dict<Dict<Entry>> = Dict::new();
    for line in known {
        let [check, item, at_most, why] = line.splitn(4, '|').collect::<Vec<_>>()[..] else {
            panic!("{line}")
        };
        let entry = Entry {
            why: why.to_string(),
            at_most: (!at_most.is_empty()).then(|| at_most.parse().unwrap()),
        };
        entries.entry(check, Dict::new).set(item, entry);
    }
    Listed {
        unfinishing: unfinishing
            .iter()
            .map(|c| c.to_string())
            .collect::<BTreeSet<_>>(),
        listed_entries: entries,
        ..Listed::default()
    }
}

/// table_test.py's "what the block lists with why and its bound": DRC's
/// listed rule with its count of violations, which marks the block
/// unfinished, the matching test's, which doesn't, and the voltages'
/// items, each with its bound.
#[test]
fn what_the_block_lists_with_why_and_its_bound() {
    let listed = listed(
        &[
            "drc|M1.1||a stub of the picture's",
            "matching|M1+M2: end_dummies||no room",
            "voltages|M3: V_DS|1.09|kicked past the rail",
            "voltages|M4: V_DS|1.09|kicked past the rail",
        ],
        &["drc", "postlayout"],
    );
    let detail = HashMap::from([("M1.1".to_string(), "2 violations".to_string())]);
    let drc = listing("drc", &listed, &detail, false).unwrap();
    assert_eq!(
        words(&drc),
        [
            "Accepts `M1.1` (2 violations): a stub of the picture's",
            "Listing it marks the block unfinished: no other block can use it",
        ]
    );
    let matching = listing("matching", &listed, &HashMap::new(), false).unwrap();
    assert_eq!(words(&matching), ["Accepts `M1+M2: end_dummies`: no room"]);
    let voltages = listing("voltages", &listed, &HashMap::new(), false).unwrap();
    assert_eq!(
        words(&voltages),
        ["Accepts `M3: V_DS` and `M4: V_DS` (each at most 1.09): kicked past the rail"]
    );
    let Some(Of::Acceptance(acceptance)) = &voltages[0].of else {
        panic!("an acceptance")
    };
    assert_eq!(acceptance.statement, "known_violation");
    assert_eq!(acceptance.why, "kicked past the rail");
    assert_eq!(acceptance.items.len(), 2);
    assert_eq!(acceptance.items[1].item, "M4: V_DS");
    assert_eq!(acceptance.items[1].at_most, Some(1.09));
    assert_eq!(acceptance.items[1].bound_words, "at most 1.09");
}

/// table_test.py's "every listing says whether it marks the block
/// unfinished", here the matching test's, as if it did.
#[test]
fn every_listing_says_whether_it_marks_the_block_unfinished() {
    let listed = listed(&["matching|M1+M2: end_dummies||no room"], &["matching"]);
    let sentences = listing("matching", &listed, &HashMap::new(), false).unwrap();
    assert!(
        crate::words::join(&words(&sentences)).contains(
            "Accepts `M1+M2: end_dummies`: no room. Listing it marks the block unfinished"
        )
    );
    let listed = self::listed(
        &[
            "matching|M1+M2: end_dummies||no room",
            "matching|M3+M4: end_dummies||no room",
        ],
        &["matching"],
    );
    let sentences = listing("matching", &listed, &HashMap::new(), false).unwrap();
    assert_eq!(
        sentences[1].words,
        "Listing them marks the block unfinished: no other block can use it"
    );
    assert_eq!(
        sentences[1].of,
        Some(Of::from(Unfinishing {
            check: "matching".into(),
            ..Unfinishing::default()
        }))
    );
}

/// Each reason a sentence, in the order that the items first give it; its
/// bounds in their order, those without one first; a least's bound as the
/// value's least ratio to the figure; a count's as the count.
#[test]
fn reasons_and_bounds() {
    let listed = listed(
        &[
            "voltages|M5|1.2|b",
            "voltages|M1|1.5|a",
            "voltages|M2||a",
            "voltages|M3|1.2|a",
            "voltages|M4|1.5|a",
        ],
        &[],
    );
    assert_eq!(
        words(&listing("voltages", &listed, &HashMap::new(), false).unwrap()),
        [
            "Accepts `M2`, `M3` (at most 1.2) and `M1` and `M4` (each at most 1.5): a",
            "Accepts `M5` (at most 1.2): b",
        ]
    );
    let listed = self::listed(&["tap_contacts|M1|1.125|short"], &[]);
    assert_eq!(
        words(&listing("tap_contacts", &listed, &HashMap::new(), true).unwrap()),
        ["Accepts `M1` (at least 0.89 of the figure): short"]
    );
    let listed = self::listed(
        &[
            "u_shaped_diffusion|M1|2|bent",
            "u_shaped_diffusion|M2|1|bent2",
            "u_shaped_diffusion|M3|2.5|bent3",
        ],
        &[],
    );
    assert_eq!(
        words(&listing("u_shaped_diffusion", &listed, &HashMap::new(), false).unwrap()),
        [
            "Accepts `M1` (2 Us): bent",
            "Accepts `M2` (1 U): bent2",
            "Accepts `M3` (2 Us): bent3",
        ]
    );
}

#[test]
fn a_bound_that_table_py_refuses_is_refused() {
    assert_eq!(
        bound(0.0, true, ""),
        Err("float division by zero".to_string())
    );
    assert_eq!(
        bound(f64::NAN, false, "U"),
        Err("cannot convert float NaN to integer".to_string())
    );
    assert_eq!(
        bound(f64::INFINITY, false, "U"),
        Err("cannot convert float infinity to integer".to_string())
    );
    assert_eq!(bound(-0.0, false, "U"), Ok("0 Us".to_string()));
    assert_eq!(bound(1e-5, false, ""), Ok("at most 1e-05".to_string()));
}

/// A NaN bound is a group of its own, and its bounds are in the order that
/// Python's sort leaves keys that hold a NaN: here as they came, as no key
/// is less than the one before it.
#[test]
fn a_nan_bound_is_its_own_group() {
    let mut entries: Dict<Entry> = Dict::new();
    for (item, at_most) in [("M1", f64::NAN), ("M2", 1.5), ("M3", f64::NAN), ("M4", 1.2)] {
        entries.set(
            item,
            Entry {
                why: "w".into(),
                at_most: Some(at_most),
            },
        );
    }
    assert_eq!(
        words(&accepts(&entries, &HashMap::new(), false, "").unwrap()),
        [
            "Accepts `M1` (at most nan), `M2` (at most 1.5), `M3` (at most nan) and `M4` (at most 1.2): w"
        ]
    );
}

#[test]
fn an_opt_out_and_nothing_at_risk() {
    let mut listed = Listed::default();
    let line = opted_out("Drops", "drops", &listed, "the PDK has none");
    assert_eq!(line.rating, UNLISTED);
    assert_eq!(line.result, "the PDK has none");
    listed.listed_unchecked.set("drops", "no pair.".to_string());
    let line = opted_out("Drops", "drops", &listed, "the PDK has none");
    assert_eq!(line.rating, Rating::UNCHECKED);
    assert_eq!(line.check, "Drops");
    assert_eq!(line.key, "drops");
    assert_eq!(
        line.result,
        "Unchecked, as its exceptions file lists: no pair."
    );
    assert!(!line.joined);
    let line = absent("Diode bias", "Circuit inventory: no diode", "No diode");
    assert_eq!(line.rating, Rating::OK);
    assert_eq!(line.by, "Circuit inventory: no diode");
    assert_eq!(line.result, "No diode");
    assert_eq!(line.checked_by.inventory, "Circuit inventory: no diode");
}

/// Two NaN bounds are two clauses, each entry's bound a float of its own
/// as the listing's reading gives it. Python's `_accepts` of entries that
/// share one NaN object, which no reading gives, would be one clause,
/// "Accepts `M1` and `M2` (each at most nan): w"; this doesn't reproduce
/// it (the review of MR 3).
#[test]
fn two_nan_bounds_are_two_clauses() {
    let mut entries: Dict<Entry> = Dict::new();
    for item in ["M1", "M2"] {
        entries.set(
            item,
            Entry {
                why: "w".into(),
                at_most: Some(f64::NAN),
            },
        );
    }
    assert_eq!(
        words(&accepts(&entries, &HashMap::new(), false, "").unwrap()),
        ["Accepts `M1` (at most nan) and `M2` (at most nan): w"]
    );
}

/// Each item's acceptance is of the statement of the entry that lists it: a
/// sentence a statement and a reason, in the order that they first come in
/// the items' order, so that one reason of two statements is two sentences
/// and one statement of two reasons is two; `accepts` names every entry a
/// known violation's, as the families other than the sign-off checks' do.
#[test]
fn an_acceptance_is_of_its_entries_statement() {
    let listed = listed(
        &[
            "well_bias|M1||tied",
            "well_bias|M2||tied",
            "well_bias|M3||tied",
            "well_bias|M4||apart",
        ],
        &[],
    );
    let statement = |item: &str| {
        if item == "M2" {
            KNOWN_VIOLATION
        } else {
            GUIDELINE_DECLINE
        }
    };
    let found = listing_as("well_bias", &listed, &HashMap::new(), false, &statement).unwrap();
    let said: Vec<(&str, &str, Vec<&str>)> = found
        .iter()
        .map(|sentence| {
            let Some(Of::Acceptance(acceptance)) = &sentence.of else {
                panic!("an acceptance")
            };
            (
                acceptance.statement.as_str(),
                sentence.words.as_str(),
                acceptance.items.iter().map(|i| i.item.as_str()).collect(),
            )
        })
        .collect();
    assert_eq!(
        said,
        [
            (
                GUIDELINE_DECLINE,
                "Accepts `M1` and `M3`: tied",
                vec!["M1", "M3"]
            ),
            (KNOWN_VIOLATION, "Accepts `M2`: tied", vec!["M2"]),
            (GUIDELINE_DECLINE, "Accepts `M4`: apart", vec!["M4"]),
        ]
    );
    let alike = listing("well_bias", &listed, &HashMap::new(), false).unwrap();
    assert_eq!(
        words(&alike),
        ["Accepts `M1`, `M2` and `M3`: tied", "Accepts `M4`: apart"]
    );
    assert!(alike.iter().all(|sentence| matches!(&sentence.of,
        Some(Of::Acceptance(a)) if a.statement == KNOWN_VIOLATION)));
}

/// An item's structure says that its bound is of a least where its words
/// read "at least", not where its bound is a count.
#[test]
fn a_bound_is_of_a_least_where_its_words_say_so() {
    let mut entries: Dict<Entry> = Dict::new();
    entries.set(
        "M1",
        Entry {
            why: "w".into(),
            at_most: Some(2.0),
        },
    );
    let of = |least: bool, counted: &str| {
        let found = accepts(&entries, &HashMap::new(), least, counted).unwrap();
        let Some(Of::Acceptance(acceptance)) = &found[0].of else {
            panic!("an acceptance")
        };
        (found[0].words.clone(), acceptance.items[0].least)
    };
    assert_eq!(
        of(true, ""),
        (
            "Accepts `M1` (at least 0.50 of the figure): w".to_string(),
            true
        )
    );
    assert_eq!(of(true, "U"), ("Accepts `M1` (2 Us): w".to_string(), false));
    assert_eq!(
        of(false, ""),
        ("Accepts `M1` (at most 2): w".to_string(), false)
    );
}

/// What each check's entries bound (`bound_of_in`) comes from `PdkList`
/// (`shortfall_uses_figure`) and `COUNTS` (held in sync with
/// `ledare_exceptions::COUNTED`), including custom PDK checks that no
/// hardcoded table knows about.
#[test]
fn what_each_check_bounds_comes_from_pdk_list() {
    let counted: Vec<(&str, String)> = ledare_exceptions::COUNTED
        .iter()
        .map(|(check, noun)| (*check, noun.to_string()))
        .collect();
    let ours: Vec<(&str, String)> = COUNTS
        .iter()
        .map(|(check, noun)| (*check, format!("{noun}s")))
        .collect();
    assert_eq!(ours, counted);

    for pdk in ["gf180mcuD", "sky130A"] {
        let list = crate::pool_shared::testing::pdk_list(pdk);
        assert!(list.checks.len() > 20, "{pdk}: {}", list.checks.len());
        for entry in &list.checks {
            let (bound, counts) = bound_of_in(&entry.key, &list);
            let expected = if COUNTS.iter().any(|(c, _)| *c == entry.key) {
                Bound::COUNT
            } else if entry.shortfall_uses_figure {
                Bound::RATIO
            } else {
                Bound::UNREAD
            };
            assert_eq!(bound, expected, "{pdk} {}", entry.key);
            assert_eq!(
                counts.is_empty(),
                expected != Bound::COUNT,
                "{pdk} {}",
                entry.key
            );
        }
        // Ledare's invariant checks never state a figure ratio or count.
        for invariant in crate::inputs::INVARIANT_CHECKS {
            assert_eq!(bound_of_in(invariant, &list), (Bound::UNREAD, ""));
        }
    }

    // A custom PDK check declared with `shortfall_uses_figure = true` gets
    // `Bound::RATIO` from `PdkList` without needing any hardcoded list entry.
    let custom = list_rust_proto::ledare::PdkList {
        name: "custom".into(),
        checks: vec![
            list_rust_proto::ledare::CheckEntry {
                key: "custom_figure_check".into(),
                shortfall_uses_figure: true,
                ..Default::default()
            },
            list_rust_proto::ledare::CheckEntry {
                key: "custom_rule_check".into(),
                shortfall_uses_figure: false,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    assert_eq!(
        bound_of_in("custom_figure_check", &custom),
        (Bound::RATIO, "")
    );
    assert_eq!(
        bound_of_in("custom_rule_check", &custom),
        (Bound::UNREAD, "")
    );
}

/// An item's bound and its acceptance's alike by their bits: a NaN with
/// itself, a 0 apart from a -0, none with none and with no bound.
#[test]
fn bounds_alike_by_their_bits() {
    assert!(same_bound(None, None));
    assert!(same_bound(Some(1.5), Some(1.5)));
    assert!(same_bound(Some(f64::NAN), Some(f64::NAN)));
    assert!(!same_bound(
        Some(f64::from_bits(0x7ff8_0000_0000_0001)),
        Some(f64::from_bits(0x7ff8_0000_0000_0002))
    ));
    assert!(!same_bound(Some(0.0), Some(-0.0)));
    assert!(!same_bound(Some(1.5), None));
    assert!(!same_bound(None, Some(f64::NAN)));
}
