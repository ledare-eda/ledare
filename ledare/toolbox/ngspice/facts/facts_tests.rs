// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use buffa::MessageField;
use quantity_rust_proto::ledare::Quantity;
use simulation_rust_proto::ledare::toolbox::ngspice::mismatch_cell::Form;
use simulation_rust_proto::ledare::toolbox::ngspice::{
    AddedMismatch, Corner, MismatchCell, PassiveCorner, RestoredMismatch, Simulation,
};
use simulator_facts_rust_proto::ledare::simulator_facts::{Added, Corner as FactsCorner};

use super::facts;

fn quantity(value: f64, unit: &str) -> Quantity {
    Quantity {
        value: Some(value),
        unit: Some(unit.to_string()),
        ..Default::default()
    }
}

fn cell(name: &str, form: Option<Form>) -> MismatchCell {
    MismatchCell {
        cell: name.to_string(),
        parameters: vec!["vth0".to_string()],
        form,
        ..Default::default()
    }
}

/// A configuration of each kind of fact: two corners, a drawn, an added and
/// a restored cell's mismatch.
fn configuration() -> Simulation {
    let corner = |name: &str, passive: &[&str]| Corner {
        name: name.to_string(),
        passive_corners: (passive.iter())
            .map(|name| PassiveCorner {
                name: (*name).to_string(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    Simulation {
        monte_carlo_session: 64,
        corners: vec![corner("ff", &["hh", "tt"]), corner("tt", &["tt"])],
        mismatch_cells: vec![
            cell("nfet", None),
            cell(
                "mim",
                Some(Form::Added(Box::new(AddedMismatch {
                    parameter: "c_c0".to_string(),
                    coefficient: MessageField::some(quantity(1.0, "%*um")),
                    ..Default::default()
                }))),
            ),
            cell(
                "ppoly",
                Some(Form::Restored(Box::new(RestoredMismatch {
                    parameter: "mis_r".to_string(),
                    ..Default::default()
                }))),
            ),
        ],
        ..Default::default()
    }
}

#[test]
fn each_fact_is_the_configurations_in_its_order() {
    let found = facts(&configuration()).expect("facts");
    assert_eq!(found.samples, 64);
    assert_eq!(
        found.corners,
        vec![
            FactsCorner {
                name: "ff".to_string(),
                passive_corners: vec!["hh".to_string(), "tt".to_string()],
                ..Default::default()
            },
            FactsCorner {
                name: "tt".to_string(),
                passive_corners: vec!["tt".to_string()],
                ..Default::default()
            },
        ]
    );
    assert_eq!(
        found.added,
        vec![Added {
            cell: "mim".to_string(),
            coefficient: MessageField::some(quantity(1.0, "%*um")),
            ..Default::default()
        }]
    );
    assert_eq!(found.mismatch_cells, vec!["nfet", "mim", "ppoly"]);
}

#[test]
fn a_simulator_that_batches_no_samples_simulates_one_a_session() {
    let mut given = configuration();
    given.monte_carlo_session = 0;
    assert_eq!(facts(&given).expect("facts").samples, 1);
    given.monte_carlo_session = 1;
    assert_eq!(facts(&given).expect("facts").samples, 1);
}

#[test]
fn a_negative_number_of_samples_is_refused() {
    let mut given = configuration();
    given.monte_carlo_session = -2;
    let refused = facts(&given).expect_err("refused");
    assert!(refused.contains("monte_carlo_session is -2"), "{refused}");
}

#[test]
fn an_added_cell_without_a_coefficient_is_written_as_it_is() {
    // The spec report refuses it where a sample deals it (`record_chosen`).
    let mut given = configuration();
    given.mismatch_cells = vec![cell("mim", Some(Form::Added(Box::default())))];
    let found = facts(&given).expect("facts");
    assert_eq!(found.added.len(), 1);
    assert!(found.added[0].coefficient.as_option().is_none());
}

fn tagged_lib(section: &str, only_for: super::PassiveKind) -> super::LibSection {
    super::LibSection {
        file: "models.spice".to_string(),
        section: section.to_string(),
        only_for: buffa::EnumValue::Known(only_for),
        ..Default::default()
    }
}

fn split_passive_corner() -> Corner {
    use super::PassiveKind::{PASSIVE_KIND_CAPACITOR, PASSIVE_KIND_RESISTOR};
    let pair = |name: &str, res: &str, cap: &str| PassiveCorner {
        name: name.to_string(),
        libs: vec![
            tagged_lib(res, PASSIVE_KIND_RESISTOR),
            tagged_lib(cap, PASSIVE_KIND_CAPACITOR),
        ],
        ..Default::default()
    };
    Corner {
        name: "tt".to_string(),
        passive_corners: vec![
            pair("hh", "res_ss", "cap_ss"),
            pair("hl", "res_ss", "cap_ff"),
            pair("lh", "res_ff", "cap_ss"),
            pair("ll", "res_ff", "cap_ff"),
            pair("tt", "res_tt", "cap_tt"),
        ],
        ..Default::default()
    }
}

#[test]
fn split_passive_sections_emit_per_kind_equivalence_groups() {
    let sim = Simulation {
        corners: vec![split_passive_corner()],
        ..Default::default()
    };
    let found = facts(&sim).expect("facts");
    assert_eq!(found.corners.len(), 1);
    let corner = &found.corners[0];
    let res_groups: Vec<Vec<&str>> = corner
        .resistor_only_groups
        .iter()
        .map(|g| g.passive_corners.iter().map(String::as_str).collect())
        .collect();
    let cap_groups: Vec<Vec<&str>> = corner
        .capacitor_only_groups
        .iter()
        .map(|g| g.passive_corners.iter().map(String::as_str).collect())
        .collect();
    assert_eq!(res_groups, vec![vec!["hh", "hl"], vec!["lh", "ll"]]);
    assert_eq!(cap_groups, vec![vec!["hh", "lh"], vec!["hl", "ll"]]);

    // Check effective_passive_libs directly for all 4 PassiveKinds combinations.
    let c = &sim.corners[0];
    let hh = &c.passive_corners[0];
    let hl = &c.passive_corners[1];
    let lh = &c.passive_corners[2];
    let tt = &c.passive_corners[4];
    fn names(libs: Vec<&super::LibSection>) -> Vec<&str> {
        libs.into_iter().map(|s| s.section.as_str()).collect()
    }
    assert_eq!(
        names(super::effective_passive_libs(hh, Some(tt), false, false).unwrap()),
        vec!["res_tt", "cap_tt"]
    );
    assert_eq!(
        names(super::effective_passive_libs(hh, Some(tt), true, false).unwrap()),
        vec!["res_ss", "cap_tt"]
    );
    assert_eq!(
        names(super::effective_passive_libs(hl, Some(tt), true, false).unwrap()),
        vec!["res_ss", "cap_tt"]
    );
    assert_eq!(
        names(super::effective_passive_libs(hh, Some(tt), false, true).unwrap()),
        vec!["res_tt", "cap_ss"]
    );
    assert_eq!(
        names(super::effective_passive_libs(lh, Some(tt), false, true).unwrap()),
        vec!["res_tt", "cap_ss"]
    );
    assert_eq!(
        names(super::effective_passive_libs(hl, Some(tt), true, true).unwrap()),
        vec!["res_ss", "cap_ff"]
    );
}

#[test]
fn invalid_only_for_annotations_are_refused() {
    use super::PassiveKind::{PASSIVE_KIND_CAPACITOR, PASSIVE_KIND_RESISTOR};
    // only_for on always is refused.
    let sim = Simulation {
        always: vec![tagged_lib("cap_mim", PASSIVE_KIND_CAPACITOR)],
        ..Default::default()
    };
    assert!(
        facts(&sim)
            .unwrap_err()
            .contains("only valid on passive_corners")
    );

    // only_for on corner.libs is refused.
    let sim = Simulation {
        corners: vec![Corner {
            name: "tt".to_string(),
            libs: vec![tagged_lib("typical", PASSIVE_KIND_RESISTOR)],
            ..Default::default()
        }],
        ..Default::default()
    };
    assert!(
        facts(&sim)
            .unwrap_err()
            .contains("only valid on passive_corners")
    );

    // Tagged passive corner without 'tt' is refused.
    let mut c = split_passive_corner();
    c.passive_corners.retain(|p| p.name != "tt");
    let sim = Simulation {
        corners: vec![c],
        ..Default::default()
    };
    assert!(
        facts(&sim)
            .unwrap_err()
            .contains("requires typical passive corner 'tt'")
    );

    // Tagged passive corner whose 'tt' omits the matching tag is refused.
    let mut c = split_passive_corner();
    c.passive_corners[4].libs[1].only_for =
        buffa::EnumValue::Known(super::PassiveKind::PASSIVE_KIND_UNSPECIFIED);
    let sim = Simulation {
        corners: vec![c],
        ..Default::default()
    };
    assert!(
        facts(&sim)
            .unwrap_err()
            .contains("must also tag its PASSIVE_KIND_CAPACITOR")
    );

    // Unknown enum value is refused.
    let mut c = split_passive_corner();
    c.passive_corners[0].libs[0].only_for = buffa::EnumValue::Unknown(99);
    let sim = Simulation {
        corners: vec![c],
        ..Default::default()
    };
    assert!(
        facts(&sim)
            .unwrap_err()
            .contains("unknown PassiveKind value 99")
    );
}
