// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! DRC's line and the decked hazards' lines, on table_test.py's cases of
//! them (LinesTest's of DRC, its listing and its verdict by key), on
//! sky130A's answers of the table's set, as table_test.py's `_drc` builds
//! its report.

use std::collections::BTreeSet;
use std::path::PathBuf;

use buffa::Message;
use drc_proto::drc::Placement;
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
        entries.entry(parts[0], Dict::new).set(
            parts[1],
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

/// What the items' contract finds of `line`: the gate's block of the
/// family and every family's contract (gate.rs).
fn contract(line: &Line) -> Vec<String> {
    let mut found = crate::gate::contract_of(line);
    found.extend(crate::gate::drc_family_problems(line));
    found
}

/// The items' contract, from a known report: every failing rule over, by
/// its role on a deck hazard's line; an antenna violation accepted by its
/// plane's rule's entry, which names it by the rule (`accepted_as`), at
/// the instance that holds its gate, none of the top cell's; and each
/// mutation of the structure, the words left alone, refused.
#[test]
fn the_items_contract() {
    let mut failing = report(vec![rule("M1.1", "width", 2)]);
    failing.violations += 3;
    let plane = &mut failing.decks[1].rules[0];
    plane.violations = 3;
    plane.description = "Antenna violation detected at plane poly".into();
    failing.decks[1].violations = 3;
    let violation = |cell: &str| AntennaViolation {
        cell: cell.into(),
        plane: "poly".into(),
        ratio: 450.0,
        limit: 200.0,
        figure: 2.25,
        gate: cell_rust_proto::ledare::Rect {
            x0: 1,
            y0: 2,
            x1: 3,
            y1: 4,
            ..Default::default()
        }
        .into(),
        ..Default::default()
    };
    failing.decks[1].antennas = vec![violation("toy"), violation("X1")];
    let (drc, antenna) = lines_of(
        &failing,
        &["drc|M1.1||narrow", "antenna|.poly.1|4|a long gate net"],
    );
    let shown: Vec<(&str, &str, bool, &str, &str, &str)> = drc
        .items
        .iter()
        .chain(&antenna.items)
        .map(|i| {
            (
                i.item.as_str(),
                i.role.as_str(),
                i.over,
                i.accepted_by.as_str(),
                i.accepted_as.as_str(),
                i.accepted.as_str(),
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            ("M1.1", "", true, KNOWN_VIOLATION, "", "narrow"),
            (
                ".poly.1",
                RULE,
                true,
                KNOWN_VIOLATION,
                "",
                "a long gate net"
            ),
            (
                "toy",
                crate::drc::ANTENNA,
                true,
                KNOWN_VIOLATION,
                ".poly.1",
                "a long gate net"
            ),
            (
                "X1",
                crate::drc::ANTENNA,
                true,
                KNOWN_VIOLATION,
                ".poly.1",
                "a long gate net"
            ),
        ]
    );
    assert!(antenna.items[1..].iter().all(|i| i.at_most == Some(4.0)));
    let cells: Vec<Vec<&str>> = antenna.items[1..]
        .iter()
        .map(|i| i.places.iter().map(|p| p.cell.as_str()).collect())
        .collect();
    assert_eq!(cells, [vec!["", ""], vec!["X1", "X1"]]);
    assert!(
        antenna.items[1..]
            .iter()
            .flat_map(|i| &i.places)
            .all(|p| p.frame.is_empty())
    );
    for line in [&drc, &antenna] {
        assert_eq!(contract(line), Vec::<String>::new(), "{}", line.check);
    }
    type Change = fn(&mut Line);
    let changes: [(&str, Change); 8] = [
        (
            "its item `toy` carries what accepts it, but nothing accepts it",
            |l| l.items[1].accepted_by.clear(),
        ),
        // Accepted as its rule, by that rule's entry: its reason and bound
        // the rule's, which the gate compares, not the rule's words.
        (
            "its item `toy` is named \".poly.1\" by what accepts it, which its family names no \
             item so",
            |l| l.items[1].accepted = "another reason".into(),
        ),
        (
            "its item `toy` is named \".poly.1\" by what accepts it, which its family names no \
             item so",
            |l| l.items[1].at_most = Some(5.0),
        ),
        (
            "its item `toy` is named \"toy\" by what accepts it, which its family names no item so",
            |l| l.items[1].accepted_as = "toy".into(),
        ),
        (
            "its item `.poly.1` isn't of its line's kinds, or accepted so",
            |l| l.items[0].over = false,
        ),
        (
            "its item `toy` isn't of its line's kinds, or accepted so",
            |l| l.items[1].role = RULE.into(),
        ),
        (
            "its item `.poly.1` isn't of its line's kinds, or accepted so",
            |l| l.items[0].accepted_as = "M1.1".into(),
        ),
        ("its item `toy` has an empty place", |l| {
            l.items[1].places[1] = Place::default()
        }),
    ];
    for (problem, change) in changes {
        let mut changed = antenna.clone();
        change(&mut changed);
        assert_eq!(changed.result, antenna.result);
        let found = contract(&changed);
        assert!(found.iter().any(|p| p == problem), "{problem}: {found:?}");
    }
    // A rule that LVS finds unlike falls short.
    let lvs = crate::lines::lvs_line(&lvs_report_rust_proto::ledare::LvsReport {
        unlike_sizes: vec!["M1 W".into()],
        ..Default::default()
    });
    assert!(lvs.items.iter().all(|i| i.over));
    let mut within = lvs.clone();
    within.items[0].over = false;
    assert_eq!(
        crate::gate::drc_family_problems(&within),
        ["its item `M1 W` isn't of its line's kinds, or accepted so"]
    );
}

/// Every rule of the items' contract that DRC's and a deck hazard's lines
/// meet, on edge inputs (the re-check of C1's fixes): rule names that
/// begin one another ("M1.1", "M1.10") and an empty one, which names a
/// rule by its description; antenna violations of the top cell, of an
/// instance, of none, and one again; entries of an empty reason and of
/// bounds of NaN, -0, 0 and infinity. Each composed line passes the whole
/// gate.
#[test]
fn the_contract_on_edge_inputs() {
    let bounded = std::cell::Cell::new(0);
    for bound in ["nan", "-0", "0", "inf", "-inf", "1", ""] {
        let mut failing = report(vec![
            rule("M1.1", "width", 1),
            rule("M1.10", "space", 2),
            rule("", "a rule of no name", 1),
        ]);
        failing.violations += 3;
        let plane = &mut failing.decks[1].rules[0];
        plane.violations = 3;
        plane.description = "Antenna violation detected at plane poly".into();
        failing.decks[1].violations = 3;
        let violation = |cell: &str| AntennaViolation {
            cell: cell.into(),
            plane: "poly".into(),
            ratio: f64::NAN,
            limit: -0.0,
            figure: f64::INFINITY,
            ..Default::default()
        };
        failing.decks[1].antennas = vec![
            violation("toy"),
            violation("X1"),
            violation(""),
            violation("toy"),
        ];
        let known = [
            format!("drc|M1.1|{bound}|"),
            format!("drc|M1.10|{bound}|why"),
            format!("drc|a rule of no name|{bound}|why"),
            format!("antenna|.poly.1|{bound}|"),
        ];
        let known: Vec<&str> = known.iter().map(String::as_str).collect();
        let (drc, antenna) = lines_of(&failing, &known);
        for line in [&drc, &antenna] {
            assert_eq!(
                crate::gate::consistent_line(line),
                Vec::<String>::new(),
                "{bound}: {}",
                line.result
            );
            bounded.set(bounded.get() + crate::gate::bounds_are_held(line));
        }
    }
    assert!(bounded.get() > 0, "no bound held");
}

/// The items' contract on names and reasons that a sentence's words could
/// be read wrongly of (`gate::HOSTILE`, the third re-check of C1): rules named so, described so and of a name that begins with one; antenna violations of cells and planes named so; entries of them of such reasons.
/// Each composed line passes the whole gate.
#[test]
fn the_contract_on_hostile_names() {
    let holds = |line: &Line, what: &str| {
        assert_eq!(
            crate::gate::consistent_line(line),
            Vec::<String>::new(),
            "{what}: {}",
            line.result
        );
    };
    for name in crate::gate::HOSTILE {
        for why in crate::gate::HOSTILE {
            let mut failing = report(vec![
                rule(name, why, 1),
                rule(&format!("{name}.1"), "space", 2),
                rule("M1.1", name, 1),
            ]);
            failing.violations += 2;
            let plane = &mut failing.decks[1].rules[0];
            plane.violations = 2;
            plane.description = format!("Antenna violation detected at plane {name}");
            failing.decks[1].violations = 2;
            failing.decks[1].antennas = [name, "X11", "toy"]
                .iter()
                .map(|cell| AntennaViolation {
                    cell: (*cell).into(),
                    plane: name.into(),
                    ratio: 2.0,
                    limit: 1.0,
                    figure: 2.0,
                    ..Default::default()
                })
                .collect();
            for known in [
                vec![
                    format!("drc|{name}|1|{why}"),
                    format!("antenna|.poly.1||{why}"),
                ],
                vec![
                    format!("drc|{name}|1|{why}"),
                    format!("drc|{name}.1||{why}"),
                    format!("drc|M1.1||{name}"),
                    format!("antenna|.poly.1||{why}"),
                ],
            ] {
                let known: Vec<&str> = known.iter().map(String::as_str).collect();
                let (drc, antenna) = lines_of(&failing, &known);
                holds(&drc, &format!("drc {name:?} {why:?}"));
                holds(&antenna, &format!("antenna {name:?} {why:?}"));
            }
        }
    }
}

/// A deck's place of `cell`: a KLayout marker's bounds, or Magic's
/// rectangle, of `role`.
fn place(
    cell: &str,
    bounds: Option<[i64; 4]>,
    rect: Option<[i64; 4]>,
    role: &str,
) -> drc_proto::drc::Place {
    let of = |[x0, y0, x1, y1]: [i64; 4]| drc_proto::drc::Rect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    };
    drc_proto::drc::Place {
        cell: cell.into(),
        role: role.into(),
        bounds_nm: bounds.map(of).into(),
        rect: rect.map(of).into(),
        ..Default::default()
    }
}

/// A place as a test reads it: its box, frame and role.
type Placed<'a> = ((i64, i64, i64, i64), &'a str, &'a str);

/// An item's places as (box, frame, role).
fn boxes(item: &Item) -> Vec<Placed<'_>> {
    item.places
        .iter()
        .map(|p| {
            let b = p.box_nm.as_option().expect("a box");
            ((b.x0, b.y0, b.x1, b.y1), p.frame.as_str(), p.role.as_str())
        })
        .collect()
}

