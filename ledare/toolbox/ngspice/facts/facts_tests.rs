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
