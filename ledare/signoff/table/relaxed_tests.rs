// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! G13's lines, the rows' and the gaps held equal, on table_test.py's
//! cases of them (PackageGuidelineTextTest's).

use cell_rust_proto::ledare::Rect;
use report_rust_proto::ledare::{StatedGap, StatedGapsAlike, StatedLeastRows, StatedLeastWidth};

use super::*;

/// What a descriptor's relaxed figure reads, as the lines name it.
const SOURCE: &str = "the low end of a range";

fn signoff() -> SignoffReport {
    SignoffReport {
        cell: "toy".into(),
        pdk: "gf180mcuD".into(),
        ..Default::default()
    }
}

fn finding(
    layer: &str,
    kind: RelaxedKind,
    explanation: RelaxedExplanation,
    why: &str,
) -> G13LineFinding {
    G13LineFinding {
        cell: "toy".into(),
        net: "clk".into(),
        layer: layer.into(),
        kind: kind.into(),
        explanation: explanation.into(),
        why: why.into(),
        ..Default::default()
    }
}

fn rating(line: &Line) -> Option<Rating> {
    line.rating.as_known()
}

/// An end cap's and an enclosure's findings show on lines of their own
/// kinds, each with its statement or the pass's outcome, apart from the
/// widths'.
#[test]
fn g13_end_caps_and_enclosures_have_lines_of_their_own() {
    let mut report = signoff();
    report.g13_lines.push(finding(
        "poly",
        RelaxedKind::RELAXED_END_CAP,
        RelaxedExplanation::RELAXED_EXPLANATION_STATED,
        "measured gate load",
    ));
    report.g13_lines.push(G13LineFinding {
        net: "a".into(),
        ..finding(
            "m2",
            RelaxedKind::RELAXED_ENCLOSURE,
            RelaxedExplanation::RELAXED_EXPLANATION_OUTCOME,
            "a neighbouring cut's pad wants the same room, and neither takes it",
        )
    });
    let caps = g13_line(&report, &[], 10, SOURCE, RelaxedKind::RELAXED_END_CAP).expect("a kind");
    assert_eq!(caps.check, "Relaxed gate end cap");
    assert_eq!(
        caps.result,
        "Accepts least_end_caps (1): measured gate load"
    );
    assert!(
        caps.by.contains("10 % above the least end cap"),
        "{}",
        caps.by
    );
    let cuts = g13_line(&report, &[], 10, SOURCE, RelaxedKind::RELAXED_ENCLOSURE).expect("a kind");
    assert_eq!(cuts.check, "Relaxed cut enclosure");
    assert!(
        cuts.result
            .contains("1 cut with room left at the least enclosure: a "),
        "{}",
        cuts.result
    );
    let widths = g13_line(&report, &[], 10, SOURCE, RelaxedKind::RELAXED_WIDTH).expect("a kind");
    assert_eq!(
        (widths.result.as_str(), rating(&widths)),
        ("No findings", Some(Rating::OK))
    );
    assert_eq!(
        (caps.key.as_str(), cuts.key.as_str(), widths.key.as_str()),
        ("g13_end_cap", "g13_enclosure", "g13")
    );
    assert!(
        [&caps, &cuts, &widths]
            .iter()
            .all(|line| line.basis.as_known() == Some(Basis::GUIDELINE))
    );
}

/// G13's statements show as accepted guidelines: a statement's, the pass's
/// outcome, neither, and the block's decline of G13 pinned by its count.
#[test]
fn g13_statements_are_visible_as_accepted_guidelines() {
    let mut report = signoff();
    report.g13_lines.push(G13LineFinding {
        line: Rect {
            x0: 0,
            y0: 0,
            x1: 280,
            y1: 2000,
            ..Default::default()
        }
        .into(),
        target_width_nm: 310,
        drawn_width_nm: 280,
        ..finding(
            "m3",
            RelaxedKind::RELAXED_WIDTH,
            RelaxedExplanation::RELAXED_EXPLANATION_STATED,
            "measured clock coupling",
        )
    });
    let stated = g13_line(&report, &[], 10, SOURCE, RelaxedKind::RELAXED_WIDTH).expect("a kind");
    assert!(
        stated
            .result
            .contains("Accepts no_widening (1): measured clock coupling")
    );
    assert_eq!(rating(&stated), Some(Rating::NOT_FOLLOWED));
    assert!(stated.by.contains("10 % above the least width"));
    assert!(
        stated
            .by
            .contains("(Ledare's reading of the low end of a range)")
    );
    assert!(
        g13_line(&report, &[], 20, SOURCE, RelaxedKind::RELAXED_WIDTH)
            .expect("a kind")
            .by
            .contains("20 % above the least width")
    );
    let mut sparse = signoff();
    sparse.stated_least_widths.push(StatedLeastWidth {
        cell: "toy".into(),
        net: "clk".into(),
        layer: "m3".into(),
        why: "measured clock coupling".into(),
        ..Default::default()
    });
    let without_room =
        g13_line(&sparse, &[], 10, SOURCE, RelaxedKind::RELAXED_WIDTH).expect("a kind");
    assert_eq!(
        (without_room.result.as_str(), rating(&without_room)),
        ("No findings", Some(Rating::OK))
    );
    assert_eq!(
        rating(
            &g13_line(
                &SignoffReport::default(),
                &[],
                10,
                SOURCE,
                RelaxedKind::RELAXED_WIDTH
            )
            .expect("a kind")
        ),
        Some(Rating::OK)
    );
    report.g13_lines[0].explanation = RelaxedExplanation::RELAXED_EXPLANATION_OUTCOME.into();
    report.g13_lines[0].why = "its mirror image has no room for the same addition".into();
    let explained = g13_line(&report, &[], 10, SOURCE, RelaxedKind::RELAXED_WIDTH).expect("a kind");
    assert_eq!(
        explained.result,
        "1 line with room left at the least width: its mirror image has no room for the same \
         addition"
    );
    assert_eq!(rating(&explained), Some(Rating::NOT_FOLLOWED));
    report.g13_lines[0].explanation = RelaxedExplanation::RELAXED_EXPLANATION_UNEXPLAINED.into();
    report.g13_lines[0].why = String::new();
    let uncovered = g13_line(&report, &[], 10, SOURCE, RelaxedKind::RELAXED_WIDTH).expect("a kind");
    assert_eq!(uncovered.result, "1 line with room and no recorded outcome");
    assert_eq!(rating(&uncovered), Some(Rating::NOT_FOLLOWED));
    let decline: Decline = (
        "G13".into(),
        vec![("G13_m3".into(), 1)],
        "measured load".into(),
    );
    let declined =
        g13_line(&report, &[decline], 10, SOURCE, RelaxedKind::RELAXED_WIDTH).expect("a kind");
    assert_eq!(
        declined.result,
        "Accepts guideline_decline (1): measured load"
    );
    assert_eq!(rating(&declined), Some(Rating::NOT_FOLLOWED));
    // Two nets' metal nearer than the relaxed space, which nothing explains.
    report.g13_lines[0].kind = RelaxedKind::RELAXED_SPACE.into();
    let space = g13_line(&report, &[], 10, SOURCE, RelaxedKind::RELAXED_SPACE).expect("a kind");
    assert_eq!(
        space.result,
        "1 pair nearer than the relaxed space and no recorded outcome"
    );
}

