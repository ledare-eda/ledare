// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The redundant cuts' check on shapes made up for it by sky130A's via1,
//! and on cells whose statements keep single cuts
//! (redundant_cuts_fixtures.py), read as the sign-off program reads them
//! (`signoff_cells::Cells`), by sky130A's answer: every connection by one
//! cut, whether or not a second would fit, but on the nets that a cell
//! states keep single cuts, its answer, which the report lists apart; and
//! the program's reports of a lowered layout whose statement names its
//! vias, and of the inverter of Ledare's layout tests on both PDKs, as the
//! Python's report tests read them. Their part that the check writes, its
//! findings and its stated single cuts, is the golden test's
//! (testdata/redundant_cuts_reports_golden.txtpb).

use pdk_rust_proto::ledare::Unchecked;
use report_rust_proto::ledare::{SignoffFinding, StatedSingleCuts};
use signoff_fixtures::{cells, own, report, signoff};
use signoff_rust_proto::ledare::{RedundantCuts, redundant_cuts as answer};

const PACKAGE: &str = "ledare/signoff/redundant_cuts";
const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];
const HAZARD: &str = "redundant_cuts";

/// sky130A's answer, by x.18.
fn rules() -> RedundantCuts {
    signoff(PACKAGE, "sky130A")
        .redundant_cuts
        .as_option()
        .cloned()
        .expect("x.18")
}

/// The findings and the stated single cuts of `fixture`, on sky130A, by
/// `hazard`.
fn found_by(fixture: &str, hazard: &RedundantCuts) -> (Vec<SignoffFinding>, Vec<StatedSingleCuts>) {
    cells(PACKAGE, &format!("{fixture}_sky130A"))
        .redundant_cuts(hazard)
        .unwrap_or_else(|e| panic!("{fixture}: {e:?}"))
}

fn items(fixture: &str) -> Vec<String> {
    found_by(fixture, &rules())
        .0
        .into_iter()
        .map(|f| f.item)
        .collect()
}

/// A stated single cut as the Python's tests read it: its item, its cuts,
/// its reason and the vias that it names; each statement's boxes as many
/// as its cuts, by their bottom and then their left.
fn answered(stated: &[StatedSingleCuts]) -> Vec<(String, i32, String, Vec<String>)> {
    for s in stated {
        assert_eq!(s.singles.len(), s.cuts as usize, "{}", s.item);
        let at: Vec<(i64, i64)> = s.singles.iter().map(|r| (r.y0, r.x0)).collect();
        assert!(at.is_sorted(), "{}: {at:?}", s.item);
    }
    let mut found: Vec<_> = stated
        .iter()
        .map(|s| (s.item.clone(), s.cuts, s.why.clone(), s.at.clone()))
        .collect();
    found.sort();
    found
}

/// A pad long enough for two cuts and one a grid step too short for them
/// each have a single cut, which the check holds alike.
#[test]
fn one_cut_is_held_whether_or_not_two_fit() {
    assert_eq!(items("pad_enough"), ["a: via1"]);
    assert_eq!(items("pad_short"), ["a: via1"]);
}

/// A connection by two cuts is redundant already, however long.
#[test]
fn a_pad_that_has_two_already() {
    assert_eq!(items("pad_two"), Vec::<String>::new());
}

/// Two m2 shapes that touch are one piece, and two via1s between it and one
/// m1 one connection, which needs no other.
#[test]
fn a_piece_of_touching_shapes_is_one_conductor() {
    assert_eq!(items("touching"), Vec::<String>::new());
}

#[test]
fn a_cut_that_lands_on_nothing_is_no_connection() {
    assert_eq!(items("unlanded"), Vec::<String>::new());
}

/// Two pads of two nets that touch, each m1 under m2 with one via1, are two
/// connections, not one by two cuts: a conductor's piece is one net's.
#[test]
fn shapes_of_two_nets_that_touch_are_two_pieces() {
    assert_eq!(items("two_nets"), ["a: via1", "b: via1"]);
}