/// A failing rule's places are its report's, each a box in nm: a KLayout
/// marker's bounds, Magic's rectangle where it has none, in the frame of
/// its cell, which the place names where it isn't the top cell; on DRC's
/// line and a deck hazard's alike; and the composed lines pass the gate.
#[test]
fn a_failing_rule_is_placed_by_its_reports_boxes() {
    let mut width = rule("M1.1", "width", 3);
    width.places = vec![
        place("toy", Some([1, 2, 3, 4]), None, ""),
        place("child", Some([5, 6, 7, 8]), None, ""),
        place("toy", None, Some([10, 20, 30, 40]), "error area"),
    ];
    let mut failing = report(vec![width]);
    failing.violations += 1;
    let plane = &mut failing.decks[1].rules[0];
    plane.violations = 1;
    plane.places = vec![place("child", Some([0, 0, 9, 9]), None, "")];
    failing.decks[1].violations = 1;
    let (drc, antenna) = lines_of(&failing, &[]);
    assert_eq!(
        boxes(&drc.items[0]),
        [
            ((1, 2, 3, 4), "", ""),
            ((5, 6, 7, 8), "child", ""),
            ((10, 20, 30, 40), "", "error area"),
        ]
    );
    assert_eq!(boxes(&antenna.items[0]), [((0, 0, 9, 9), "child", "")]);
    for line in [&drc, &antenna] {
        assert_eq!(contract(line), Vec::<String>::new(), "{}", line.check);
    }
}