/// A cell's statement that its rows keep a figure at the PDK's least shows
/// Not followed on that figure's line, with the cells whose rows it keeps
/// and its reason; a line with none is OK.
#[test]
fn the_rows_allow_min_space_are_visible_with_their_scope() {
    let mut report = signoff();
    for path in ["", "X1"] {
        report.stated_least_rows.push(StatedLeastRows {
            path: path.into(),
            layers: vec!["diff".into()],
            why: "the picture's columns pin the rows".into(),
            ..Default::default()
        });
    }
    let steps = rows_line(&report, 10, SOURCE, "diff").expect("a layer");
    assert_eq!(steps.check, "Relaxed step gate end");
    assert_eq!(
        steps.result,
        "Accepts allow_min_space (layers=diff, the block's rows, X1's rows): the picture's \
         columns pin the rows"
    );
    assert_eq!(rating(&steps), Some(Rating::NOT_FOLLOWED));
    assert!(
        steps
            .by
            .contains("10 % above the least end of the wider gate")
    );
    let poly = rows_line(&report, 10, SOURCE, "poly").expect("a layer");
    assert_eq!(poly.check, "Relaxed poly-to-diffusion space");
    assert_eq!(rating(&poly), Some(Rating::OK));
    assert_eq!(
        (steps.key.as_str(), poly.key.as_str()),
        ("rows_diff", "rows_poly")
    );
}

fn gap(upper: &str, lower: &str, width: i64) -> StatedGap {
    StatedGap {
        upper: upper.into(),
        lower: lower.into(),
        width,
        ..Default::default()
    }
}

/// A cell's statement that gaps between its rows are held equal is listed
/// with its gaps, their width as the cell measured them and its reason,
/// those of one cell and reason together: OK where each statement's gaps
/// stand equal, Not OK where one's don't; Unlisted where no cell states
/// one.
#[test]
fn gaps_held_equal_are_listed_with_their_widths_and_reason() {
    let mut report = signoff();
    assert_eq!(gaps_alike_line(&report).rating.as_known(), Some(UNLISTED));
    for (upper, lower, other, width) in [("a", "b", "c", 600), ("b", "e", "f", 900)] {
        report.stated_gaps_alike.push(StatedGapsAlike {
            path: String::new(),
            why: "images".into(),
            gaps: vec![
                gap(upper, lower, width),
                gap(other, &format!("{other}2"), width),
            ],
            ..Default::default()
        });
    }
    let held = gaps_alike_line(&report);
    assert_eq!(
        (held.check.as_str(), held.result.as_str(), rating(&held)),
        (
            "Gaps held equal",
            "a to b and c to c2, 0.6 um; b to e and f to f2, 0.9 um: images",
            Some(Rating::OK)
        )
    );
    assert!(held.by.contains("between the rows' envelopes in the cell"));
    assert!(held.by.contains("as the drawing step states"));
    report.stated_gaps_alike.push(StatedGapsAlike {
        path: "X1".into(),
        why: "images".into(),
        gaps: vec![gap("a", "b", 600), gap("c", "d", 700)],
        ..Default::default()
    });
    let apart = gaps_alike_line(&report);
    assert_eq!(rating(&apart), Some(Rating::NOT_OK));
    assert!(
        apart
            .result
            .starts_with("X1's a to b 0.6 um and c to d 0.7 um stand apart: images. "),
        "{}",
        apart.result
    );
    // Each statement an item, each of its gaps after it.
    assert_eq!(apart.items.len(), 9);
}

/// A G13 item of a line's width is a least's comparison: its drawn width
/// against the relaxed target, the target's ratio to it, short of it; and
/// what explains it as its line counts it, here the block's decline of
/// G13, whose reason is its acceptance (the review of MR 4, case 1).
#[test]
fn a_g13_items_comparison_and_its_acceptance() {
    let mut report = signoff();
    report.g13_lines.push(G13LineFinding {
        target_width_nm: 310,
        drawn_width_nm: 280,
        ..finding(
            "m3",
            RelaxedKind::RELAXED_WIDTH,
            RelaxedExplanation::RELAXED_EXPLANATION_UNEXPLAINED,
            "",
        )
    });
    let decline: Decline = ("G13".into(), vec![("G13_m3".into(), 1)], "load".into());
    let line =
        g13_line(&report, &[decline], 10, SOURCE, RelaxedKind::RELAXED_WIDTH).expect("a kind");
    let item = &line.items[0];
    assert_eq!(
        (
            item.held,
            item.least,
            item.over,
            item.ratio,
            item.accepted.as_str(),
            item.accepted_by.as_str()
        ),
        (true, true, true, 310.0 / 280.0, "load", "guideline_decline")
    );
    // The decline counts the findings that it accepts and bounds none: an
    // item that it accepts with a bound is refused, though the bound's kind
    // is its check's (`Bound::UNREAD`) and the decline still accepts it by
    // its statement and reason.
    assert_eq!(contract(&line), Vec::<String>::new());
    let mut bounded = line.clone();
    bounded.items[0].at_most = Some(1.5);
    let refused = format!(
        "its item `{}` has a bound of no entry's",
        bounded.items[0].item
    );
    let found = contract(&bounded);
    assert!(found.contains(&refused), "{found:?}");
    // A statement's and an outcome's reasons are theirs; unexplained or an
    // unrecognized wire explanation yields none.
    report.g13_lines[0].explanation = RelaxedExplanation::RELAXED_EXPLANATION_STATED.into();
    report.g13_lines[0].why = "measured".into();
    let stated = g13_line(&report, &[], 10, SOURCE, RelaxedKind::RELAXED_WIDTH).expect("a kind");
    assert_eq!(
        (
            stated.items[0].accepted_by.as_str(),
            stated.items[0].accepted.as_str()
        ),
        ("no_widening", "measured")
    );
    report.g13_lines[0].explanation = 99.into();
    let other = g13_line(&report, &[], 10, SOURCE, RelaxedKind::RELAXED_WIDTH).expect("a kind");
    assert_eq!(
        (
            other.items[0].accepted_by.as_str(),
            other.items[0].accepted.as_str()
        ),
        ("", "")
    );
}

