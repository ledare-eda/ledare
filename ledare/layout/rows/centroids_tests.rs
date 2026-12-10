// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;

use super::*;
use crate::AlignLink;

/// Of each row, its devices' places.
fn places(rows: &[&[(&str, i64)]]) -> Vec<BTreeMap<String, i64>> {
    rows.iter()
        .map(|row| row.iter().map(|(d, n)| (d.to_string(), *n)).collect())
        .collect()
}

#[test]
fn a_derived_gap_between_unequal_shares_of_a_group_moves_its_centroids() {
    // MA twice above, MB once below: the gap between them moves MA's half
    // of its places against MB's whole, unless it is pinned.
    let names = ["a", "b"];
    let frames = ["", ""];
    let places = places(&[&[("MA", 1), ("MB", 1)], &[("MA", 1)]]);
    let members = vec!["MA".to_string(), "MB".to_string()];
    let groups: [&[String]; 1] = [&members];
    for (free, refused) in [(true, true), (false, false)] {
        let placement = Placement {
            names: &names,
            row_frames: &frames,
            places: &places,
            adjacent: &[(0, 1)],
            free: &[free],
            frame_names: &[],
            frames_free: &[],
            align: None,
            together: &[vec![0]],
        };
        let found = uncentred(&placement, &groups);
        assert_eq!(
            found,
            if refused {
                vec![Uncentred::Rows {
                    members: "MA/MB".into(),
                    top: 0,
                    bottom: 1,
                    gaps: vec![0],
                }]
            } else {
                Vec::new()
            },
            "free {free}"
        );
    }
}

#[test]
fn a_derived_gap_between_frames_with_unequal_shares_moves_its_centroids() {
    // MA in the left frame, MB in both: the gap between the frames,
    // derived, moves half of MB alone; in equal shares on both sides,
    // nothing.
    let names = ["a", "b"];
    let frames = ["left", "right"];
    let members = vec!["MA".to_string(), "MB".to_string()];
    let groups: [&[String]; 1] = [&members];
    for (rows, refused) in [
        (places(&[&[("MA", 1), ("MB", 1)], &[("MB", 1)]]), true),
        (
            places(&[&[("MA", 1), ("MB", 1)], &[("MA", 1), ("MB", 1)]]),
            false,
        ),
    ] {
        let placement = Placement {
            names: &names,
            row_frames: &frames,
            places: &rows,
            adjacent: &[],
            free: &[],
            frame_names: &["left", "right"],
            frames_free: &[true],
            align: Some(&Align::Top),
            together: &[],
        };
        let found = uncentred(&placement, &groups);
        assert_eq!(
            found,
            if refused {
                vec![Uncentred::Frames {
                    members: "MA/MB".into(),
                    first: 0,
                    frame: 0,
                    movers: vec![Mover::Frames(0)],
                    derived: true,
                }]
            } else {
                Vec::new()
            }
        );
    }
}

#[test]
fn a_subcell_that_holds_some_of_a_group_and_not_all_pins_its_gaps() {
    // MA and MB, two fingers each, and R1, of no count; a subcell that holds
    // MA alone.
    let wholes: BTreeMap<String, i64> = [("MA", 2), ("MB", 2)]
        .into_iter()
        .map(|(d, n)| (d.to_string(), n))
        .collect();
    let pair = vec!["MA".to_string(), "MB".to_string()];
    let with_resistor = vec!["MA".to_string(), "R1".to_string()];
    let groups: [&[String]; 2] = [&pair, &with_resistor];
    let holds_ma = |m: &str, whole: i64| if m == "MA" { whole } else { 0 };
    // A free gap of two: the pair, its second gap, and no group of a
    // resistor.
    assert_eq!(
        partial(&groups, &wholes, &holds_ma, &[false, true], 1),
        [Partial {
            group: 0,
            held: 2,
            total: 4,
            gaps: vec![1],
            frames: false,
        }]
    );
    // Frames side by side, every gap pinned: refused for its frames.
    assert_eq!(
        partial(&groups, &wholes, &holds_ma, &[false], 2),
        [Partial {
            group: 0,
            held: 2,
            total: 4,
            gaps: Vec::new(),
            frames: true,
        }]
    );
    // Every gap pinned in one frame, or the group whole, or none of it:
    // nothing.
    assert!(partial(&groups, &wholes, &holds_ma, &[false, false], 1).is_empty());
    assert!(partial(&groups, &wholes, &|_, whole| whole, &[true], 1).is_empty());
    assert!(partial(&groups, &wholes, &|_, _| 0, &[true], 1).is_empty());
}

