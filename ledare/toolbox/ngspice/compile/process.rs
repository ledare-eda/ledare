// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A PDK as the deck compiler compiles on it: its descriptor and the ngspice
//! simulator's configuration for it (ledare/pdk/simulation.proto,
//! `PdkInfo.simulator.config`), which the descriptor held until step 4 of
//! proposals/pdk_packages.md (decisions/pdks_and_tools.md, "`Simulation` is
//! a file of its own, ...").

use std::ops::Deref;

use pdk_rust_proto::ledare::Pdk;
use simulation_rust_proto::ledare::Simulation;

/// A PDK's descriptor with its simulator's configuration. It derefs to the
/// descriptor, so that the compiler reads the descriptor's classes and rules
/// as it did, and the configuration as `simulation`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Process {
    pub descriptor: Pdk,
    pub simulation: Simulation,
}

impl Process {
    pub fn new(descriptor: Pdk, simulation: Simulation) -> Process {
        Process {
            descriptor,
            simulation,
        }
    }

    /// The descriptor and the configuration, as the grammar of SPICE text
    /// takes them (`external_spice::vocabulary`).
    pub fn parts(&self) -> (&Pdk, &Simulation) {
        (&self.descriptor, &self.simulation)
    }
}

impl Deref for Process {
    type Target = Pdk;

    fn deref(&self) -> &Pdk {
        &self.descriptor
    }
}
