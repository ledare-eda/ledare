// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The ngspice simulator's writer of SPICE cards (`spice_cards`): a module
//! of a circuit as a subcircuit, its cards of a PDK's cells and of ideal
//! devices, the body of a module of cards, each MOSFET's estimate of its
//! diffusion stress and the shifts of a process gradient, on a PDK's
//! descriptor and its cards' facts (ledare/toolbox/spice/card_format.proto)
//! alone. The deck compiler (`sim_compile`) writes its decks with it, and LVS
//! its reference netlist (ledare/toolbox/lvs/reference_netlist.rs), which so
//! links nothing of the simulator's own configuration
//! (ledare/toolbox/ngspice/simulation.proto; `kernel_closure_test`'s
//! check of the reference netlist).

pub mod body;
pub mod gradient;
pub mod process;
pub mod spice_writer;
pub mod stress;

#[cfg(test)]
mod body_tests;
#[cfg(test)]
mod spice_writer_tests;