/// Two pads of one net, each a connection by one via1: one finding, at the
/// lower pad's cut, that counts both.
#[test]
fn an_item_per_net_and_cut_at_its_first() {
    let rules = rules();
    let (found, stated) = found_by("two_pads", &rules);
    assert!(stated.is_empty());
    assert_eq!(found.len(), 1);
    let finding = &found[0];
    assert_eq!(finding.hazard, HAZARD);
    assert_eq!(finding.item, "a: via1");
    assert_eq!(
        (finding.value, finding.limit, finding.ratio),
        (0.0, 0.0, 0.0)
    );
    // The lower pad's cut's middle.
    let lowest = own(PACKAGE, "two_pads_sky130A")
        .into_iter()
        .filter(|s| s.layer == "via1")
        .map(|s| s.rect)
        .min_by_key(|r| r.y0)
        .expect("a cut");
    let middle = (lowest.y0 + lowest.y1) as f64 / 2.0 / 1000.0;
    let y = finding.y_um.expect("a place");
    assert!((y - middle).abs() < 5e-8, "{y} != {middle}");
    assert!(
        finding.context.contains("2 connections by one via1"),
        "{}",
        finding.context
    );
    assert!(finding.guideline);
    assert_eq!(finding.source, rules.source);
}

/// A cell that states its net keeps single cuts has no finding of it: the
/// report lists the net and the cut's layer apart, with how many and the
/// reason.
#[test]
fn a_stated_nets_single_cuts_are_its_answer() {
    let (found, stated) = found_by("stated", &rules());
    assert!(found.is_empty());
    assert_eq!(
        answered(&stated),
        [("a: via1".to_string(), 1, "a reason".to_string(), Vec::new())]
    );
    // Its cut, via1's 150 nm from the pad's left end and bottom by m1's
    // enclosures of it, 85 and 55 nm (`_pad`), in the cell's frame.
    let single = &stated[0].singles[0];
    assert_eq!(
        (single.x0, single.y0, single.x1, single.y1),
        (85, 55, 235, 205)
    );
}

/// A placed cell's statement answers for its own single cuts, which its
/// parent's flat reading finds by the parent's net; another net's is held.
#[test]
fn a_statement_holds_in_the_cell_that_makes_it() {
    let (found, stated) = found_by("placed_child", &rules());
    let items: Vec<&str> = found.iter().map(|f| f.item.as_str()).collect();
    assert_eq!(items, ["b: via1"]);
    let whys: Vec<&str> = stated.iter().map(|s| s.why.as_str()).collect();
    assert_eq!(whys, ["the child's reason"]);
}

/// A statement that names the vias that keep one cut answers for the cuts
/// that the cell records those vias drew, wherever its parent places it,
/// turned and mirrored, with the via's name; a cut that another via drew,
/// which it doesn't name, is held.
#[test]
fn a_named_vias_cut_is_its_answer_where_it_is_placed() {
    let (found, stated) = found_by("named_via", &rules());
    assert!(found.is_empty());
    // The child's net, which no parent's net joins, by its path.
    assert_eq!(
        answered(&stated),
        [(
            "X1/a: via1".to_string(),
            1,
            "the child's reason".to_string(),
            vec!["v".to_string()]
        )]
    );
    assert_eq!(items("other_via"), ["a: via1"]);
}

/// A subcell's statement that net a keeps single cuts at every connection,
/// flattened into the cell that places it, turned 180 or mirrored, or turned
/// a quarter, mirrored or not, answers for the cut that its own drawing
/// drew alone (`Shape.scope`), not for the cell's; the cell's own statement
/// of a answers for its own alone.
#[test]
fn a_flattened_subcells_statement_covers_its_own_cuts_alone() {
    for k in 0..4 {
        for own in [false, true] {
            let fixture = format!("flattened_{k}_{}", if own { "own" } else { "bare" });
            let (found, stated) = found_by(&fixture, &rules());
            let items: Vec<&str> = found.iter().map(|f| f.item.as_str()).collect();
            assert_eq!(
                items,
                if own { Vec::new() } else { vec!["a: via1"] },
                "{fixture}"
            );
            let mut expected = vec![(
                "a: via1".to_string(),
                1,
                "the subcell's".to_string(),
                Vec::new(),
            )];
            if own {
                expected.push((
                    "a: via1".to_string(),
                    1,
                    "the cell's".to_string(),
                    Vec::new(),
                ));
            }
            expected.sort();
            assert_eq!(answered(&stated), expected, "{fixture}");
        }
    }
}