#[test]
fn align_links_propagates_gap_motion_through_the_frame_tree() {
    // Three frames: f0 (b0), f1 (top1 over bot1), f2 (a2).
    // Link tree: f1.bot1 -> f0.b0, f2.a2 -> f1.top1.
    // Widening the free gap in f1 (top1 to bot1) moves top1 AND f2 together
    // against bot1 and f0.
    let names = ["b0", "top1", "bot1", "a2"];
    let row_frames = ["f0", "f1", "f1", "f2"];
    let align = Align::Links(vec![
        AlignLink {
            frame: 1,
            reference: 0,
            row: "bot1".into(),
            ref_row: "b0".into(),
        },
        AlignLink {
            frame: 2,
            reference: 1,
            row: "a2".into(),
            ref_row: "top1".into(),
        },
    ]);
    let members = vec!["MA".to_string(), "MB".to_string()];
    let groups: [&[String]; 1] = [&members];
    // MA in f0, MB in f0 and f2: widening f1's gap moves MB's half in f2
    // (with f1's top1) relative to MA (in f0).
    let skewed = places(&[&[("MA", 1), ("MB", 1)], &[], &[], &[("MB", 1)]]);
    let placement = Placement {
        names: &names,
        row_frames: &row_frames,
        places: &skewed,
        adjacent: &[(1, 2)],
        free: &[true],
        frame_names: &["f0", "f1", "f2"],
        frames_free: &[false, false],
        align: Some(&align),
        together: &[vec![0]],
    };
    assert_eq!(
        uncentred(&placement, &groups),
        vec![Uncentred::Rows {
            members: "MA/MB".into(),
            top: 0,
            bottom: 3,
            gaps: vec![0],
        }]
    );
    // Vertically balanced across the cut (and horizontally balanced per frame so
    // only vertical motion is tested): MA has 1 in f0, 1 in f1.top1, 1 in f1.bot1,
    // 1 in f2 (average dy = 2/4 = 1/2); MB has 1 in f0, 1 in f1.top1, 1 in f1.bot1,
    // 1 in f2 -> wait, give MB 1 in f0, 2 in f1.bot1? No, test unequal horizontally
    // balanced vertically: MA = [f0:1, top1:2, bot1:0, f2:1] (dy_avg = 3/4) vs
    // MB = [f0:1, top1:0, bot1:2, f2:1] (dy_avg = 1/4) -> refused; and balanced:
    // MA = [f0:1, top1:1, bot1:1, f2:1] (dy_avg = 2/4), MB = [f0:1, top1:1, bot1:1, f2:1] -> ok.
    // Even better, check that `balanced` (MA in f1.top1/bot1, MB in f0/f2) produces
    // NO `Uncentred::Rows` (only `Uncentred::Frames` from the horizontal asymmetry).
    let balanced = places(&[&[("MB", 1)], &[("MA", 1)], &[("MA", 1)], &[("MB", 1)]]);
    let placement_balanced = Placement {
        places: &balanced,
        ..placement
    };
    assert!(
        uncentred(&placement_balanced, &groups)
            .iter()
            .all(|u| !matches!(u, Uncentred::Rows { .. })),
        "vertical centroids stay aligned when f2 moves with f1.top1"
    );
}

#[test]
fn equal_gaps_straddling_a_middle_aligned_row_keep_symmetric_centroids_level() {
    // Frame 0 has top (MA), axis (MB), bottom (MA), aligned at `axis` with frame 1.
    // Both MA and MB also place equal counts in frame 1 so frame gaps are balanced
    // horizontally; widening both gaps of frame 0 equally expands top (+1) and
    // bottom (-1) about `axis`, keeping MA's and MB's centroids aligned.
    let names = ["top", "axis", "bot", "side"];
    let row_frames = ["f0", "f0", "f0", "f1"];
    let rows_places = places(&[
        &[("MA", 1)],
        &[("MB", 2)],
        &[("MA", 1)],
        &[("MA", 2), ("MB", 2)],
    ]);
    let align = Align::Named(vec!["axis".into(), "side".into()]);
    let members = vec!["MA".to_string(), "MB".to_string()];
    let groups: [&[String]; 1] = [&members];
    let placement = Placement {
        names: &names,
        row_frames: &row_frames,
        places: &rows_places,
        adjacent: &[(0, 1), (1, 2)],
        free: &[true, true],
        frame_names: &["f0", "f1"],
        frames_free: &[false],
        align: Some(&align),
        together: &[vec![0, 1]],
    };
    assert!(uncentred(&placement, &groups).is_empty());
}

