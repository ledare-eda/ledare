// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn cards() -> CardFormat {
    CardFormat {
        mosfet_form: EnumValue::Known(card_format::MosfetForm::SUBCIRCUIT),
        length_unit_m: 1e-6,
        fingers_as_devices: true,
        mosfet_parallel_param: "mult".to_string(),
        mosfet_parameters: vec!["w".to_string(), "l".to_string()],
        ..Default::default()
    }
}

#[test]
fn a_configuration_is_filled_with_the_cards_facts() {
    let given = Simulation {
        spiceinit: vec!["set ngbehavior=hsa".to_string()],
        monte_carlo_session: 8,
        ..Default::default()
    };
    let found = filled(given.clone(), &cards()).expect("filled");
    assert_eq!(
        found.mosfet_form,
        EnumValue::Known(simulation::MosfetForm::SUBCIRCUIT)
    );
    assert_eq!(found.length_unit_m, 1e-6);
    assert!(found.fingers_as_devices);
    assert_eq!(found.mosfet_parallel_param, "mult");
    assert_eq!(found.mosfet_parameters, ["w", "l"]);
    // The rest as the configuration states it.
    assert_eq!(found.spiceinit, given.spiceinit);
    assert_eq!(found.monte_carlo_session, 8);
    assert_eq!(of_cards(&cards()).mosfet_parameters, ["w", "l"]);
    assert_eq!(of_cards(&cards()).monte_carlo_session, 0);
}

#[test]
fn a_configuration_that_states_a_cards_fact_is_refused() {
    let given = Simulation {
        length_unit_m: 1.0,
        mosfet_parameters: vec!["w".to_string()],
        ..Default::default()
    };
    assert_eq!(
        filled(given, &cards()),
        Err(
            "the configuration states length_unit_m, mosfet_parameters, which the PDK's \
             cards' facts state (ledare/toolbox/spice/card_format.proto)"
                .to_string()
        )
    );
}
