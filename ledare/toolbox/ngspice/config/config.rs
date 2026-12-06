// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The ngspice simulator's compiled configuration (ledare/pdk/simulation.proto,
//! `Simulation`), filled from the PDK's cards' facts
//! (ledare/toolbox/spice/card_format.proto, `CardFormat`), which its layout
//! tools take too, so that each fact is stated once, in the cards' facts
//! (decisions/pdks_and_tools.md, "The cards' facts that extraction, LVS and a
//! SPICE simulator share are a toolbox configuration of their own"): the
//! form of a MOSFET's card, the netlists' unit of length, whether fingers
//! are written as devices, the parameter that counts a MOSFET's parallel
//! devices, and the parameters that an extracted MOSFET's card may give
//! (`filled`); and a configuration of the cards' facts alone, by which LVS
//! writes its reference netlist with the deck compiler's writer (`of_cards`).

use buffa::EnumValue;
use card_format_rust_proto::ledare::toolbox::spice::{CardFormat, card_format};
use simulation_rust_proto::ledare::{Simulation, simulation};

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;

/// The fields of `Simulation` that the cards' facts fill, by their names.
const FILLED: [&str; 5] = [
    "mosfet_form",
    "length_unit_m",
    "fingers_as_devices",
    "mosfet_parallel_param",
    "mosfet_parameters",
];

/// `cards`' form of a MOSFET's card, as the configuration's enum states it.
fn form(cards: &CardFormat) -> EnumValue<simulation::MosfetForm> {
    match cards.mosfet_form {
        EnumValue::Known(card_format::MosfetForm::SUBCIRCUIT) => {
            EnumValue::Known(simulation::MosfetForm::SUBCIRCUIT)
        }
        EnumValue::Known(card_format::MosfetForm::MODEL) => {
            EnumValue::Known(simulation::MosfetForm::MODEL)
        }
        EnumValue::Known(card_format::MosfetForm::MOSFET_FORM_UNSPECIFIED) => {
            EnumValue::Known(simulation::MosfetForm::MOSFET_FORM_UNSPECIFIED)
        }
        EnumValue::Unknown(value) => EnumValue::Unknown(value),
    }
}

/// The fields of `simulation` that the cards' facts fill and that it
/// states itself, by their names.
fn stated(simulation: &Simulation) -> Vec<&'static str> {
    let given = [
        simulation.mosfet_form != EnumValue::default(),
        simulation.length_unit_m != 0.0,
        simulation.fingers_as_devices,
        !simulation.mosfet_parallel_param.is_empty(),
        !simulation.mosfet_parameters.is_empty(),
    ];
    (FILLED.iter().zip(given))
        .filter(|(_, given)| *given)
        .map(|(name, _)| *name)
        .collect()
}

/// `simulation`, the ngspice simulator's configuration as its PDK states it,
/// filled from `cards`, the PDK's cards' facts.
///
/// # Errors
///
/// Where `simulation` states a field that the cards' facts fill, which would
/// then be stated twice.
pub fn filled(mut simulation: Simulation, cards: &CardFormat) -> Result<Simulation, String> {
    let twice = stated(&simulation);
    if !twice.is_empty() {
        return Err(format!(
            "the configuration states {}, which the PDK's cards' facts state \
             (ledare/toolbox/spice/card_format.proto)",
            twice.join(", ")
        ));
    }
    simulation.mosfet_form = form(cards);
    simulation.length_unit_m = cards.length_unit_m;
    simulation.fingers_as_devices = cards.fingers_as_devices;
    simulation.mosfet_parallel_param = cards.mosfet_parallel_param.clone();
    simulation.mosfet_parameters = cards.mosfet_parameters.clone();
    Ok(simulation)
}

/// A configuration of `cards` alone, by which the deck compiler's writer
/// writes the cards of a schematic's subcircuits, as LVS writes its
/// reference netlist (ledare/toolbox/lvs/reference_netlist.rs).
#[must_use]
pub fn of_cards(cards: &CardFormat) -> Simulation {
    filled(Simulation::default(), cards).expect("a configuration of none of the cards' facts")
}