#[test]
fn members_that_no_gaps_bring_together_are_not_compared() {
    // One frame of three rows, every gap derived.
    let names = ["upper", "middle", "lower"];
    let one = ["", "", ""];
    let pair = vec!["MA".to_string(), "MB".to_string()];
    let three = vec!["MA".to_string(), "MB".to_string(), "MC".to_string()];
    let found = |places: &[BTreeMap<String, i64>], groups: &[&[String]]| {
        uncentred(
            &Placement {
                names: &names,
                row_frames: &one,
                places,
                adjacent: &[(0, 1), (1, 2)],
                free: &[true, true],
                frame_names: &[],
                frames_free: &[],
                align: None,
                together: &[vec![0], vec![1]],
            },
            groups,
        )
    };
    // MA's row above MB's, a row between them: their centroids are a row
    // apart whatever the gaps, so nothing is refused.
    let split = places(&[&[("MA", 2)], &[], &[("MB", 2)]]);
    assert!(found(&split, &[&pair]).is_empty());
    // MA in the upper and the lower row, MB in the middle one: the gaps
    // could bring them together, and move them apart.
    let around = places(&[&[("MA", 1)], &[("MB", 2)], &[("MA", 1)]]);
    assert_eq!(
        found(&around, &[&pair]),
        [Uncentred::Rows {
            members: "MA/MB".into(),
            top: 0,
            bottom: 2,
            gaps: vec![0, 1],
        }]
    );
    // MC in MA's row alone, as MA is: MA and MB aren't compared, nor MC
    // and MB, and MC moves as MA does, so nothing.
    let beside = places(&[&[("MA", 2), ("MC", 1)], &[], &[("MB", 2)]]);
    assert!(found(&beside, &[&three]).is_empty());
    // MC in both of MA's and MB's rows: MA and MB still aren't compared,
    // but each is with MC, whose rows are neither all above nor all below
    // theirs, in other shares.
    let ratioed = places(&[&[("MA", 2), ("MC", 1)], &[], &[("MB", 2), ("MC", 1)]]);
    assert_eq!(
        found(&ratioed, &[&three]),
        [Uncentred::Rows {
            members: "MA/MB/MC".into(),
            top: 0,
            bottom: 2,
            gaps: vec![0, 1],
        }]
    );
}

#[test]
fn members_in_frames_one_left_of_the_other_are_not_compared() {
    // MA in the left frame, MB in the right one, the gap between the frames
    // and the gap in the left frame derived: the frames keep their centroids
    // apart across.
    let names = ["a", "b", "c"];
    let frames = ["left", "left", "right"];
    let members = vec!["MA".to_string(), "MB".to_string()];
    let groups: [&[String]; 1] = [&members];
    let together = [vec![0]];
    let placement = |places| Placement {
        names: &names,
        row_frames: &frames,
        places,
        adjacent: &[(0, 1)],
        free: &[true],
        frame_names: &["left", "right"],
        frames_free: &[true],
        align: Some(&Align::Top),
        together: &together,
    };
    let apart = places(&[&[("MA", 1)], &[("MA", 1)], &[("MB", 2)]]);
    assert!(uncentred(&placement(&apart), &groups).is_empty());
    // MB in a row of the left frame too: compared, and refused for the gap
    // in the left frame.
    let shared = places(&[&[("MA", 2)], &[("MB", 1)], &[("MB", 1)]]);
    assert_eq!(
        uncentred(&placement(&shared), &groups),
        [Uncentred::Rows {
            members: "MA/MB".into(),
            top: 0,
            bottom: 2,
            gaps: vec![0],
        }]
    );
}
