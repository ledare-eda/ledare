// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for the construction qualification's structured conflict
//! classifier, infeasible-interval validator, and balanced shard partitioning
//! (`construction_qualification.rs`).

use std::collections::BTreeMap;

use buffa::MessageField;
use expansion_cases::construction_qualification::{
    Config, Cuts, Failed, Family, Marked, Neighbour, Orientation, Pairing, no_construction,
    shard_units, validate_infeasible, whole_unit,
};
use lowering_rust_proto::ledare::lowering::{
    AlternativeConflict, Conflict, ConflictRow, SiteConflict,
};

fn config(family: Family, cuts: Cuts, neighbour: Neighbour) -> Config {
    Config {
        pdk: "gf180mcuD",
        family,
        orientation: Orientation::UpperRight,
        marked: Marked::Neither,
        cuts,
        neighbour,
        pairing: Pairing::Single,
    }
}

fn row(reason: &str, names: &[&str]) -> ConflictRow {
    ConflictRow {
        reason: reason.into(),
        names: names.iter().map(|&n| n.into()).collect(),
        ..Default::default()
    }
}

fn conflict(rows: Vec<ConflictRow>, stopped: &str, sites: Option<SiteConflict>) -> Failed {
    Failed::Conflict {
        conflict: Box::new(Conflict {
            rows,
            stopped: stopped.into(),
            sites: sites.map_or_else(MessageField::none, MessageField::some),
            ..Default::default()
        }),
        text: "the lowering refused: contradictory geometry constraints".into(),
    }
}

fn alt_excluded(name: &str, why: &str) -> AlternativeConflict {
    AlternativeConflict {
        alternative: name.into(),
        excluded: why.into(),
        ..Default::default()
    }
}