/// What explains each finding of a line that mixes them, as the line counts
/// them: a statement of its kind's minimum before the pass's outcome, and
/// either before the block's decline of G13, which explains only what
/// nothing else does; each item its explanation and reason (the re-check
/// of MR 4's review fixes).
#[test]
fn a_mixed_lines_items_are_explained_as_it_counts_them() {
    let mut report = signoff();
    for (explanation, why) in [
        (
            buffa::EnumValue::from(RelaxedExplanation::RELAXED_EXPLANATION_STATED),
            "measured",
        ),
        (
            buffa::EnumValue::from(RelaxedExplanation::RELAXED_EXPLANATION_OUTCOME),
            "its mirror image has no room",
        ),
        (
            buffa::EnumValue::from(RelaxedExplanation::RELAXED_EXPLANATION_UNEXPLAINED),
            "",
        ),
        (buffa::EnumValue::Unknown(99), "unrecognized"),
        (
            buffa::EnumValue::from(RelaxedExplanation::RELAXED_EXPLANATION_OUTCOME),
            "",
        ),
    ] {
        report.g13_lines.push(G13LineFinding {
            target_width_nm: 310,
            drawn_width_nm: 280,
            explanation,
            ..finding(
                "m3",
                RelaxedKind::RELAXED_WIDTH,
                RelaxedExplanation::RELAXED_EXPLANATION_UNEXPLAINED,
                why,
            )
        });
    }
    let decline: Decline = ("G13".into(), vec![("G13_m3".into(), 3)], "load".into());
    let line =
        g13_line(&report, &[decline], 10, SOURCE, RelaxedKind::RELAXED_WIDTH).expect("a kind");
    let explained: Vec<(&str, &str)> = line
        .items
        .iter()
        .map(|i| (i.accepted_by.as_str(), i.accepted.as_str()))
        .collect();
    assert!(line.items.iter().all(|i| i.detail.is_empty()));
    assert_eq!(
        explained,
        [
            ("no_widening", "measured"),
            ("outcome", "its mirror image has no room"),
            ("guideline_decline", "load"),
            ("guideline_decline", "load"),
            ("guideline_decline", "load"),
        ]
    );
    assert_eq!(
        line.result,
        "Accepts no_widening (1): measured. 1 line with room left at the least width: its \
         mirror image has no room. Accepts guideline_decline (3): load"
    );
    // Without the decline, nothing explains the three.
    let undeclined =
        g13_line(&report, &[], 10, SOURCE, RelaxedKind::RELAXED_WIDTH).expect("a kind");
    assert_eq!(
        undeclined.items[2..]
            .iter()
            .map(|i| (i.accepted_by.as_str(), i.accepted.as_str()))
            .collect::<Vec<_>>(),
        [("", ""), ("", ""), ("", "")]
    );
}

/// A drawn width of 0 under a target is infinitely short of it, which the
/// item says, and its data keeps; a finding without a target, none of
/// whose widths a figure holds, is no comparison.
#[test]
fn a_drawn_width_of_zero_and_a_target_of_zero() {
    use buffa::Message;
    let mut report = signoff();
    report.g13_lines.push(G13LineFinding {
        target_width_nm: 310,
        drawn_width_nm: 0,
        ..finding(
            "m3",
            RelaxedKind::RELAXED_WIDTH,
            RelaxedExplanation::RELAXED_EXPLANATION_UNEXPLAINED,
            "",
        )
    });
    report.g13_lines.push(G13LineFinding {
        target_width_nm: 0,
        drawn_width_nm: 0,
        net: "a".into(),
        ..finding(
            "m3",
            RelaxedKind::RELAXED_WIDTH,
            RelaxedExplanation::RELAXED_EXPLANATION_UNEXPLAINED,
            "",
        )
    });
    let line = g13_line(&report, &[], 10, SOURCE, RelaxedKind::RELAXED_WIDTH).expect("a kind");
    let zero = &line.items[0];
    assert_eq!(
        (zero.held, zero.least, zero.over, zero.ratio),
        (true, true, true, f64::INFINITY)
    );
    let untargeted = &line.items[1];
    assert_eq!(
        (
            untargeted.held,
            untargeted.least,
            untargeted.over,
            untargeted.ratio
        ),
        (false, false, true, 0.0)
    );
    assert_eq!(line.result, "2 lines with room and no recorded outcome");
    let decoded = Line::decode_from_slice(&line.encode_to_vec()).expect("decodes");
    assert_eq!(decoded, line);
}

/// What the items' contract finds of `line`: the gate's block of the
/// family and every family's contract (gate.rs).
fn contract(line: &Line) -> Vec<String> {
    let mut found = crate::gate::contract_of(line);
    found.extend(crate::gate::drc_family_problems(line));
    found
}

