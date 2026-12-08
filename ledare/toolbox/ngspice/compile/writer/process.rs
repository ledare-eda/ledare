// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A PDK as the writer of SPICE cards writes on it: its descriptor and its
//! cards' facts, how its devices are written as SPICE cards
//! (ledare/toolbox/spice/card_format.proto, the compile program's
//! `--spice-card-format`), which its extraction and LVS read too; and whether
//! the simulator gives the stress estimate's subcircuits, which the deck
//! compiler states of its own configuration (`sim_compile::process`).

use std::ops::Deref;

use card_format_rust_proto::ledare::toolbox::spice::CardFormat;
use pdk_rust_proto::ledare::Pdk;

/// A PDK's descriptor with its cards' facts. It derefs to the descriptor,
/// so that the writer reads the descriptor's classes and rules as it did,
/// and the cards' facts as `cards`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Process {
    pub descriptor: Pdk,
    pub cards: CardFormat,
    /// Whether the simulator writes each MOSFET's stress estimate through
    /// subcircuits of its own (the ngspice simulator's
    /// `Simulation.stress_subcircuits`), which the writer's application of
    /// the stress takes as given.
    pub stress_subcircuits: bool,
}

impl Process {
    pub fn new(descriptor: Pdk, cards: CardFormat, stress_subcircuits: bool) -> Process {
        Process {
            descriptor,
            cards,
            stress_subcircuits,
        }
    }

    /// A PDK of its cards' facts alone, by which the writer writes the cards
    /// of a schematic's subcircuits, as LVS writes its reference netlist
    /// (ledare/toolbox/lvs/reference_netlist.rs), which writes no stress.
    pub fn of_cards(descriptor: Pdk, cards: CardFormat) -> Process {
        Process::new(descriptor, cards, false)
    }
}

impl Deref for Process {
    type Target = Pdk;

    fn deref(&self) -> &Pdk {
        &self.descriptor
    }
}

/// The PDK's cards' facts that the variable `env_var` names, a runfile's
/// path, as the crate's tests load a PDK (`<PDK>_SPICE_CARD_FORMAT`).
#[cfg(test)]
pub(crate) fn cards_of(env_var: &str) -> CardFormat {
    use buffa::Message;
    let found = runfiles::Runfiles::create().expect("runfiles");
    let path = runfiles::rlocation!(found, std::env::var(env_var).expect(env_var)).expect("path");
    CardFormat::decode_from_slice(&std::fs::read(path).expect("read the cards' facts"))
        .expect("decode the cards' facts")
}
