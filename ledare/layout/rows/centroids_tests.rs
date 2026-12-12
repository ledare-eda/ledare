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
            sizes: &BTreeMap::new(),
        };
        let found = uncentred(&placement, &groups);
        assert_eq!(
            found,
            if refused {
                vec![Uncentred::Rows {
                    members: "MA+MB".into(),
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
    // MA in the left frame, MB in the right: the gap between the frames,
    // derived, moves MB alone; in equal shares on both sides, nothing.
    let names = ["a", "b"];
    let frames = ["left", "right"];
    let members = vec!["MA".to_string(), "MB".to_string()];
    let groups: [&[String]; 1] = [&members];
    for (rows, refused) in [
        (places(&[&[("MA", 1)], &[("MB", 1)]]), true),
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
            sizes: &BTreeMap::new(),
        };
        let found = uncentred(&placement, &groups);
        assert_eq!(
            found,
            if refused {
                vec![Uncentred::Frames {
                    members: "MA+MB".into(),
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
    // MA in f0, MB in f2: widening f1's gap moves MB (with f2) relative to MA (in f0).
    let skewed = places(&[&[("MA", 1)], &[], &[], &[("MB", 1)]]);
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
        sizes: &BTreeMap::new(),
    };
    assert_eq!(
        uncentred(&placement, &groups),
        vec![Uncentred::Rows {
            members: "MA+MB".into(),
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
        sizes: &BTreeMap::new(),
    };
    assert!(uncentred(&placement, &groups).is_empty());
}

/// A size of `units` units of one cell, a unit 1 um by 0.5 um.
fn size(units: i64) -> Size {
    Size {
        cell: "nfet".into(),
        width: 1000,
        length: 500,
        units,
    }
}

/// What the guard finds of the group MA+MB in `places`, three rows of one
/// frame with every gap derived, with the devices' `sizes`.
fn of_pair(places: &[BTreeMap<String, i64>], sizes: &[(&str, Size)]) -> Vec<Uncentred> {
    let sizes: BTreeMap<String, Size> = (sizes.iter())
        .map(|(device, size)| (device.to_string(), size.clone()))
        .collect();
    let members = vec!["MA".to_string(), "MB".to_string()];
    uncentred(
        &Placement {
            names: &["upper", "middle", "lower"],
            row_frames: &["", "", ""],
            places,
            adjacent: &[(0, 1), (1, 2)],
            free: &[true, true],
            frame_names: &[],
            frames_free: &[],
            align: None,
            together: &[vec![0], vec![1]],
            sizes: &sizes,
        },
        &[&members],
    )
}

#[test]
fn a_pair_of_one_size_each_in_a_row_of_its_own_is_not_judged() {
    // MA in the upper row, MB in the lower one, of one size: their
    // centroids stand a row apart whatever the gaps, and a gap moves each
    // as far from the group's centroid as the other.
    let split = places(&[&[("MA", 2)], &[], &[("MB", 2)]]);
    let one = [("MA", size(2)), ("MB", size(2))];
    assert!(of_pair(&split, &one).is_empty());
    let refused = vec![Uncentred::Rows {
        members: "MA+MB".into(),
        top: 0,
        bottom: 2,
        gaps: vec![0, 1],
    }];
    // Of two sizes, as many units of other widths or as many of one width
    // as not, a gap that widens parts their second moments: judged.
    let wider = Size {
        width: 2000,
        ..size(2)
    };
    assert_eq!(of_pair(&split, &[("MA", size(2)), ("MB", wider)]), refused);
    assert_eq!(
        of_pair(&split, &[("MA", size(4)), ("MB", size(2))]),
        refused
    );
    // A size that the front end doesn't know: judged.
    assert_eq!(of_pair(&split, &[("MA", size(2))]), refused);
    // MA in two rows over MB in the third, one size: the gap between MA's
    // rows spreads MA's places and not MB's, which parts their second
    // moments, so it is judged.
    let two_rows = places(&[&[("MA", 1)], &[("MA", 1)], &[("MB", 2)]]);
    assert_eq!(
        of_pair(&two_rows, &one),
        [Uncentred::Rows {
            members: "MA+MB".into(),
            top: 0,
            bottom: 2,
            gaps: vec![0, 1],
        }]
    );
}

#[test]
fn a_pair_of_one_size_in_frames_side_by_side_is_not_judged() {
    // MA's row in the left frame, MB's in the right one, the gap between the
    // frames derived: as of the derived gap between frames above, of one
    // size.
    let names = ["a", "b"];
    let frames = ["left", "right"];
    let rows = places(&[&[("MA", 1)], &[("MB", 1)]]);
    let members = vec!["MA".to_string(), "MB".to_string()];
    let sizes: BTreeMap<String, Size> = [("MA", size(2)), ("MB", size(2))]
        .into_iter()
        .map(|(device, size)| (device.to_string(), size))
        .collect();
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
        sizes: &sizes,
    };
    assert!(uncentred(&placement, &[&members]).is_empty());
}

#[test]
fn a_group_of_three_each_in_a_row_of_its_own_is_judged() {
    // MA, MB and MC of one size, each in a row of its own: a gap moves MA
    // and MC unlike MB, about the group's centroid too.
    let names = ["upper", "middle", "lower"];
    let rows = places(&[&[("MA", 1)], &[("MB", 1)], &[("MC", 1)]]);
    let members = vec!["MA".to_string(), "MB".to_string(), "MC".to_string()];
    let sizes: BTreeMap<String, Size> = ["MA", "MB", "MC"]
        .into_iter()
        .map(|device| (device.to_string(), size(1)))
        .collect();
    let placement = Placement {
        names: &names,
        row_frames: &["", "", ""],
        places: &rows,
        adjacent: &[(0, 1), (1, 2)],
        free: &[true, true],
        frame_names: &[],
        frames_free: &[],
        align: None,
        together: &[vec![0], vec![1]],
        sizes: &sizes,
    };
    assert_eq!(
        uncentred(&placement, &[&members]),
        [Uncentred::Rows {
            members: "MA+MB+MC".into(),
            top: 0,
            bottom: 2,
            gaps: vec![0, 1],
        }]
    );
}