/// A marker's cell is framed as the report names it where the place has no
/// variant, also where the name holds a colon of its own ("via:local", a
/// cell imported from an external GDS file): the table guesses at nothing.
/// The composed lines pass the gate.
#[test]
fn a_markers_cell_is_framed_as_the_report_names_it() {
    let mut width = rule("M1.1", "width", 3);
    width.places = vec![
        place("child", Some([1, 2, 3, 4]), None, ""),
        place("toy", Some([5, 6, 7, 8]), None, ""),
        place("via:local", Some([9, 9, 9, 9]), None, ""),
    ];
    let mut failing = report(vec![width]);
    failing.violations += 1;
    let (drc, _) = lines_of(&failing, &[]);
    assert_eq!(
        boxes(&drc.items[0]),
        [
            ((1, 2, 3, 4), "child", ""),
            ((5, 6, 7, 8), "", ""),
            ((9, 9, 9, 9), "via:local", ""),
        ]
    );
    assert_eq!(contract(&drc), Vec::<String>::new());
}

/// A place in a cell with no variant is framed in its cell, as it holds at
/// every placement of the cell, also where the report lists a placement of
/// the cell: that one is of a variant's place alone.
#[test]
fn a_listed_placement_moves_no_place_without_a_variant() {
    let listed = drc_proto::drc::Place {
        first_placement: Some(placement(180.0, true, 1.0, 20000, 0)).into(),
        ..place("child", Some([1000, 2000, 3000, 2100]), None, "")
    };
    let placed = deck_place(&listed, "toy");
    assert_eq!(
        (
            placed.frame.as_str(),
            placed.variant_cell.as_str(),
            placed.variant.as_str()
        ),
        ("child", "", "")
    );
    let framed = placed.box_nm.as_option().expect("a box");
    assert_eq!(
        (framed.x0, framed.y0, framed.x1, framed.y1),
        (1000, 2000, 3000, 2100)
    );
}

