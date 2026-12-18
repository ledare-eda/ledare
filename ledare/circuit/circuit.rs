// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The circuit's library in Rust, the crate `circuit`: what the finish of a
//! schematic script calls of Python's ledare/circuit, which this copies
//! function by function, each with its Python's name, failing where its
//! Python raises, and writing the bytes and the words that its Python writes
//! (proposals/done/procedural_schematics.md, "Step 7 in detail"). Python's
//! library stays, for the drawings, the benches, the layout and sign-off,
//! and the circuit parity test (ledare/circuit/parity) holds the two equal
//! on every block's circuit and on a corpus of cases, so that a change of
//! one changes both (decisions/schematics.md, "The circuit's library is
//! Python's and Rust's, ...").
//!
//! - [`canonical`]: a package's canonical form, in which two packages of
//!   the same circuit encode to the same bytes, and the content hashes
//!   that name modules (canonical.py).
//! - [`devices`]: the kinds of device and their facts, a device's
//!   terminals, and a device placed on its nets (devices.py).
//! - [`electrical`]: a mirror parasitics declaration's capacitance
//!   exclusions, checked and resolved by the module's symmetry
//!   (electrical.py).
//! - [`floating`]: the gates whose net no port of their module reaches
//!   through MOSFET channels and resistors (floating.py).
//! - [`images`]: the images of a module's nets under its schematic's
//!   pairs, which Stick's checks read (ledare/circuit/net_images.py's `images`).
//! - [`intents`]: what validation reads of a module's intents, its
//!   classified nets, the devices that carry a net's current, its clocks'
//!   complements and a dummy switch's ratio (intents.py).
//! - [`modules`]: a package's modules by name, as Python's dict of them
//!   holds them.
//! - [`names`]: the names that validation takes (validate.py's `_NAME`,
//!   `_MODULE` and `_NET`).
//! - [`port_groups`]: ordered port-group lookups derived from `Module.ports`
//!   (port_groups.py).
//! - [`symmetry`]: the mirror image of a symmetric circuit's nets, and of
//!   those that have one in a circuit with mirrored pairs, and the searches
//!   that find them (symmetry.py).
//! - [`validate`]: every rule of circuit.proto that the schema can't
//!   express that a package breaks, in validation's words (validate.py).
//!
//! An input on which the Python raises an error of its own fails with
//! that error, in its words; one on which it raises a `KeyError` of a
//! lookup with [`Missing`], and one that no caller of the library gives,
//! on which it raises a `ValueError`, with [`Unsupported`]
//! (proposals/done/procedural_schematics.md, "Where the Python raises"). No
//! function panics.

#![deny(missing_docs)]

use std::fmt;

pub mod canonical;
pub mod devices;
pub mod electrical;
pub mod floating;
pub mod images;
pub mod intents;
pub mod modules;
/// The names that validation takes, a crate of their own (`circuit_names`).
pub use circuit_names as names;
pub mod port_groups;
pub mod symmetry;
pub mod validate;

#[cfg(test)]
mod in_child;

/// What a lookup didn't find, where the Python raises a `KeyError`: a
/// part, a module or a terminal that the input lacks, as a package that
/// validation refuses may. Its words say what is missing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Missing(pub String);

impl fmt::Display for Missing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "missing: {}", self.0)
    }
}

impl std::error::Error for Missing {}

/// An input that no caller of the library gives, where the Python raises a
/// `ValueError`: a device of no kind, a number that names no value of an
/// enum. Its words say what is unsupported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsupported(pub String);

impl fmt::Display for Unsupported {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unsupported: {}", self.0)
    }
}

impl std::error::Error for Unsupported {}
