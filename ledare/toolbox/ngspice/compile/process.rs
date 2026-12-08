// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A PDK as the deck compiler compiles on it: the writer's PDK, its
//! descriptor and its cards' facts (`spice_cards::process`), and the ngspice
//! simulator's own configuration for it
//! (ledare/toolbox/ngspice/simulation.proto, the compile program's
//! `--simulation`), which the writer of cards reads nothing of but whether it
//! gives the stress estimate's subcircuits (decisions/pdks_and_tools.md,
//! "`Simulation` is the ngspice simulator's own format").

use std::ops::{Deref, DerefMut};

use card_format_rust_proto::ledare::toolbox::spice::CardFormat;
use pdk_rust_proto::ledare::Pdk;
use simulation_rust_proto::ledare::toolbox::ngspice::Simulation;

/// A PDK's descriptor with its cards' facts and its simulator's
/// configuration. It derefs to the writer's PDK, and that to the
/// descriptor, so that the compiler reads the descriptor's classes and rules
/// as it did, the cards' facts as `cards` and the configuration as
/// `simulation`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Process {
    pub written: spice_cards::process::Process,
    pub simulation: Simulation,
}

impl Process {
    pub fn new(descriptor: Pdk, simulation: Simulation, cards: CardFormat) -> Process {
        let stress_subcircuits = simulation.stress_subcircuits.is_set();
        Process {
            written: spice_cards::process::Process::new(descriptor, cards, stress_subcircuits),
            simulation,
        }
    }

    /// The writer's PDK, by which the writer of cards writes on it.
    pub fn written(&self) -> &spice_cards::process::Process {
        &self.written
    }
}

impl Deref for Process {
    type Target = spice_cards::process::Process;

    fn deref(&self) -> &spice_cards::process::Process {
        &self.written
    }
}

impl DerefMut for Process {
    fn deref_mut(&mut self) -> &mut spice_cards::process::Process {
        &mut self.written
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