/// A placement as the DRC package's report lists one.
fn placement(angle: f64, mirror: bool, magnification: f64, dx: i64, dy: i64) -> Placement {
    Placement {
        angle_degrees: angle,
        mirror,
        magnification,
        dx_nm: dx,
        dy_nm: dy,
        ..Default::default()
    }
}

/// A box at a placement, in the top cell's frame, as KLayout transforms a
/// point (mirror at the x axis, rotate counterclockwise, scale, displace),
/// the bounds of its corners: r0; m90, a mirror at the y axis, as a block
/// mirrors a child; r90; m45, a mirror at the diagonal; a magnification,
/// which may take it off the nanometre, rounded outward; an angle off a
/// quarter turn, rounded outward; and none where the placement can't place
/// it.
#[test]
fn a_box_at_a_placement() {
    let rect = (1000, 2000, 3000, 2100);
    for (angle, mirror, magnification, dx, dy, expected) in [
        (0.0, false, 1.0, 0, 0, Some((1000, 2000, 3000, 2100))),
        (0.0, false, 1.0, 5, -7, Some((1005, 1993, 3005, 2093))),
        (180.0, true, 1.0, 20000, 0, Some((17000, 2000, 19000, 2100))),
        (90.0, false, 1.0, 0, 0, Some((-2100, 1000, -2000, 3000))),
        (90.0, true, 1.0, 10, 0, Some((2010, 1000, 2110, 3000))),
        (270.0, false, 1.0, 0, 0, Some((2000, -3000, 2100, -1000))),
        (-90.0, false, 1.0, 0, 0, Some((2000, -3000, 2100, -1000))),
        (0.0, false, 2.0, 0, 0, Some((2000, 4000, 6000, 4200))),
        (0.0, false, 1.5, 0, 1, Some((1500, 3001, 4500, 3151))),
        (0.0, false, 1.0005, 0, 0, Some((1000, 2001, 3002, 2102))),
        (45.0, false, 1.0, 0, 0, Some((-778, 2121, 708, 3607))),
        // A fraction of a nanometre that a magnification makes, however
        // small, is real and rounds outward: 3000 by 1.0000001 is 3000.0003.
        (
            0.0,
            false,
            1.000_000_1,
            0,
            0,
            Some((1000, 2000, 3001, 2101)),
        ),
        (0.0, false, 0.0, 0, 0, None),
        (f64::NAN, false, 1.0, 0, 0, None),
        (0.0, false, 1e300, 0, 0, None),
    ] {
        let at = placement(angle, mirror, magnification, dx, dy);
        assert_eq!(
            at_placement(rect, &at),
            expected,
            "{angle} {mirror} {magnification} {dx} {dy}"
        );
    }
}

