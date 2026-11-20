//! The host of procedural schematics (proposals/done/procedural_schematics.md,
//! "Step 2 in detail"): evaluates a schematic script, `<block>.schi.star`, in one
//! variant of its block with the `starlark` crate, and gives the
//! declarations that its calls made, each with its place, or its errors at
//! their places. It knows no PDK: the finish makes the circuit from the
//! declarations.
//!
//! - [`Inputs`] are the script's name and text, the variant's parameters
//!   and the circuit of each child that the block's BUILD names.
//! - [`declare`] evaluates the script: its words record parts as they are
//!   called, and ports and intents as `ports` and `intents` take them; then
//!   the module's checks hold that `ports` or `intents` took each port and
//!   intent that a word gave, the nets' rule, and the names that the intents
//!   give. It gives the declarations, or every error as a [`Diagnostic`],
//!   which [`Diagnostic::render`] shows at its place.
//! - [`describe`] writes the declarations as text, a line each.
//!
//! What each word is, what it takes and the messages that it declares are
//! the vocabulary's, the crate `schematic_words` (ledare/schematic/words/),
//! which a drawn schematic's front end is to read too; reading a call's
//! arguments as Starlark's values, and where its errors stand, are the
//! host's (words.rs).
//!
//! The run, its dialect and bounds, the places and the diagnostics, and
//! `p()` and `value_in`, are what every host shares, the crate
//! `procedural_host` (ledare/procedural/), whose run evaluates the script
//! with this host's words and state (host.rs). The host gives a script no
//! clock, randomness, file or environment, so a script is a function of its
//! inputs, and bounds the depth of its calls and the steps that it takes.

#![deny(missing_docs)]

mod checks;
mod describe;
mod host;
mod place;
mod recorder;
#[cfg(test)]
mod testing;
mod values;
mod words;

pub use describe::describe;
pub use host::{Inputs, declare};
pub use procedural_host::Diagnostic;
