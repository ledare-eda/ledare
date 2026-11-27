//! DRC's line and the decked hazards' lines, on table_test.py's cases of
//! them (LinesTest's of DRC, its listing and its verdict by key), on
//! sky130A's answers of the table's set, as table_test.py's `_drc` builds
//! its report.

use std::collections::BTreeSet;
use std::path::PathBuf;

use buffa::Message;
use drc_report_rust_proto::ledare::{AntennaViolation, DrcDeck, DrcRule};
use listing::{Dict, Entry};
use signoff_rust_proto::ledare::Signoff;

use super::*;

/// sky130A's answers of the table's set: its catalogue's bytes and the
/// catalogue.
fn sky130a() -> (Vec<u8>, Signoff) {
    let rlocation = std::env::var("SKY130A_ANSWERS").expect("set");
    let path: PathBuf = runfiles::Runfiles::create()
        .expect("the test's runfiles")
        .rlocation(&rlocation)
        .expect("in the runfiles");
    let filled = signoff_answers_rust_proto::ledare::SignoffAnswers::decode_from_slice(
        &std::fs::read(path).expect("read"),
    )
    .expect("decoded");
    let catalogue = filled.answers.as_option().cloned().expect("a catalogue");
    (catalogue.encode_to_vec(), catalogue)
}

/// The antenna's rules on sky130A, which its own deck reports.
const ANTENNA: [&str; 13] = [
    ".poly.1", ".licon.1", ".li.1", ".mcon.1", ".met1.1", ".via.1", ".met2.1", ".via2.1",
    ".met3.1", "via3.1", "met4.1", "via4.1", "met5.1",
];