fn alt_conflict(name: &str, rows: Vec<ConflictRow>, stopped: &str) -> AlternativeConflict {
    AlternativeConflict {
        alternative: name.into(),
        conflict: MessageField::some(Conflict {
            rows,
            stopped: stopped.into(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn non_conflict_and_stopped_refusals_are_never_accepted() {
    let conflicting = config(Family::OnTrack, Cuts::Conflicting, Neighbour::Clear);
    let crossing = config(Family::OnTrack, Cuts::Free, Neighbour::Crossing);
    let cramped = config(Family::OnTrack, Cuts::TwoX, Neighbour::Cramped);

    let other =
        Failed::Other("the lowering refused: contradictory geometry constraints: h.h/".into());
    for cfg in [conflicting, crossing, cramped] {
        assert!(!no_construction(&cfg, true, &other));
        assert!(!no_construction(&cfg, false, &other));
    }

    // Stopped outer conflict is rejected even when every row names h.h/.
    let stopped_outer = conflict(
        vec![row(
            "h.h/escape and g.joins.two_vias.vl: no order",
            &["g.joins"],
        )],
        "narrowing hit its work limit",
        Some(SiteConflict {
            site: "g.joins".into(),
            sites: vec!["g.joins".into()],
            alternatives: vec![alt_conflict(
                "two_vias",
                vec![row("h.h/escape and g.joins.two_vias.vl", &["g.joins"])],
                "",
            )],
            ..Default::default()
        }),
    );
    assert!(!no_construction(&crossing, true, &stopped_outer));

    // Stopped inner per-alternative conflict is rejected even when the outer
    // conflict completed cleanly.
    let stopped_inner = conflict(
        vec![row("h.h/escape and g.joins.two_vias.vl", &["g.joins"])],
        "",
        Some(SiteConflict {
            site: "g.joins".into(),
            sites: vec!["g.joins".into()],
            alternatives: vec![
                alt_excluded("aligned", "contradictory constraints"),
                alt_conflict(
                    "two_vias",
                    vec![row("h.h/escape and g.joins.two_vias.vl", &["g.joins"])],
                    "narrowing hit its work limit",
                ),
            ],
            ..Default::default()
        }),
    );
    assert!(!no_construction(&crossing, true, &stopped_inner));

    // Diagnostic fallback with empty site/alternatives is rejected.
    let undiagnosed = conflict(
        vec![row("h.h/escape and g.joins.two_vias.vl", &["g.joins"])],
        "",
        Some(SiteConflict {
            site: String::new(),
            sites: vec!["g.joins".into()],
            alternatives: Vec::new(),
            ..Default::default()
        }),
    );
    assert!(!no_construction(&crossing, true, &undiagnosed));
}

#[test]
fn conflicting_cuts_requires_clean_two_vias_conflict_inside_envelope() {
    let cfg = config(Family::OnTrack, Cuts::Conflicting, Neighbour::Clear);
    let clean = conflict(
        vec![row(
            "g.joins.two_vias.vl and g.joins.two_vias.vu: no order keeps them apart",
            &["g.joins"],
        )],
        "",
        Some(SiteConflict {
            site: "g.joins".into(),
            sites: vec!["g.joins".into()],
            alternatives: vec![alt_conflict(
                "two_vias",
                vec![row(
                    "g.joins.two_vias.vl and g.joins.two_vias.vu: no order keeps them apart",
                    &["g.joins"],
                )],
                "",
            )],
            ..Default::default()
        }),
    );
    assert!(no_construction(&cfg, true, &clean));
    // Past the envelope two vias must draw.
    assert!(!no_construction(&cfg, false, &clean));

    // Unrelated conflict not referencing g.joins.two_vias. is rejected.
    let unrelated = conflict(
        vec![row("unrelated rail bound", &["top"])],
        "",
        Some(SiteConflict {
            site: "g.joins".into(),
            sites: vec!["g.joins".into()],
            alternatives: vec![alt_conflict(
                "two_vias",
                vec![row("unrelated rail bound", &["top"])],
                "",
            )],
            ..Default::default()
        }),
    );
    assert!(!no_construction(&cfg, true, &unrelated));
}

#[test]
fn neighbour_classifier_checks_every_alternative_and_rejects_clear_or_direct() {
    let crossing = config(Family::OnTrack, Cuts::Free, Neighbour::Crossing);
    let direct_crossing = config(Family::Direct, Cuts::Free, Neighbour::Crossing);
    let clear = config(Family::OnTrack, Cuts::Free, Neighbour::Clear);

    let full_alternatives = || {
        vec![
            alt_excluded("aligned", "contradictory constraints"),
            alt_conflict(
                "two_vias",
                vec![row(
                    "g.joins.two_vias.vl and g.joins.two_vias.vu: no order",
                    &["g.joins"],
                )],
                "",
            ),
            alt_conflict(
                "reach_upper_right",
                vec![row(
                    "g.joins.reach_upper_right.el and h.h/upper.h.gate.1.escape: no order",
                    &["g.joins"],
                )],
                "",
            ),
            alt_excluded("reach_upper_left", "contradictory constraints"),
            alt_excluded("reach_lower_right", "contradictory constraints"),
            alt_conflict(
                "reach_lower_left",
                vec![row(
                    "h.h/upper.h.gate.1.escape and g.joins.reach_lower_left.v: no order",
                    &["g.joins"],
                )],
                "",
            ),
        ]
    };

    let clean_site = conflict(
        vec![row(
            "h.h/upper.h.gate.1.escape and g.joins.two_vias.vl: no order",
            &["g.joins"],
        )],
        "",
        Some(SiteConflict {
            site: "g.joins".into(),
            sites: vec!["g.joins".into()],
            alternatives: full_alternatives(),
            ..Default::default()
        }),
    );
    assert!(no_construction(&crossing, true, &clean_site));
    assert!(!no_construction(&direct_crossing, true, &clean_site));
    assert!(!no_construction(&clear, true, &clean_site));
    // Beyond the envelope, a site-bearing conflict is unexpected.
    assert!(!no_construction(&crossing, false, &clean_site));

    // Inside the envelope, an incomplete diagnosis (missing alternatives) or a
    // conflict without a site diagnosis is rejected.
    let mut partial = full_alternatives();
    partial.pop();
    let incomplete_site = conflict(
        vec![row(
            "h.h/upper.h.gate.1.escape and g.joins.two_vias.vl: no order",
            &["g.joins"],
        )],
        "",
        Some(SiteConflict {
            site: "g.joins".into(),
            sites: vec!["g.joins".into()],
            alternatives: partial,
            ..Default::default()
        }),
    );
    assert!(!no_construction(&crossing, true, &incomplete_site));

    // A structural / malformed-alternative exclusion string is rejected even
    // when every other alternative is clean.
    let mut malformed = full_alternatives();
    malformed[0] = alt_excluded("aligned", "missing selected straight native escape");
    let malformed_site = conflict(
        vec![row(
            "h.h/upper.h.gate.1.escape and g.joins.two_vias.vl: no order",
            &["g.joins"],
        )],
        "",
        Some(SiteConflict {
            site: "g.joins".into(),
            sites: vec!["g.joins".into()],
            alternatives: malformed,
            ..Default::default()
        }),
    );
    assert!(!no_construction(&crossing, true, &malformed_site));

    // Beyond the envelope (plain fallback with no sites) accepts a clean
    // neighbour conflict, whereas inside the envelope a siteless conflict is
    // rejected.
    let fallback_h = conflict(
        vec![row(
            "kept apart",
            &["h.h/lower.h.gate.1.escape", "g.joins.vl"],
        )],
        "",
        None,
    );
    assert!(no_construction(&crossing, false, &fallback_h));
    assert!(!no_construction(&crossing, true, &fallback_h));

    // A live reach alternative failing for an unrelated cause (not h.h/) is
    // rejected even when all 6 alternatives are present and others name h.h/.
    let mut bad = full_alternatives();
    bad[2] = alt_conflict(
        "reach_upper_right",
        vec![row(
            "unexpected self conflict",
            &["g.joins.reach_upper_right.v"],
        )],
        "",
    );
    let bad_reach = conflict(
        vec![row(
            "h.h/upper.h.gate.1.escape and g.joins.two_vias.vl: no order",
            &["g.joins"],
        )],
        "",
        Some(SiteConflict {
            site: "g.joins".into(),
            sites: vec!["g.joins".into()],
            alternatives: bad,
            ..Default::default()
        }),
    );
    assert!(!no_construction(&crossing, true, &bad_reach));
}

#[test]
fn validate_infeasible_requires_single_interval_with_expected_drawn_sides() {
    let offsets: Vec<i64> = (0..=10).map(|k| k * 100).collect();

    // Conflicting cuts: zero drawings fails even when all offsets had a
    // conflict.
    let conflicting = config(Family::OnTrack, Cuts::Conflicting, Neighbour::Clear);
    assert!(
        !validate_infeasible(&conflicting, &offsets, &BTreeMap::new(), &offsets).is_empty(),
        "conflicting cuts must not pass with zero drawings"
    );
    let mut drawn: BTreeMap<i64, String> = (4..=10)
        .map(|k| (k * 100, "two_vias".to_string()))
        .collect();
    assert!(validate_infeasible(&conflicting, &offsets, &drawn, &[0, 100, 200, 300]).is_empty());
    // A second infeasible offset past the first draw fails.
    drawn.remove(&700);
    assert!(
        !validate_infeasible(&conflicting, &offsets, &drawn, &[0, 100, 200, 300, 700]).is_empty()
    );

    // Crossing/Cramped: single interior interval with draws on both sides
    // passes; isolated dead-zone island or missing drawn side fails.
    let crossing = config(Family::OnTrack, Cuts::Free, Neighbour::Crossing);
    let both_sides: BTreeMap<i64, String> = [0, 100, 200, 600, 700, 800, 900, 1000]
        .into_iter()
        .map(|o| (o, "two_vias".to_string()))
        .collect();
    assert!(validate_infeasible(&crossing, &offsets, &both_sides, &[300, 400, 500]).is_empty());
    assert!(
        !validate_infeasible(&crossing, &offsets, &both_sides, &[300, 500]).is_empty(),
        "non-contiguous infeasible offsets must fail"
    );
    let mut missing_right = both_sides.clone();
    missing_right.remove(&1000);
    assert!(
        !validate_infeasible(&crossing, &offsets, &missing_right, &[300, 400, 500]).is_empty(),
        "missing draw after interval must fail"
    );
    let mut missing_left = both_sides;
    missing_left.remove(&0);
    assert!(
        !validate_infeasible(&crossing, &offsets, &missing_left, &[300, 400, 500]).is_empty(),
        "missing draw before interval must fail"
    );

    // Whole-unit predicate keeps Conflicting and OnTrack neighbour configs
    // whole and chunks everything else.
    assert!(whole_unit(&conflicting));
    assert!(whole_unit(&crossing));
    assert!(whole_unit(&config(
        Family::OnTrack,
        Cuts::TwoX,
        Neighbour::Cramped
    )));
    assert!(!whole_unit(&config(
        Family::Direct,
        Cuts::Free,
        Neighbour::Crossing
    )));
    assert!(!whole_unit(&config(
        Family::OnTrack,
        Cuts::Free,
        Neighbour::Clear
    )));
}

#[test]
fn shard_units_covers_every_unit_once_and_isolates_whole_units() {
    let mut lengths = vec![50_usize; 384];
    lengths.extend(vec![573_usize; 6]);
    for total in [1, 4, 6, 50] {
        let mut seen = Vec::new();
        for index in 0..total {
            let mine = shard_units(&lengths, 50, index, total);
            if total > 6 && index < 6 {
                assert_eq!(mine.len(), 1);
                assert_eq!(lengths[mine[0]], 573);
            }
            seen.extend(mine);
        }
        seen.sort_unstable();
        let expected: Vec<usize> = (0..lengths.len()).collect();
        assert_eq!(seen, expected, "total={total}");
    }
}