/// The cell's own via named `first/v` and the subcell `first`'s via named
/// `v`: each statement that names its via answers for its own drawing's cut
/// alone, by its scope, never by the name's spelling, wherever the subcell
/// stands, its cut found where its placement puts it; and a via of the
/// cell's own named `v:1` is an answer's via as any is. The subcell's
/// statement of v names no cut of the cell's: with the cell's statement of
/// its own `first/v` gone, its cut is held.
#[test]
fn a_vias_name_is_its_own_drawings() {
    for k in 0..4 {
        let (found, stated) = found_by(&format!("vias_named_{k}"), &rules());
        assert!(found.is_empty(), "{k}: {found:?}");
        let mut whys: Vec<(String, i32, Vec<String>)> = stated
            .iter()
            .map(|s| (s.why.clone(), s.cuts, s.at.clone()))
            .collect();
        whys.sort();
        assert_eq!(
            whys,
            [
                (
                    "the cell's other via".to_string(),
                    1,
                    vec!["v:1".to_string()]
                ),
                ("the cell's via".to_string(), 1, vec!["first/v".to_string()]),
                (
                    "the subcell's via".to_string(),
                    1,
                    vec!["first/v".to_string()]
                ),
            ],
            "{k}"
        );
        let (found, stated) = found_by(&format!("vias_bare_{k}"), &rules());
        let items: Vec<&str> = found.iter().map(|f| f.item.as_str()).collect();
        assert_eq!(items, ["a: via1"], "{k}");
        let whys: Vec<&str> = stated.iter().map(|s| s.why.as_str()).collect();
        assert_eq!(whys, ["the subcell's via"], "{k}");
    }
}

#[test]
fn a_pdk_that_doesnt_answer_by_its_cuts_finds_nothing() {
    let unchecked = RedundantCuts {
        answer: Some(answer::Answer::Unchecked(Box::new(Unchecked {
            reason: "made up".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    assert_eq!(found_by("pad_long", &unchecked), (Vec::new(), Vec::new()));
}

/// A statement that names the routing's vias that keep one cut (`at`),
/// lowered, finished and read from the cell's data as the sign-off checks'
/// action reads it: the check accepts the single cuts that those vias drew,
/// and holds any other single cut on its nets, vq's one cut, on its pad,
/// beyond vp's.
#[test]
fn the_named_vias_cuts_alone_are_its_answer() {
    for pdk in PDKS {
        for (case, at, held) in [
            ("three_vias_both", vec!["vp", "vq"], Vec::new()),
            ("three_vias_vp", vec!["vp"], vec!["link: via1"]),
        ] {
            let fixture = format!("{case}_{pdk}");
            let found = report(PACKAGE, &fixture);
            let findings: Vec<&SignoffFinding> = found
                .findings
                .iter()
                .filter(|f| f.hazard == HAZARD && f.item.starts_with("link"))
                .collect();
            let items: Vec<&str> = findings.iter().map(|f| f.item.as_str()).collect();
            assert_eq!(items, held, "{fixture}");
            if let [finding] = findings.as_slice() {
                assert!(
                    finding.context.contains("a connection by one"),
                    "{}",
                    finding.context
                );
                let x = (finding.x_um.expect("a place") * 1000.0).round() as i64;
                let y = (finding.y_um.expect("a place") * 1000.0).round() as i64;
                // q's pad, the leftmost m1 of link, at twice p's distance.
                let pad = own(PACKAGE, &fixture)
                    .into_iter()
                    .filter(|s| s.layer == "m1" && s.net == "link")
                    .map(|s| s.rect)
                    .min_by_key(|r| r.x0)
                    .expect("q's pad");
                assert!(
                    pad.x0 <= x && x <= pad.x1 && pad.y0 <= y && y <= pad.y1,
                    "{fixture}: ({x}, {y}) off q's pad {pad:?}"
                );
            }
            let stated: Vec<(String, i32, String, Vec<String>)> = found
                .stated
                .iter()
                .map(|s| (s.item.clone(), s.cuts, s.why.clone(), s.at.clone()))
                .collect();
            assert_eq!(
                stated,
                [(
                    "link: via1".to_string(),
                    at.len() as i32,
                    "a reason".to_string(),
                    at.iter().map(|v| v.to_string()).collect::<Vec<_>>()
                )],
                "{fixture}"
            );
        }
    }
}

/// The report of the sign-off checks' action says that the check ran on
/// both PDKs, which answer it by the cuts that they hold, and that the
/// inverter of Ledare's layout tests, its rows' heads two cuts and its
/// lowering's vias two where it has room, holds its single cuts on the nets
/// that its drawing states keep them, or none.
#[test]
fn it_runs_on_both_pdks() {
    for pdk in PDKS {
        let found = report(PACKAGE, &format!("inverter_{pdk}"));
        assert!(found.checked.iter().any(|h| h == HAZARD), "{pdk}");
        assert!(!found.unchecked.iter().any(|u| u.hazard == HAZARD), "{pdk}");
        let held: Vec<&str> = found
            .findings
            .iter()
            .filter(|f| f.hazard == HAZARD)
            .map(|f| f.item.as_str())
            .collect();
        assert!(held.is_empty(), "{pdk}: {held:?}");
    }
}