/// SKY130's PDK and own decks, with no antenna finding (`_drc`).
fn report(rules: Vec<DrcRule>) -> DrcReport {
    let violations: i64 = rules.iter().map(|rule| rule.violations).sum();
    DrcReport {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        violations,
        decks: vec![
            DrcDeck {
                kind: catalogue::KLAYOUT_DRC.into(),
                deck: "sky130A_mr.drc".into(),
                options: vec!["feol=true".into(), "beol=true".into()],
                violations,
                rules,
                ..Default::default()
            },
            DrcDeck {
                kind: catalogue::OWN.into(),
                deck: "own.drc".into(),
                rules: ANTENNA
                    .iter()
                    .map(|name| DrcRule {
                        name: name.to_string(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn rule(name: &str, description: &str, violations: i64) -> DrcRule {
    DrcRule {
        name: name.into(),
        description: description.into(),
        violations,
        ..Default::default()
    }
}

/// What the block lists, of `<check>|<item>|<at_most>|<why>` lines, and the
/// checks whose listed shortfall marks it unfinished (`_listed`,
/// `_UNFINISHING`).
fn listed(known: &[&str]) -> Listed {
    let mut entries: Dict<Dict<Entry>> = Dict::new();
    for line in known {
        let parts: Vec<&str> = line.splitn(4, '|').collect();
        let at_most = (!parts[2].is_empty()).then(|| parts[2].parse().expect("a float"));
        entries.entry(parts[0].as_bytes(), Dict::new).set(
            parts[1].as_bytes(),
            Entry {
                why: parts[3].into(),
                at_most,
            },
        );
    }
    Listed {
        unfinishing: ["antenna", "drc", "postlayout", "tap_distance"]
            .into_iter()
            .map(String::from)
            .collect::<BTreeSet<_>>(),
        listed_entries: entries,
        ..Listed::default()
    }
}

/// What sky130A's answers say its decks leave out, on the DRC line.
const DENSITY: &str = "Density isn't checked: its rules are a die's, in windows of 700 um, \
                       which fill brings up to their coverage; a block alone can't be held to \
                       them";

/// The DRC line and the antenna's of `report` by what `known` lists.
fn lines_of(report: &DrcReport, known: &[&str]) -> (Line, Line) {
    let (bytes, answers) = sky130a();
    let catalogue = catalogue::read(&bytes).expect("a catalogue");
    let decked = catalogue::decked(&catalogue);
    let hazards = catalogue::hazards(&catalogue);
    let antenna = hazards
        .iter()
        .find(|(hazard, _)| *hazard == "antenna")
        .and_then(|(_, answer)| answer.as_ref())
        .expect("sky130A answers the antenna");
    let listed = listed(known);
    let verdict = drc_verdict(report, &decked, &listed, &[]).expect("a verdict");
    (
        drc_line(report, &decked, &answers, &listed, &verdict).expect("DRC"),
        deck_line("antenna", antenna, report, &decked, &listed, &verdict).expect("the antenna"),
    )
}

/// A block that passes: no violations, what the decks leave out, and the
/// decks that ran, the antenna's alone on its own line.
#[test]
fn a_block_that_passes() {
    let (drc, antenna) = lines_of(&report(Vec::new()), &[]);
    assert_eq!(drc.rating.as_known(), Some(Rating::OK));
    assert_eq!(drc.result, format!("No violations. {DENSITY}"));
    assert!(drc.joined);
    assert_eq!(
        drc.by,
        "KLayout's `sky130A_mr.drc` with `feol=true` and `beol=true`; the DRC package's \
         `own.drc`"
    );
    assert_eq!(
        (antenna.check.as_str(), antenna.result.as_str()),
        ("Antenna", "No violations")
    );
    assert_eq!(
        antenna.by,
        "the DRC package's `own.drc`, by the 13 of its rules that report the hazard"
    );
    assert_eq!(
        (antenna.family.as_known(), antenna.key.as_str()),
        (Some(Family::DECK), "antenna")
    );
}

/// What the block lists with why and its bound: a DRC rule, which marks
/// the block unfinished, an issue that its check identified, Not OK.
#[test]
fn what_the_block_lists_with_why_and_its_bound() {
    let failing = report(vec![rule("M1.1", "M1.1 : width", 2)]);
    let (drc, _) = lines_of(&failing, &["drc|M1.1||a stub of the picture's"]);
    assert_eq!(
        drc.result,
        format!(
            "Accepts `M1.1` (2 violations): a stub of the picture's. Listing it marks the \
             block unfinished: no other block can use it. {DENSITY}"
        )
    );
    assert_eq!(drc.rating.as_known(), Some(Rating::NOT_OK));
    assert_eq!(drc.items.len(), 1);
    assert_eq!(drc.items[0].accepted, "a stub of the picture's");
}

/// A failing rule's item carries the bound that the block's entry states,
/// as its reason (the review of MR 4, case 2).
#[test]
fn a_listed_rules_item_carries_its_bound() {
    let failing = report(vec![rule("M1.1", "M1.1 : width", 2)]);
    let (drc, _) = lines_of(&failing, &["drc|M1.1|1.25|accepted"]);
    assert_eq!(
        (drc.items[0].accepted.as_str(), drc.items[0].at_most),
        ("accepted", Some(1.25))
    );
    let (unbounded, _) = lines_of(&failing, &["drc|M1.1||accepted"]);
    assert_eq!(unbounded.items[0].at_most, None);
}

/// A check that fails says what fails it, as the DRC test says it.
#[test]
fn a_check_that_fails_says_what_fails_it() {
    let failing = report(vec![rule("M1.1", "M1.1 : width", 1)]);
    let (drc, _) = lines_of(&failing, &["drc|M2.1||gone"]);
    assert!(
        drc.result.starts_with(
            "Fails: M1.1 fails, 1 violation(s) of klayout_drc sky130A_mr.drc, which \
             known_violations doesn't list for drc on sky130A; known_violations lists M2.1 \
             for drc, which names no rule of the decks that ran on sky130A"
        ),
        "{}",
        drc.result
    );
    assert_eq!(drc.rating.as_known(), Some(Rating::NOT_OK));
}

/// The DRC test's verdict by key: a count of the decks' violations that
/// doesn't add up fails DRC's line, and the antenna's stays clean.
#[test]
fn the_drc_tests_verdict_by_key() {
    let mut miscounted = report(vec![rule("M1.1", "M1.1", 1)]);
    miscounted.violations = 2;
    let (drc, antenna) = lines_of(&miscounted, &["drc|M1.1||a stub"]);
    assert!(
        drc.result
            .starts_with("Fails: the report counts 2 violation(s), but its decks' rules 1"),
        "{}",
        drc.result
    );
    assert_eq!(antenna.result, "No violations");
}

/// A hazard's failing rules and its antenna violations are its line's
/// items, each violation at its gate and its antenna; a rule that the
/// hazard's answer claims is the hazard's, not DRC's.
#[test]
fn a_hazards_rules_and_violations_are_its_items() {
    let mut failing = report(Vec::new());
    failing.decks[1].rules[0].violations = 3;
    failing.decks[1].violations = 3;
    failing.violations = 3;
    failing.decks[1].antennas.push(AntennaViolation {
        cell: "toy".into(),
        plane: "poly".into(),
        ratio: 450.0,
        limit: 200.0,
        figure: 2.25,
        ..Default::default()
    });
    let (drc, antenna) = lines_of(&failing, &["antenna|.poly.1||a long gate net"]);
    assert_eq!(drc.result, format!("No violations. {DENSITY}"));
    assert_eq!(
        antenna.result,
        "Accepts `.poly.1` (3 violations): a long gate net. Listing it marks the block \
         unfinished: no other block can use it"
    );
    assert_eq!(antenna.items.len(), 2);
    let roles: Vec<&str> = antenna.items[1]
        .places
        .iter()
        .map(|p| p.role.as_str())
        .collect();
    assert_eq!(roles, ["gate", "antenna"]);
}

/// An unknown deck's tool is "The deck", as table.py's `_TOOLS.get` says.
#[test]
fn a_deck_of_no_known_tool() {
    let deck = DrcDeck {
        kind: 9.into(),
        deck: "x.drc".into(),
        ..Default::default()
    };
    assert_eq!(deck_words(&deck_of(&deck)), "The deck `x.drc`");
}