/// A place in a variant of a cell, as a hierarchical KLayout run reports
/// one, is its box at the one placement of the variant that the report
/// lists, in the top cell's frame, naming the cell and the variant; one
/// whose report lists no placement has no box, and its rule's item counts
/// its violations without placing it. On DRC's line and a deck hazard's
/// alike; the composed lines pass the gate.
#[test]
fn a_place_in_a_variant_is_at_its_listed_placement() {
    let in_variant = |variant: &str, at: Option<Placement>| drc_proto::drc::Place {
        variant: variant.into(),
        first_placement: at.into(),
        ..place("child", Some([1000, 2000, 3000, 2100]), None, "")
    };
    let mirrored = in_variant("m90", Some(placement(180.0, true, 1.0, 20000, 0)));
    let placed = deck_place(&mirrored, "toy");
    assert_eq!(
        (
            placed.frame.as_str(),
            placed.variant_cell.as_str(),
            placed.variant.as_str()
        ),
        ("", "child", "m90")
    );
    assert_eq!(
        deck_place(&in_variant("r90", None), "toy"),
        Place::default()
    );
    let places = vec![
        in_variant("r0", Some(placement(0.0, false, 1.0, 0, 0))),
        mirrored,
        in_variant("r90", None),
        place("child", Some([5, 6, 7, 8]), None, ""),
    ];
    let mut width = rule("M1.1", "width", 3);
    width.places = places.clone();
    let mut failing = report(vec![width]);
    failing.violations += 1;
    let plane = &mut failing.decks[1].rules[0];
    plane.violations = 3;
    plane.places = places;
    failing.decks[1].violations = 3;
    let (drc, antenna) = lines_of(&failing, &[]);
    for line in [&drc, &antenna] {
        let item = &line.items[0];
        assert_eq!(
            boxes(item),
            [
                ((1000, 2000, 3000, 2100), "", ""),
                ((17000, 2000, 19000, 2100), "", ""),
                ((5, 6, 7, 8), "child", ""),
            ]
        );
        let variants: Vec<(&str, &str)> = item
            .places
            .iter()
            .map(|p| (p.variant_cell.as_str(), p.variant.as_str()))
            .collect();
        assert_eq!(variants, [("child", "r0"), ("child", "m90"), ("", "")]);
        assert_eq!(item.places_in_all, 0);
        assert!(
            item.detail.starts_with("3 violation(s) of "),
            "{}",
            item.detail
        );
        assert_eq!(contract(line), Vec::<String>::new(), "{}", line.check);
    }
}

/// A place of a variant as a test reads it: its box, frame, cell and
/// variant.
type OfVariant = ((i64, i64, i64, i64), String, String, String);

/// A layout's report from DRC's actions (ledare/signoff/drc's
/// variants_fixture), whose child, two levels down in a cell that the top
/// places at r0 and mirrored at m90, has a too-narrow Metal1, which the
/// deck reports in two variants of the child: each is placed at the
/// placement of its variant that the report lists, a box in the top cell's
/// frame, naming the child and its variant.
#[test]
fn the_fixtures_variants_are_placed() {
    let rlocation = std::env::var("VARIANTS_DRC_REPORT").expect("set");
    let path = runfiles::Runfiles::create()
        .expect("the test's runfiles")
        .rlocation(&rlocation)
        .expect("in the runfiles");
    let bytes = std::fs::read(path).expect("read");
    let report = DrcReport::decode_from_slice(&bytes).expect("decoded");
    let deck = report
        .decks
        .iter()
        .find(|d| d.deck == "gf180mcu.drc")
        .expect("its deck");
    let width = deck
        .rules
        .iter()
        .find(|r| r.name == "M1.1")
        .expect("its rule");
    let mut placed: Vec<OfVariant> = width
        .places
        .iter()
        .map(|place| deck_place(place, &report.cell))
        .map(|p| {
            let b = p.box_nm.as_option().expect("a box");
            ((b.x0, b.y0, b.x1, b.y1), p.frame, p.variant_cell, p.variant)
        })
        .collect();
    placed.sort();
    let at = |b, variant: &str| (b, String::new(), "CHILD".to_string(), variant.to_string());
    assert_eq!(
        placed,
        [
            at((1000, 2000, 3000, 2100), "r0"),
            at((17000, 2000, 19000, 2100), "m90"),
        ]
    );
}