/// The items' contract of G13's, the rows' and the gaps' lines, from a known
/// report: a G13 finding over, whether a figure holds it or not, accepted by
/// what explains it (`accepted_by`), its detail no code; its box in the
/// frame of the cell that found it, "" of the top cell, with the drawing
/// that drew its line; a rows' statement over, accepted by it, named by its
/// cell, "the block" of the block's own, its words in its detail; and a gap
/// held equal accepted by nothing, its statement's reason in its detail.
/// Each mutation of the structure, the words left alone, is refused.
#[test]
fn the_items_contract() {
    let mut report = signoff();
    let line = Rect {
        x0: 0,
        y0: 0,
        x1: 280,
        y1: 900,
        ..Default::default()
    };
    report.g13_lines.push(G13LineFinding {
        target_width_nm: 310,
        drawn_width_nm: 280,
        line: line.clone().into(),
        ..finding(
            "m3",
            RelaxedKind::RELAXED_WIDTH,
            RelaxedExplanation::RELAXED_EXPLANATION_STATED,
            "measured",
        )
    });
    report.g13_lines.push(G13LineFinding {
        cell: "inv_1a2b".into(),
        scope: "first".into(),
        target_width_nm: 310,
        drawn_width_nm: 280,
        line: line.into(),
        ..finding(
            "m3",
            RelaxedKind::RELAXED_WIDTH,
            RelaxedExplanation::RELAXED_EXPLANATION_OUTCOME,
            "its mirror image has no room",
        )
    });
    let g13 = g13_line(&report, &[], 10, SOURCE, RelaxedKind::RELAXED_WIDTH).expect("a kind");
    let shown: Vec<(&str, &str, bool, &str, &str, &str)> = g13
        .items
        .iter()
        .map(|i| {
            (
                i.accepted_by.as_str(),
                i.accepted.as_str(),
                i.over,
                i.places[0].frame.as_str(),
                i.places[0].cell.as_str(),
                i.places[0].drawing.as_str(),
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            ("no_widening", "measured", true, "", "", ""),
            (
                "outcome",
                "its mirror image has no room",
                true,
                "inv_1a2b",
                "",
                "first"
            ),
        ]
    );
    assert!(g13.items.iter().all(|i| i.detail.is_empty()));
    assert_eq!(contract(&g13), Vec::<String>::new());
    // An end cap's finding, which no figure holds, falls short all the same.
    let mut caps = signoff();
    caps.g13_lines.push(finding(
        "poly",
        RelaxedKind::RELAXED_END_CAP,
        RelaxedExplanation::RELAXED_EXPLANATION_STATED,
        "tight",
    ));
    let caps = g13_line(&caps, &[], 10, SOURCE, RelaxedKind::RELAXED_END_CAP).expect("a kind");
    assert_eq!((caps.items[0].held, caps.items[0].over), (false, true));
    assert_eq!(contract(&caps), Vec::<String>::new());
    type Change = fn(&mut Line);
    let changes: [(&str, Change); 5] = [
        (
            "its item `clk` carries what accepts it, but nothing accepts it",
            |l| l.items[0].accepted_by.clear(),
        ),
        ("its acceptance doesn't count its items", |l| {
            l.items[0].accepted_by = "outcome".into()
        }),
        (
            "its item `clk` isn't of its line's kinds, or accepted so",
            |l| l.items[0].detail = "no_widening".into(),
        ),
        (
            "its item `clk` isn't of its line's kinds, or accepted so",
            |l| l.items[1].places[0].cell = "inv_1a2b".into(),
        ),
        (
            "its item `clk` is in a cell's own frame, but names an instance",
            |l| l.items[1].places[0].cell = "X1".into(),
        ),
    ];
    for (problem, change) in changes {
        let mut changed = g13.clone();
        change(&mut changed);
        let found = contract(&changed);
        assert!(found.iter().any(|p| p == problem), "{problem}: {found:?}");
    }
    let mut caps_within = caps.clone();
    caps_within.items[0].over = false;
    assert_eq!(
        contract(&caps_within),
        ["its item `clk` isn't of its line's kinds, or accepted so"]
    );

    // The rows: each statement named by its cell.
    let mut rows = signoff();
    for path in ["", "X1"] {
        rows.stated_least_rows.push(StatedLeastRows {
            path: path.into(),
            layers: vec!["poly".into()],
            why: "matched pitch".into(),
            ..Default::default()
        });
    }
    let rows = rows_line(&rows, 10, SOURCE, "poly").expect("a layer");
    assert_eq!(
        rows.result,
        "Accepts allow_min_space (layers=poly, the block's rows, X1's rows): matched pitch"
    );
    let shown: Vec<(&str, &str, &str, bool, &str)> = rows
        .items
        .iter()
        .map(|i| {
            (
                i.item.as_str(),
                i.detail.as_str(),
                i.places[0].cell.as_str(),
                i.over,
                i.accepted_by.as_str(),
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            ("the block", "the block's rows", "", true, "allow_min_space"),
            ("X1", "X1's rows", "X1", true, "allow_min_space"),
        ]
    );
    assert_eq!(contract(&rows), Vec::<String>::new());
    let mut words = rows.clone();
    words.items[1].item = "X1's rows".into();
    let found = contract(&words);
    assert!(
        found.contains(&"its item `X1's rows` isn't of its line's kinds, or accepted so".into()),
        "{found:?}"
    );

    // The gaps: held equal, accepted by nothing; the block's own of no
    // place.
    let mut gaps = signoff();
    gaps.stated_gaps_alike.push(StatedGapsAlike {
        path: String::new(),
        gaps: vec![StatedGap {
            upper: "a".into(),
            lower: "b".into(),
            width: 400,
            ..Default::default()
        }],
        why: "symmetric".into(),
        ..Default::default()
    });
    let gaps = gaps_alike_line(&gaps);
    let gap = &gaps.items[0];
    assert_eq!(
        (
            gap.accepted_by.as_str(),
            gap.accepted.as_str(),
            gap.detail.as_str(),
            gap.places.len()
        ),
        ("", "", "symmetric", 0)
    );
    assert_eq!(contract(&gaps), Vec::<String>::new());
}

/// Gaps of one name in two cells (review of C1's fixes, finding 1): the
/// block's own stand apart, X1's of the same names are held equal, and a
/// name that begins another's ("xa" of "a"); each gap over where its own
/// cell's statement of its reason stands apart, through the whole gate, as
/// table.py renders them.
#[test]
fn gaps_of_one_name_in_two_cells() {
    let gap = |upper: &str, width: i64| StatedGap {
        upper: upper.into(),
        lower: "b".into(),
        width,
        ..Default::default()
    };
    let mut report = signoff();
    report.stated_gaps_alike = vec![
        StatedGapsAlike {
            why: "images".into(),
            gaps: vec![gap("a", 600), gap("c", 700)],
            ..Default::default()
        },
        StatedGapsAlike {
            path: "X1".into(),
            why: "images".into(),
            gaps: vec![gap("a", 600), gap("c", 600)],
            ..Default::default()
        },
        StatedGapsAlike {
            path: "X2".into(),
            why: "images".into(),
            gaps: vec![gap("xa", 600), gap("xc", 700)],
            ..Default::default()
        },
    ];
    let line = gaps_alike_line(&report);
    assert_eq!(
        line.result,
        "a to b 0.6 um and c to b 0.7 um stand apart: images. X2's xa to b 0.6 um and xc to b \
         0.7 um stand apart: images. X1's a to b and c to b, 0.6 um: images"
    );
    let over: Vec<bool> = line.items.iter().map(|i| i.over).collect();
    assert_eq!(
        over,
        [true, true, true, false, false, false, true, true, true]
    );
    assert_eq!(crate::gate::consistent_line(&line), Vec::<String>::new());
    let flipped = crate::gate::consistent_changed(&line, |l| l.items[4].over = true);
    assert!(
        flipped.iter().any(|p| p.ends_with(
            "its statement `X1` is over where its gaps don't stand apart, or not where they do"
        )),
        "{flipped:?}"
    );
}

/// Every rule of the items' contract that G13's, the rows' and the gaps'
/// lines meet, on inputs of the kinds that refused right lines before (the
/// re-check of C1's fixes): one name in two cells, a name that begins
/// another, empty names and reasons, findings and statements repeated, and
/// widths and counts of zero. Each composed line passes the whole gate.
#[test]
fn the_contract_on_edge_inputs() {
    let holds = |line: &Line, what: &str| {
        assert_eq!(
            crate::gate::consistent_line(line),
            Vec::<String>::new(),
            "{what}: {}",
            line.result
        );
    };
    // G13: nets "a", "ab" and "" in the top cell, another and one again;
    // statements, outcomes, a decline, empty reasons; widths of 0.
    let mut report = signoff();
    for (net, cell, explanation, why, target, drawn) in [
        (
            "a",
            "toy",
            RelaxedExplanation::RELAXED_EXPLANATION_STATED,
            "measured",
            310,
            280,
        ),
        (
            "a",
            "inner",
            RelaxedExplanation::RELAXED_EXPLANATION_STATED,
            "measured",
            310,
            280,
        ),
        (
            "ab",
            "inner",
            RelaxedExplanation::RELAXED_EXPLANATION_OUTCOME,
            "kept",
            310,
            280,
        ),
        (
            "",
            "",
            RelaxedExplanation::RELAXED_EXPLANATION_OUTCOME,
            "",
            0,
            0,
        ),
        (
            "a",
            "toy",
            RelaxedExplanation::RELAXED_EXPLANATION_STATED,
            "measured",
            310,
            280,
        ),
        (
            "b",
            "toy",
            RelaxedExplanation::RELAXED_EXPLANATION_UNEXPLAINED,
            "",
            310,
            0,
        ),
        (
            "b",
            "toy",
            RelaxedExplanation::RELAXED_EXPLANATION_STATED,
            "",
            0,
            0,
        ),
    ] {
        report.g13_lines.push(G13LineFinding {
            net: net.into(),
            cell: cell.into(),
            target_width_nm: target,
            drawn_width_nm: drawn,
            ..finding("m1", RelaxedKind::RELAXED_WIDTH, explanation, why)
        });
    }
    for decline in [
        Vec::new(),
        vec![("G13".to_string(), Vec::new(), String::new())],
    ] {
        let line =
            g13_line(&report, &decline, 10, SOURCE, RelaxedKind::RELAXED_WIDTH).expect("a kind");
        holds(&line, "g13");
    }
    // Rows: the block's own, "X1" and "X1/X3", one again, of empty reasons.
    let mut rows = signoff();
    for (path, why) in [
        ("", ""),
        ("X1", "pitch"),
        ("X1/X3", "pitch"),
        ("X1", "pitch"),
        ("", "pitch"),
    ] {
        rows.stated_least_rows.push(StatedLeastRows {
            path: path.into(),
            layers: vec!["poly".into()],
            why: why.into(),
            ..Default::default()
        });
    }
    holds(
        &rows_line(&rows, 10, SOURCE, "poly").expect("a layer"),
        "rows",
    );
    // Gaps: names of one another's beginning in the block's own and X1's,
    // a statement again, one of no gaps, a width of 0, empty reasons.
    let mut gaps = signoff();
    let statement = |path: &str, why: &str, gaps: Vec<StatedGap>| StatedGapsAlike {
        path: path.into(),
        why: why.into(),
        gaps,
        ..Default::default()
    };
    gaps.stated_gaps_alike = vec![
        statement("", "", vec![gap("a", "b", 600), gap("ab", "b", 700)]),
        statement("X1", "", vec![gap("a", "b", 600), gap("ab", "b", 600)]),
        statement("X1", "", vec![gap("a", "b", 600), gap("ab", "b", 700)]),
        statement("X1", "other", vec![gap("a", "b", 0)]),
        statement("", "", Vec::new()),
        statement("", "", vec![gap("a", "b", 600), gap("ab", "b", 700)]),
    ];
    holds(&gaps_alike_line(&gaps), "gaps");
}

/// Names and reasons hostile on purpose, which a sentence's own words
/// could be read as (the third re-check of C1): rows' names with " and ",
/// ", ", "; ", ": ", " to ", "'s " and "`" in them, names that are another
/// cell's path and its prefix ("X11's a" beside X11's statement), the
/// composer's own words ("stand apart", "accepts", "unchecked"), and an
/// empty name; reasons of the same; in either order. Each composed line of
/// G13's, the rows' and the gaps' passes the whole gate, as table.py
/// renders them.
#[test]
fn the_contract_on_hostile_names() {
    use crate::gate::HOSTILE;
    let holds = |line: &Line, what: &str| {
        assert_eq!(
            crate::gate::consistent_line(line),
            Vec::<String>::new(),
            "{what}: {}",
            line.result
        );
    };
    for name in HOSTILE {
        for why in HOSTILE {
            let statement = |path: &str, gaps: Vec<StatedGap>| StatedGapsAlike {
                path: path.into(),
                why: why.into(),
                gaps,
                ..Default::default()
            };
            let mut report = signoff();
            let statements = vec![
                statement("", vec![gap(name, "b", 600), gap("c", "d", 700)]),
                statement("X11", vec![gap("a", "b", 600), gap(name, "d", 600)]),
                statement(name, vec![gap(name, name, 600), gap(name, name, 700)]),
            ];
            for order in [statements.clone(), statements.into_iter().rev().collect()] {
                report.stated_gaps_alike = order;
                holds(&gaps_alike_line(&report), &format!("gaps {name:?} {why:?}"));
            }
            report.stated_least_rows = vec![StatedLeastRows {
                path: name.into(),
                layers: vec!["poly".into()],
                why: why.into(),
                ..Default::default()
            }];
            holds(
                &rows_line(&report, 10, SOURCE, "poly").expect("a layer"),
                "rows",
            );
            report.g13_lines = vec![
                G13LineFinding {
                    net: name.into(),
                    cell: name.into(),
                    scope: name.into(),
                    target_width_nm: 310,
                    drawn_width_nm: 280,
                    ..finding(
                        "m1",
                        RelaxedKind::RELAXED_WIDTH,
                        RelaxedExplanation::RELAXED_EXPLANATION_OUTCOME,
                        why,
                    )
                },
                G13LineFinding {
                    net: name.into(),
                    target_width_nm: 310,
                    drawn_width_nm: 280,
                    ..finding(
                        "m1",
                        RelaxedKind::RELAXED_WIDTH,
                        RelaxedExplanation::RELAXED_EXPLANATION_STATED,
                        why,
                    )
                },
            ];
            for decline in [
                Vec::new(),
                vec![("G13".to_string(), Vec::new(), why.to_string())],
            ] {
                holds(
                    &g13_line(&report, &decline, 10, SOURCE, RelaxedKind::RELAXED_WIDTH)
                        .expect("a kind"),
                    "g13",
                );
            }
        }
    }
}

/// Gaps wider than a double holds exactly are made again of their items'
/// exact widths (`Item.whole`, the re-check of C1's third round): 2^53 and
/// 2^53 + 1, which are one double, stand apart, as table.py says of the
/// report's int64s; and so of their negatives, of 2^53 - 1, of i64's least
/// and most, and of two widths that one double holds. Each composed line
/// passes the whole gate, and one whose exact width is lost or changed is
/// refused.
#[test]
fn the_gaps_of_every_int64_width() {
    const BIG: i64 = 1 << 53;
    // Each pair with table.py's words of it (scratch probe of the re-check).
    let apart =
        |a: &str, b: &str| format!("X1's a to b {a} um and c to d {b} um stand apart: same");
    let pairs: [([i64; 2], String); 9] = [
        ([BIG, BIG + 1], apart("9.0072e+12", "9.0072e+12")),
        ([-BIG, -BIG - 1], apart("-9.0072e+12", "-9.0072e+12")),
        ([BIG - 1, BIG], apart("9.0072e+12", "9.0072e+12")),
        (
            [BIG + 1, BIG + 1],
            "X1's a to b and c to d, 9.0072e+12 um: same".into(),
        ),
        ([i64::MIN, i64::MAX], apart("-9.22337e+15", "9.22337e+15")),
        (
            [i64::MAX, i64::MAX - 1],
            apart("9.22337e+15", "9.22337e+15"),
        ),
        (
            [i64::MIN, i64::MIN + 1],
            apart("-9.22337e+15", "-9.22337e+15"),
        ),
        ([BIG + 2, BIG + 3], apart("9.0072e+12", "9.0072e+12")),
        ([600, 600], "X1's a to b and c to d, 0.6 um: same".into()),
    ];
    for (widths, words) in pairs {
        let mut report = signoff();
        report.stated_gaps_alike = vec![StatedGapsAlike {
            path: "X1".into(),
            why: "same".into(),
            gaps: vec![gap("a", "b", widths[0]), gap("c", "d", widths[1])],
            ..Default::default()
        }];
        let line = gaps_alike_line(&report);
        assert_eq!(line.result, words, "{widths:?}");
        let apart = widths[0] != widths[1];
        assert_eq!(
            line.rating.as_known(),
            Some(if apart { Rating::NOT_OK } else { Rating::OK }),
            "{widths:?}: {}",
            line.result
        );
        assert_eq!(
            line.items
                .iter()
                .filter_map(|i| i.whole)
                .collect::<Vec<_>>(),
            widths,
            "{widths:?}"
        );
        assert_eq!(
            crate::gate::consistent_line(&line),
            Vec::<String>::new(),
            "{widths:?}: {}",
            line.result
        );
        let lost = crate::gate::consistent_changed(&line, |l| l.items[1].whole = None);
        assert!(
            lost.iter()
                .any(|p| p.ends_with("its gap `a to b` isn't of a whole width")),
            "{widths:?}: {lost:?}"
        );
        // The other gap's width, which its double may hold too: the words
        // made again are of equal gaps, or stand apart where they didn't.
        let other = widths[1];
        let moved = crate::gate::consistent_changed(&line, move |l| {
            l.items[1].whole = Some(other);
            l.items[1].value = other as f64;
        });
        if apart {
            assert!(
                moved
                    .iter()
                    .any(|p| p.ends_with("its words and rating aren't its items' statements'")),
                "{widths:?}: {moved:?}"
            );
        }
    }
    // A whole value of an item that isn't a gap.
    let mut report = signoff();
    report.stated_gaps_alike = vec![StatedGapsAlike {
        path: "X1".into(),
        why: "same".into(),
        gaps: vec![gap("a", "b", 600)],
        ..Default::default()
    }];
    let line = gaps_alike_line(&report);
    let found = crate::gate::consistent_changed(&line, |l| l.items[0].whole = Some(600));
    assert!(
        found
            .iter()
            .any(|p| p.ends_with("its item `X1` is whole, but no gap")),
        "{found:?}"
    );
}

#[test]
fn g13_inheritance_two_level_and_mixed_kinds_pass_gate() {
    use drc_report_rust_proto::ledare::{DirectPlacement, DrcReport};
    use exceptions_rust_proto::ledare::EffectiveInputs;
    use guidelines::{GuidelineChildBaseline, GuidelineInheritanceInputs};
    use placement_transform_rust_proto::ledare::PlacementTransform;
    use report_rust_proto::ledare::TestedChild;
    use signoff_table_rust_proto::ledare::signoff::table::sentence::Of as Says;

    let block = Block {
        label: "//blocks/parent:parent".into(),
        ..Block::default()
    };
    let inputs = EffectiveInputs::default();
    let child_width = G13LineFinding {
        cell: "child_c".into(),
        net: "local_clk".into(),
        layer: "m1".into(),
        line: Some(Rect {
            x0: 10,
            y0: 20,
            x1: 240,
            y1: 520,
            ..Default::default()
        })
        .into(),
        target_width_nm: 300,
        drawn_width_nm: 230,
        kind: RelaxedKind::RELAXED_WIDTH.into(),
        scope: "sub".into(),
        ..Default::default()
    };
    let child_space = G13LineFinding {
        cell: "child_c".into(),
        net: "local_a".into(),
        layer: "m2".into(),
        kind: RelaxedKind::RELAXED_SPACE.into(),
        ..Default::default()
    };
    let child_so = SignoffReport {
        pdk: "gf180mcuD".into(),
        cell: "child_c".into(),
        g13_lines: vec![child_width.clone(), child_space.clone()],
        ..Default::default()
    };
    let parent_so = SignoffReport {
        pdk: "gf180mcuD".into(),
        cell: "parent_c".into(),
        tested_children: vec![TestedChild {
            instance: "XC".into(),
            field: "c1".into(),
            target: "//blocks/child:child".into(),
            ..Default::default()
        }],
        g13_lines: vec![
            child_width,
            child_space,
            G13LineFinding {
                cell: "parent_c".into(),
                net: "top_net".into(),
                layer: "m1".into(),
                target_width_nm: 300,
                drawn_width_nm: 230,
                explanation: RelaxedExplanation::RELAXED_EXPLANATION_STATED.into(),
                why: "own width".into(),
                kind: RelaxedKind::RELAXED_WIDTH.into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let parent_drc = DrcReport {
        pdk: "gf180mcuD".into(),
        cell: "parent_c".into(),
        placements: vec![DirectPlacement {
            instance: "XC".into(),
            cell: "child_c".into(),
            transform: Some(PlacementTransform {
                x: 1000,
                y: 2000,
                rotation: 0,
                mirror: false,
                ..Default::default()
            })
            .into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let inh = GuidelineInheritanceInputs {
        self_inputs: Some(&inputs),
        children: vec![GuidelineChildBaseline {
            field: "c1",
            target: "//blocks/child:child",
            inputs: &inputs,
            drc: None,
            signoff: Some(&child_so),
        }],
    };

    let width_line = g13_line_with_inheritance(
        &parent_so,
        Some(&parent_drc),
        &[],
        10,
        SOURCE,
        RelaxedKind::RELAXED_WIDTH,
        &block,
        &inh,
    )
    .expect("width line");
    assert_eq!(
        crate::gate::consistent_line(&width_line),
        Vec::<String>::new()
    );
    assert_eq!(width_line.items.len(), 2);
    assert_eq!(width_line.items[0].accepted_by, "inherited");
    assert!(
        width_line.items[0].places[0].nets.is_empty(),
        "inherited G13 place must omit child-local nets"
    );
    assert_eq!(width_line.items[0].places[0].cell, "XC");
    assert_eq!(
        width_line.items[0].places[0]
            .box_nm
            .as_option()
            .map(|b| (b.x0, b.y0, b.x1, b.y1)),
        Some((1010, 2020, 1240, 2520))
    );
    assert_eq!(width_line.items[1].accepted_by, "no_widening");

    // Space line counts ONLY its 1 inherited space finding (not the width finding).
    let space_line = g13_line_with_inheritance(
        &parent_so,
        Some(&parent_drc),
        &[],
        10,
        SOURCE,
        RelaxedKind::RELAXED_SPACE,
        &block,
        &inh,
    )
    .expect("space line");
    assert_eq!(
        crate::gate::consistent_line(&space_line),
        Vec::<String>::new()
    );
    assert!(space_line.sentences.iter().any(|s| matches!(
        &s.of,
        Some(Says::Inherited(inh)) if inh.count == 1 && inh.instances == ["XC"]
    )));

    // Nested middle-child G13 (`line.cell = "leaf_c"` inside verified `XM`
    // placing `mid_c` with `subtree_cells = ["leaf_c", "mid_c"]`) inherits with
    // `box_nm` unset (never emitting a bogus transform) and passes the gate.
    let nested_g13 = G13LineFinding {
        cell: "leaf_c".into(),
        net: "leaf_n".into(),
        layer: "m1".into(),
        line: Some(Rect {
            x0: 10,
            y0: 20,
            x1: 240,
            y1: 520,
            ..Default::default()
        })
        .into(),
        target_width_nm: 300,
        drawn_width_nm: 230,
        kind: RelaxedKind::RELAXED_WIDTH.into(),
        ..Default::default()
    };
    let mid_so = SignoffReport {
        pdk: "gf180mcuD".into(),
        cell: "mid_c".into(),
        g13_lines: vec![nested_g13.clone()],
        ..Default::default()
    };
    let top_so = SignoffReport {
        pdk: "gf180mcuD".into(),
        cell: "top_c".into(),
        tested_children: vec![TestedChild {
            instance: "XM".into(),
            field: "m1".into(),
            target: "//blocks/mid:mid".into(),
            ..Default::default()
        }],
        g13_lines: vec![nested_g13],
        ..Default::default()
    };
    let top_drc = DrcReport {
        pdk: "gf180mcuD".into(),
        cell: "top_c".into(),
        placements: vec![DirectPlacement {
            instance: "XM".into(),
            cell: "mid_c".into(),
            transform: Some(PlacementTransform {
                x: 4000,
                y: 5000,
                rotation: 90,
                mirror: false,
                ..Default::default()
            })
            .into(),
            subtree_cells: vec!["leaf_c".into(), "mid_c".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mid_inh = GuidelineInheritanceInputs {
        self_inputs: Some(&inputs),
        children: vec![GuidelineChildBaseline {
            field: "m1",
            target: "//blocks/mid:mid",
            inputs: &inputs,
            drc: None,
            signoff: Some(&mid_so),
        }],
    };
    let nested_line = g13_line_with_inheritance(
        &top_so,
        Some(&top_drc),
        &[],
        10,
        SOURCE,
        RelaxedKind::RELAXED_WIDTH,
        &block,
        &mid_inh,
    )
    .expect("nested line");
    assert_eq!(
        crate::gate::consistent_line(&nested_line),
        Vec::<String>::new(),
        "result={}",
        nested_line.result
    );
    assert_eq!(nested_line.items.len(), 1);
    assert_eq!(nested_line.items[0].accepted_by, "inherited");
    assert_eq!(nested_line.items[0].places[0].cell, "XM");
    assert_eq!(nested_line.items[0].places[0].child, "//blocks/mid:mid");
    assert!(nested_line.items[0].places[0].box_nm.as_option().is_none());
}

#[test]
fn every_relaxed_spec_statement_is_accepted_by_the_table() {
    for spec in &guidelines::RELAXED_SPECS {
        assert!(
            crate::accepts::ACCEPTED_BY.contains(&spec.statement),
            "RelaxedSpec {:?} statement {:?} missing from accepts::ACCEPTED_BY",
            spec.kind,
            spec.statement
        );
    }
    for spec in &guidelines::ROWS_SPECS {
        assert!(
            crate::accepts::ACCEPTED_BY.contains(&spec.statement),
            "RowsSpec {:?} statement {:?} missing from accepts::ACCEPTED_BY",
            spec.kind,
            spec.statement
        );
    }
    assert!(crate::accepts::ACCEPTED_BY.contains(&OUTCOME));
}

#[test]
fn gate_rejects_unknown_rows_table_key() {
    let report = SignoffReport {
        cell: "toy".into(),
        pdk: "gf180mcuD".into(),
        stated_least_rows: vec![StatedLeastRows {
            path: String::new(),
            layers: vec!["poly".into()],
            why: "tight rows".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut line = rows_line(&report, 10, SOURCE, "poly").expect("poly rows line");
    assert_eq!(crate::gate::consistent_line(&line), Vec::<String>::new());
    line.key = "rows_m1".into();
    assert!(
        !crate::gate::consistent_line(&line).is_empty(),
        "gate must reject unregistered rows key `rows_m1`"
    );
}

#[test]
fn judge_table_and_gate_agree_across_all_relaxed_kinds_and_explanations() {
    use buffa::{EnumValue, Enumeration};
    use guidelines::{Package, is_unexplained_g13, problems};

    let drc = DrcReport {
        pdk: "gf180mcuD".into(),
        cell: "toy".into(),
        ..Default::default()
    };
    let explanations: Vec<EnumValue<RelaxedExplanation>> = RelaxedExplanation::values()
        .iter()
        .copied()
        .map(EnumValue::Known)
        .chain(std::iter::once(EnumValue::Unknown(99)))
        .collect();
    let kinds: Vec<EnumValue<RelaxedKind>> = RelaxedKind::values()
        .iter()
        .copied()
        .map(EnumValue::Known)
        .chain(std::iter::once(EnumValue::Unknown(99)))
        .collect();

    for kind in kinds {
        let Some(spec) = guidelines::relaxed_spec_of(kind) else {
            // Unspecified and unrecognized wire `RelaxedKind` always fail closed in the judge
            // (with or without a `G13` decline); non-inheritance under real verified child
            // baselines is covered in `guidelines/inheritance_tests.rs`.
            let report = SignoffReport {
                pdk: "gf180mcuD".into(),
                cell: "toy".into(),
                g13_lines: vec![G13LineFinding {
                    cell: "toy".into(),
                    net: "clk".into(),
                    layer: "m1".into(),
                    kind,
                    explanation: RelaxedExplanation::RELAXED_EXPLANATION_STATED.into(),
                    why: "ignored".into(),
                    ..Default::default()
                }],
                ..Default::default()
            };
            for judge_declines in [vec![], vec![("G13", vec![])]] {
                let errs = problems(&drc, &judge_declines, Package::default(), Some(&report))
                    .expect("problems");
                assert!(
                    errs.iter()
                        .any(|e| e.contains("unspecified or unrecognized kind")),
                    "{kind:?} declines={judge_declines:?}: {errs:?}"
                );
            }
            continue;
        };

        for &explanation in &explanations {
            for why in ["", "kept tight"] {
                let finding = G13LineFinding {
                    cell: "toy".into(),
                    net: "clk".into(),
                    layer: "m1".into(),
                    line: Some(Rect {
                        x0: 0,
                        y0: 0,
                        x1: 230,
                        y1: 500,
                        ..Default::default()
                    })
                    .into(),
                    target_width_nm: 300,
                    drawn_width_nm: 230,
                    kind,
                    explanation,
                    why: why.into(),
                    ..Default::default()
                };
                let report = SignoffReport {
                    pdk: "gf180mcuD".into(),
                    cell: "toy".into(),
                    g13_lines: vec![finding.clone()],
                    ..Default::default()
                };
                let explained_kind = match explanation.as_known() {
                    Some(RelaxedExplanation::RELAXED_EXPLANATION_STATED) if !why.is_empty() => {
                        Some(spec.statement)
                    }
                    Some(RelaxedExplanation::RELAXED_EXPLANATION_OUTCOME) if !why.is_empty() => {
                        Some(OUTCOME)
                    }
                    _ => None,
                };
                assert_eq!(
                    is_unexplained_g13(&finding),
                    explained_kind.is_none(),
                    "{:?} {explanation:?} {why:?}",
                    spec.kind
                );
                let out_key = spec.output_key("m1");
                for declined in [false, true] {
                    let table_declines: Vec<Decline> = if declined {
                        vec![("G13".into(), vec![(out_key.clone(), 1)], "waived".into())]
                    } else {
                        Vec::new()
                    };
                    let judge_declines: Vec<(&str, Vec<(&str, i64)>)> = if declined {
                        vec![("G13", vec![(out_key.as_str(), 1)])]
                    } else {
                        Vec::new()
                    };
                    let judge_problems =
                        problems(&drc, &judge_declines, Package::default(), Some(&report))
                            .expect("problems");
                    let expect_judge_ok = match (explained_kind.is_some(), declined) {
                        (true, false) | (false, true) => true,
                        // Explained + G13 decline fails because the decline has no unexplained findings.
                        (true, true) | (false, false) => false,
                    };
                    assert_eq!(
                        judge_problems.is_empty(),
                        expect_judge_ok,
                        "judge mismatch for {:?} {explanation:?} why={why:?} declined={declined}: {judge_problems:?}",
                        spec.kind
                    );

                    let line = g13_line(&report, &table_declines, 10, SOURCE, spec.kind)
                        .expect("g13_line");
                    assert_eq!(line.key, spec.table_key);
                    assert_eq!(
                        crate::gate::consistent_line(&line),
                        Vec::<String>::new(),
                        "{:?} {explanation:?} why={why:?} declined={declined}: {}",
                        spec.kind,
                        line.result
                    );
                    assert_eq!(line.items.len(), 1);
                    let want_by = match (explained_kind, declined) {
                        (Some(by), _) => by,
                        (None, true) => "guideline_decline",
                        (None, false) => "",
                    };
                    assert_eq!(
                        line.items[0].accepted_by, want_by,
                        "{:?} {explanation:?} why={why:?} declined={declined}",
                        spec.kind
                    );
                }
            }
        }
    }
}
