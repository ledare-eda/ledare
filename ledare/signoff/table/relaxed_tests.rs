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

fn finding(layer: &str, kind: &str, statement: &str, why: &str) -> G13LineFinding {
    G13LineFinding {
        cell: "toy".into(),
        net: "clk".into(),
        layer: layer.into(),
        kind: kind.into(),
        statement: statement.into(),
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
        "end_cap",
        "least_end_caps",
        "measured gate load",
    ));
    report.g13_lines.push(G13LineFinding {
        net: "a".into(),
        ..finding(
            "m2",
            "enclosure",
            "outcome",
            "a neighbouring cut's pad wants the same room, and neither takes it",
        )
    });
    let caps = g13_line(&report, &[], 10, SOURCE, "end_cap").expect("a kind");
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
    let cuts = g13_line(&report, &[], 10, SOURCE, "enclosure").expect("a kind");
    assert_eq!(cuts.check, "Relaxed cut enclosure");
    assert!(
        cuts.result
            .contains("1 cut with room left at the least enclosure: a "),
        "{}",
        cuts.result
    );
    let widths = g13_line(&report, &[], 10, SOURCE, "").expect("a kind");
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
        ..finding("m3", "", "least_widths", "measured clock coupling")
    });
    let stated = g13_line(&report, &[], 10, SOURCE, "").expect("a kind");
    assert!(
        stated
            .result
            .contains("Accepts least_widths (1): measured clock coupling")
    );
    assert_eq!(rating(&stated), Some(Rating::NOT_FOLLOWED));
    assert!(stated.by.contains("10 % above the least width"));
    assert!(
        stated
            .by
            .contains("(Ledare's reading of the low end of a range)")
    );
    assert!(
        g13_line(&report, &[], 20, SOURCE, "")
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
    let without_room = g13_line(&sparse, &[], 10, SOURCE, "").expect("a kind");
    assert_eq!(
        (without_room.result.as_str(), rating(&without_room)),
        ("No findings", Some(Rating::OK))
    );
    assert_eq!(
        rating(&g13_line(&SignoffReport::default(), &[], 10, SOURCE, "").expect("a kind")),
        Some(Rating::OK)
    );
    report.g13_lines[0].statement = "outcome".into();
    report.g13_lines[0].why = "its mirror image has no room for the same addition".into();
    let explained = g13_line(&report, &[], 10, SOURCE, "").expect("a kind");
    assert_eq!(
        explained.result,
        "1 line with room left at the least width: its mirror image has no room for the same \
         addition"
    );
    assert_eq!(rating(&explained), Some(Rating::NOT_FOLLOWED));
    report.g13_lines[0].statement = String::new();
    report.g13_lines[0].why = String::new();
    let uncovered = g13_line(&report, &[], 10, SOURCE, "").expect("a kind");
    assert_eq!(uncovered.result, "1 line with room and no recorded outcome");
    assert_eq!(rating(&uncovered), Some(Rating::NOT_FOLLOWED));
    let decline: Decline = (
        "G13".into(),
        vec![("G13_m3".into(), 1)],
        "measured load".into(),
    );
    let declined = g13_line(&report, &[decline], 10, SOURCE, "").expect("a kind");
    assert_eq!(
        declined.result,
        "Accepts guideline_decline (1): measured load"
    );
    assert_eq!(rating(&declined), Some(Rating::NOT_FOLLOWED));
    // Two nets' metal nearer than the relaxed space, which nothing explains.
    report.g13_lines[0].kind = "space".into();
    let space = g13_line(&report, &[], 10, SOURCE, "space").expect("a kind");
    assert_eq!(
        space.result,
        "1 pair nearer than the relaxed space and no recorded outcome"
    );
}

/// A cell's statement that its rows keep a figure at the PDK's least shows
/// Not followed on that figure's line, with the cells whose rows it keeps
/// and its reason; a line with none is OK.
#[test]
fn the_rows_least_spaces_are_visible_with_their_scope() {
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
        "Accepts least_spaces (layers=diff, the block's rows, X1's rows): the picture's \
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
    assert_eq!(apart.items.len(), 6);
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
        ..finding("m3", "", "", "")
    });
    let decline: Decline = ("G13".into(), vec![("G13_m3".into(), 1)], "load".into());
    let line = g13_line(&report, &[decline], 10, SOURCE, "").expect("a kind");
    let item = &line.items[0];
    assert_eq!(
        (
            item.held,
            item.least,
            item.over,
            item.ratio,
            item.accepted.as_str(),
            item.detail.as_str()
        ),
        (true, true, true, 310.0 / 280.0, "load", "guideline_decline")
    );
    // A statement's and an outcome's reasons are theirs; nothing's, none.
    report.g13_lines[0].statement = "least_widths".into();
    report.g13_lines[0].why = "measured".into();
    let stated = g13_line(&report, &[], 10, SOURCE, "").expect("a kind");
    assert_eq!(
        (
            stated.items[0].detail.as_str(),
            stated.items[0].accepted.as_str()
        ),
        ("least_widths", "measured")
    );
    report.g13_lines[0].statement = "least_end_caps".into();
    let other = g13_line(&report, &[], 10, SOURCE, "").expect("a kind");
    assert_eq!(
        (
            other.items[0].detail.as_str(),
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
    for (statement, why) in [
        ("least_widths", "measured"),
        ("outcome", "its mirror image has no room"),
        ("", ""),
        ("least_end_caps", "another kind's"),
        ("outcome", ""),
    ] {
        report.g13_lines.push(G13LineFinding {
            target_width_nm: 310,
            drawn_width_nm: 280,
            ..finding("m3", "", statement, why)
        });
    }
    let decline: Decline = ("G13".into(), vec![("G13_m3".into(), 3)], "load".into());
    let line = g13_line(&report, &[decline], 10, SOURCE, "").expect("a kind");
    let explained: Vec<(&str, &str)> = line
        .items
        .iter()
        .map(|i| (i.detail.as_str(), i.accepted.as_str()))
        .collect();
    assert_eq!(
        explained,
        [
            ("least_widths", "measured"),
            ("outcome", "its mirror image has no room"),
            ("guideline_decline", "load"),
            ("guideline_decline", "load"),
            ("guideline_decline", "load"),
        ]
    );
    assert_eq!(
        line.result,
        "Accepts least_widths (1): measured. 1 line with room left at the least width: its \
         mirror image has no room. Accepts guideline_decline (3): load"
    );
    // Without the decline, nothing explains the three.
    let undeclined = g13_line(&report, &[], 10, SOURCE, "").expect("a kind");
    assert_eq!(
        undeclined.items[2..]
            .iter()
            .map(|i| (i.detail.as_str(), i.accepted.as_str()))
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
        ..finding("m3", "", "", "")
    });
    report.g13_lines.push(G13LineFinding {
        target_width_nm: 0,
        drawn_width_nm: 0,
        net: "a".into(),
        ..finding("m3", "", "", "")
    });
    let line = g13_line(&report, &[], 10, SOURCE, "").expect("a kind");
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
        (false, false, false, 0.0)
    );
    assert_eq!(line.result, "2 lines with room and no recorded outcome");
    let decoded = Line::decode_from_slice(&line.encode_to_vec()).expect("decodes");
    assert_eq!(decoded, line);
}
