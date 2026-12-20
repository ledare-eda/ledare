// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `site_decide::reconcile` (`narrow_cut_choice`,
//! `snapshot_base_one_diffs`, and `record_slot_evs`).

use super::*;
use results::Way;

fn sample_choice() -> CutChoice {
    CutChoice {
        name: "v0".into(),
        members: vec![
            (
                "v0".into(),
                BTreeSet::from(["via3".to_string(), "via4".to_string()]),
            ),
            ("v1".into(), BTreeSet::from(["via3".to_string()])),
        ],
        options: vec![
            vec![("via3".into(), Way::X), ("via4".into(), Way::X)],
            vec![("via3".into(), Way::Y), ("via4".into(), Way::Y)],
            vec![("via3".into(), Way::One), ("via4".into(), Way::One)],
        ],
        axis: None,
        line: None,
        left_out: BTreeSet::new(),
        free: String::new(),
    }
}

#[test]
fn narrow_cut_choice_drops_lost_cuts_and_rebuilds_surviving_options() {
    let bc = sample_choice();

    // Dropping via3 from both v0 and v1 removes v1 completely and rebuilds all
    // three options over via4 alone.
    let lost = BTreeSet::from([
        ("v0".to_string(), "via3".to_string()),
        ("v1".to_string(), "via3".to_string()),
    ]);
    let narrowed = narrow_cut_choice(&bc, &lost);
    assert_eq!(
        narrowed.members,
        vec![("v0".to_string(), BTreeSet::from(["via4".to_string()]))]
    );
    assert_eq!(
        narrowed.options,
        vec![
            vec![("via4".to_string(), Way::X)],
            vec![("via4".to_string(), Way::Y)],
            vec![("via4".to_string(), Way::One)],
        ]
    );

    // Dropping every cut falls back to returning `bc` unchanged (caller handles
    // full drops separately).
    let all_lost = BTreeSet::from([
        ("v0".to_string(), "via3".to_string()),
        ("v0".to_string(), "via4".to_string()),
        ("v1".to_string(), "via3".to_string()),
    ]);
    assert_eq!(narrow_cut_choice(&bc, &all_lost), bc);
}

#[test]
fn snapshot_base_one_diffs_extracts_only_edge_vars_for_one_cut_slot() {
    let bc = sample_choice();
    let mut no_one = sample_choice();
    no_one.name = "v_two_only".into();
    no_one.options.pop();

    let mut option_rows = OptionRows::default();
    option_rows.by.insert(
        "v0".into(),
        vec![
            vec![Wide::new("$pad.v0.m4.x0", "v0.x", 300, "x", &[])],
            vec![Wide::new("$pad.v0.m4.y0", "v0.y", 300, "y", &[])],
            vec![
                Wide::new("$room.v0.m4.x0", "v0.x", 150, "one room", &[]),
                Wide::new("v0.x", "v1.x", 500, "plain coord", &[]),
            ],
        ],
    );
    let (diffs, one_idx) = snapshot_base_one_diffs(&[bc, no_one], &option_rows);
    assert_eq!(one_idx.get("v0"), Some(&2));
    assert!(!one_idx.contains_key("v_two_only"));
    assert_eq!(diffs["v0"].len(), 1);
    assert_eq!(diffs["v0"][0].before, "$room.v0.m4.x0");
}

#[test]
fn record_slot_evs_records_only_unconditional_edge_vars_and_via_layers() {
    let uncond = Uncond {
        variables: BTreeSet::from(["$room.v0.m4.x0".to_string(), "$pad.v1.m3.y1".to_string()]),
        ..Uncond::default()
    };
    let slots = vec![vec![
        Wide::new("$room.v0.m4.x0", "v0.x", 100, "a", &[]),
        Wide::new("v1.y", "$pad.v1.m3.y1", 100, "b", &[]),
        Wide::new("$room.priv.m5.x0", "priv.x", 100, "private", &[]),
    ]];
    let mut evs = BTreeSet::new();
    let mut vls = BTreeSet::new();
    record_slot_evs(&slots, &uncond, &mut evs, &mut vls);
    assert_eq!(
        evs,
        BTreeSet::from(["$room.v0.m4.x0".to_string(), "$pad.v1.m3.y1".to_string()])
    );
    assert_eq!(
        vls,
        BTreeSet::from([
            ("priv".to_string(), "m5".to_string()),
            ("v0".to_string(), "m4".to_string()),
            ("v1".to_string(), "m3".to_string()),
        ])
    );
}
