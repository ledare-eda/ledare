// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The words of a request's deck that the deck compiler writes
//! (ledare/toolbox/ngspice/compile) and the solver kernel reads
//! (ledare/toolbox/ngspice/solver/commands.rs) alike, each formatter beside
//! its recognizer and both of the same pieces: the names that its control
//! lines hold (`names`), the files that it names (`files`), and its control
//! lines and a session's startup lines (`lines`). The compiler writes each
//! line and operand of its control section through a formatter here, and
//! refuses a deck of one outside them, naming it; the kernel runs a deck of
//! the lines that these recognize alone; so whatever the compiler writes,
//! the kernel runs. Their names are the circuit's (`circuit_names`): a
//! net's, a device's or an instance's, as validation takes them.

mod files;
mod lines;
mod names;

pub use files::*;
pub use lines::*;
pub use names::*;

#[cfg(test)]
#[path = "words_tests.rs"]
mod tests;
