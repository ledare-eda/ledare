//! The finish of a schematic script in Rust, the crate `procedural_finish`:
//! the circuit from a script's declarations, as finish.py makes it, on the
//! circuit's library (`circuit`) and the PDK's classes (`pdk_classes`)
//! (proposals/procedural_schematics.md, "Step 7 in detail"). It is written
//! part by part, each held to the Python by the circuit parity test
//! (ledare/circuit/parity), before the finish itself replaces finish.py.
//!
//! - [`parts`]: a declared device made by its class, finish.py's `_device`.
//! - [`intents`]: a declared intent expanded, with its source, finish.py's
//!   `_intents`.

#![deny(missing_docs)]

pub mod intents;
pub mod parts;