/// The gate holds a place of a variant to what `deck_place` makes of one:
/// both its cell and its variant, a box, the top cell's frame, of a deck
/// rule's item; each other is refused.
#[test]
fn the_gate_holds_a_place_of_a_variant() {
    let mut width = rule("M1.1", "width", 1);
    width.places = vec![drc_proto::drc::Place {
        variant: "m90".into(),
        first_placement: Some(placement(180.0, true, 1.0, 20000, 0)).into(),
        ..place("child", Some([1000, 2000, 3000, 2100]), None, "")
    }];
    let mut failing = report(vec![width]);
    failing.violations += 1;
    let (drc, _) = lines_of(&failing, &[]);
    assert_eq!(contract(&drc), Vec::<String>::new());
    let changes: [fn(&mut Place); 4] = [
        |p| p.variant.clear(),
        |p| p.variant_cell.clear(),
        |p| p.frame = "child".into(),
        |p| p.box_nm = None.into(),
    ];
    for change in changes {
        let mut changed = drc.clone();
        change(&mut changed.items[0].places[0]);
        assert!(
            crate::gate::contract_of(&changed)
                .iter()
                .any(|p| p.contains("a place of a variant")),
            "{:?}",
            changed.items[0].places[0]
        );
    }
}

/// A rule's item keeps the first `RULE_PLACES` of its places that have a
/// box, in the report's order, and says how many have one in all where it
/// leaves some out (`places_in_all`), 0 where it carries them all: of 100,
/// 101 and 250 boxed places, every fourth followed by places with no box
/// (of a role, of a cell's own frame), which count for nothing; on DRC's
/// line and a deck hazard's alike. Its words count every violation, fewer
/// than its places here, and the composed lines pass the whole gate.
#[test]
fn a_rule_keeps_its_first_hundred_places() {
    for (boxed, in_all) in [(100, 0), (101, 101), (250, 250)] {
        let places = |cell: &str| {
            let mut places = Vec::new();
            for i in 0..boxed {
                places.push(place(cell, Some([i, 0, i + 1, 1]), None, ""));
                if i % 4 == 0 {
                    places.push(place("toy", None, None, "error area"));
                    places.push(place("child", None, None, ""));
                }
            }
            places
        };
        let mut many = rule("M1.1", "width", 7);
        many.places = places("toy");
        let mut failing = report(vec![many]);
        failing.violations += 7;
        let plane = &mut failing.decks[1].rules[0];
        plane.violations = 7;
        plane.places = places("child");
        failing.decks[1].violations = 7;
        let (drc, antenna) = lines_of(&failing, &[]);
        for (line, frame) in [(&drc, ""), (&antenna, "child")] {
            let item = &line.items[0];
            assert_eq!(item.places.len(), RULE_PLACES, "{boxed}");
            assert_eq!(item.places_in_all, in_all, "{boxed}");
            assert_eq!(boxes(item)[0], ((0, 0, 1, 1), frame, ""));
            assert_eq!(boxes(item)[RULE_PLACES - 1].0, (99, 0, 100, 1));
            assert!(
                item.detail.starts_with("7 violation(s) of "),
                "{}",
                item.detail
            );
            assert_eq!(
                crate::gate::consistent_line(line),
                Vec::<String>::new(),
                "{boxed}: {}",
                line.check
            );
        }
    }
    // Fewer than the cap: all carried, none said left out.
    let mut few = rule("M1.1", "width", 1);
    few.places = vec![
        place("toy", Some([1, 2, 3, 4]), None, ""),
        place("toy", None, None, "error area"),
    ];
    let (drc, _) = lines_of(&report(vec![few]), &[]);
    assert_eq!(drc.items[0].places.len(), 1);
    assert_eq!(drc.items[0].places_in_all, 0);
}

