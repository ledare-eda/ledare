// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;

use super::*;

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
