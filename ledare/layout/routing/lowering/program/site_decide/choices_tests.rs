// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `site_decide::choices` (`filter_coupled_group` and
//! `merge_coupled_choices`).

use super::*;
use results::Way;

fn choice(name: &str, members: &[(&str, &[&str])], ways: &[Way]) -> CutChoice {
    let cuts: BTreeSet<String> = members
        .iter()
        .flat_map(|(_, cs)| cs.iter().map(|c| (*c).to_string()))
        .collect();
    CutChoice {
        name: name.into(),
        members: members
            .iter()
            .map(|(v, cs)| {
                (
                    (*v).to_string(),
                    cs.iter().map(|c| (*c).to_string()).collect(),
                )
            })
            .collect(),
        options: ways
            .iter()
            .map(|&w| cuts.iter().map(|c| (c.clone(), w)).collect())
            .collect(),
        axis: None,
        line: None,
        left_out: BTreeSet::new(),
        free: String::new(),
    }
}

#[test]
fn filter_coupled_group_handles_priv_drop_partial_base_drop_and_full_drop() {
    let cg = CoupledGroup {
        orbit: 0,
        guard: "$site.s0.0".into(),
        priv_choice: Some("pv".into()),
        base_choices: vec!["v0".into(), "v1".into()],
        combined: choice(
            "v0",
            &[("v0", &["via3"]), ("v1", &["via3"]), ("pv", &["via3"])],
            &[Way::X, Way::Y, Way::One],
        ),
    };
    let empty = BTreeSet::new();

    // Untouched group passes through unchanged.
    let kept = filter_coupled_group(&cg, &empty, &empty, &BTreeSet::new()).expect("untouched");
    assert_eq!(kept.base_choices, cg.base_choices);
    assert_eq!(kept.priv_choice, cg.priv_choice);
    assert_eq!(kept.combined, cg.combined);

    // Dropping the private choice drops the entire group.
    let drop_priv = BTreeSet::from(["pv".to_string()]);
    assert!(filter_coupled_group(&cg, &empty, &drop_priv, &BTreeSet::new()).is_none());

    // Dropping one of two base choices narrows both `base_choices` and `members`.
    let drop_v0 = BTreeSet::from(["v0".to_string()]);
    let narrowed = filter_coupled_group(&cg, &drop_v0, &empty, &BTreeSet::from(["v0"]))
        .expect("v1 still survives");
    assert_eq!(narrowed.base_choices, vec!["v1".to_string()]);
    assert_eq!(
        narrowed
            .combined
            .members
            .iter()
            .map(|(v, _)| v.as_str())
            .collect::<Vec<_>>(),
        vec!["v1", "pv"]
    );

    // Dropping all base choices returns `None`.
    let drop_both = BTreeSet::from(["v0".to_string(), "v1".to_string()]);
    assert!(filter_coupled_group(&cg, &drop_both, &empty, &BTreeSet::from(["v0", "v1"])).is_none());
}

#[test]
fn merge_coupled_choices_combines_overlapping_groups_and_remaps_chosen_way() {
    let mut choices = vec![
        choice("v0", &[("v0", &["via3"])], &[Way::X, Way::Y, Way::One]),
        choice("v1", &[("v1", &["via3"])], &[Way::X, Way::Y, Way::One]),
        choice("p0", &[("p0", &["via3"])], &[Way::X, Way::Y, Way::One]),
        choice("p1", &[("p1", &["via3"])], &[Way::X, Way::Y, Way::One]),
        choice("keep", &[("keep", &["via3"])], &[Way::X, Way::One]),
    ];
    let mut chosen = Ordered::new();
    // Pick Way::Y (index 1 in every_way) on v0, and Way::X (index 0) on `keep`.
    chosen.insert("v0".into(), 1);
    chosen.insert("v1".into(), 1);
    chosen.insert("p0".into(), 1);
    chosen.insert("p1".into(), 1);
    chosen.insert("keep".into(), 0);

    // Two coupled groups sharing base choice `v1` merge transitively into one.
    let coupled = vec![
        CoupledGroup {
            orbit: 0,
            guard: "g0".into(),
            priv_choice: Some("p0".into()),
            base_choices: vec!["v0".into(), "v1".into()],
            combined: choice(
                "v0",
                &[("v0", &["via3"]), ("v1", &["via3"]), ("p0", &["via3"])],
                &[Way::X, Way::Y, Way::One],
            ),
        },
        CoupledGroup {
            orbit: 1,
            guard: "g1".into(),
            priv_choice: Some("p1".into()),
            base_choices: vec!["v1".into()],
            combined: choice(
                "v1",
                &[("v1", &["via3"]), ("p1", &["via3"])],
                &[Way::X, Way::Y, Way::One],
            ),
        },
    ];

    merge_coupled_choices(&mut choices, &mut chosen, &coupled);
    assert_eq!(choices.len(), 2);
    assert_eq!(choices[0].name, "keep");
    let merged = &choices[1];
    assert_eq!(merged.name, "v0");
    let members: Vec<&str> = merged.members.iter().map(|(v, _)| v.as_str()).collect();
    assert_eq!(members, vec!["v0", "v1", "p0", "p1"]);
    // `keep` choice preserved and merged choice mapped to `Way::Y`.
    assert_eq!(chosen.get("keep"), Some(&0));
    let merged_idx = *chosen.get(merged.name.as_str()).expect("merged chosen");
    assert_eq!(
        results::way(&merged.every_way().options[merged_idx]),
        Way::Y
    );
}