/// The gate refuses an item that says places were left out
/// (`places_in_all`) but carries fewer than `RULE_PLACES`, says no more
/// than it carries, or is of another family or kind: an antenna
/// violation's, the electromigration line's.
#[test]
fn the_gate_holds_the_places_left_out() {
    let mut many = rule("M1.1", "width", 1);
    many.places = (0..150)
        .map(|i| place("toy", Some([i, 0, i + 1, 1]), None, ""))
        .collect();
    let mut failing = report(vec![many]);
    failing.violations += 1;
    let plane = &mut failing.decks[1].rules[0];
    plane.violations = 1;
    plane.description = "Antenna violation detected at plane poly".into();
    failing.decks[1].violations = 1;
    failing.decks[1].antennas = vec![AntennaViolation {
        cell: "toy".into(),
        plane: "poly".into(),
        ratio: 450.0,
        limit: 200.0,
        figure: 2.25,
        gate: cell_rust_proto::ledare::Rect {
            x1: 1,
            y1: 1,
            ..Default::default()
        }
        .into(),
        ..Default::default()
    }];
    let (drc, antenna) = lines_of(&failing, &[]);
    assert_eq!(drc.items[0].places_in_all, 150);
    assert_eq!(contract(&drc), Vec::<String>::new());
    let problem = |item: &str| {
        format!(
            "its item `{item}` says that places were left out, but isn't a rule's first \
             {RULE_PLACES} of more"
        )
    };
    type Change = fn(&mut Item);
    let changes: [Change; 4] = [
        |i| {
            i.places.pop();
        },
        |i| i.places_in_all = 100,
        |i| i.places_in_all = 99,
        |i| {
            i.places.truncate(3);
            i.places_in_all = 2;
        },
    ];
    for (at, change) in changes.iter().enumerate() {
        let mut changed = drc.clone();
        change(&mut changed.items[0]);
        let found = contract(&changed);
        assert!(found.contains(&problem("M1.1")), "{at}: {found:?}");
    }
    // An antenna violation's item, which carries its two places.
    let antenna_at = antenna
        .items
        .iter()
        .position(|i| i.role == crate::drc::ANTENNA)
        .expect("an antenna violation");
    let mut changed = antenna.clone();
    changed.items[antenna_at].places_in_all = 3;
    assert!(contract(&changed).contains(&problem("toy")));
    // Another family's item, even of a hundred places.
    let mut other = drc.clone();
    other.family = Family::ELECTROMIGRATION.into();
    assert!(
        crate::gate::drc_family_problems(&other).contains(&problem("M1.1")),
        "{:?}",
        crate::gate::drc_family_problems(&other)
    );
}

/// The gate refuses a failing rule placed by other than its report's
/// boxes: a device, a net, a layer, a point, an instance, a place without a
/// box or with its corners out of order, and more places than the
/// composer keeps; an antenna violation's places, at its instance, are
/// held as before.
#[test]
fn the_gate_holds_a_rules_places() {
    let mut width = rule("M1.1", "width", 1);
    width.places = vec![place("toy", Some([1, 2, 3, 4]), None, "")];
    let mut failing = report(vec![width]);
    failing.violations += 1;
    let plane = &mut failing.decks[1].rules[0];
    plane.violations = 1;
    plane.places = vec![place("toy", Some([1, 2, 3, 4]), None, "")];
    failing.decks[1].violations = 1;
    let (drc, antenna) = lines_of(&failing, &[]);
    type Change = fn(&mut Place);
    let changes: [Change; 9] = [
        |p| p.devices = vec!["M1".into()],
        |p| p.nets = vec!["out".into()],
        |p| p.layer = "m1".into(),
        |p| p.x_um = Some(1.0),
        |p| p.cell = "X1".into(),
        |p| p.drawing = "first".into(),
        |p| p.box_nm = Default::default(),
        |p| p.box_nm.as_option_mut().expect("a box").x1 = 0,
        |p| p.box_nm.as_option_mut().expect("a box").y1 = 0,
    ];
    for (line, name) in [(&drc, "M1.1"), (&antenna, ".poly.1")] {
        let problem = format!(
            "its rule `{name}` is placed by other than at most {RULE_PLACES} of its report's boxes"
        );
        for (at, change) in changes.iter().enumerate() {
            let mut changed = line.clone();
            change(&mut changed.items[0].places[0]);
            let found = contract(&changed);
            assert!(found.contains(&problem), "{name} {at}: {found:?}");
        }
        let mut more = line.clone();
        let first = more.items[0].places[0].clone();
        more.items[0].places = vec![first; RULE_PLACES + 1];
        assert!(contract(&more).contains(&problem), "{name}");
        let mut most = line.clone();
        let first = most.items[0].places[0].clone();
        most.items[0].places = vec![first; RULE_PLACES];
        assert_eq!(contract(&most), Vec::<String>::new(), "{name}");
    }
}
