//! The host of procedural layouts (proposals/procedural_layouts.md, "The
//! host", "Step 3 in detail"): evaluates a layout script, `<block>.star`,
//! in one variant of its block with the `starlark` crate, and gives what
//! Stick's first three steps give of a diagram, so that the drawing step
//! reads a script's as it reads a diagram's: the rows' declarations, the
//! statements that the rows draw by, the parameters' first, the rows
//! placed, and the `Expanded`; or the script's errors at their places.
//!
//! - [`Inputs`] are the script's name and text, the variant's parameters,
//!   the circuit from the block's schematic and the PDK's descriptor.
//! - [`run`] states the parameters' statements, then evaluates the script:
//!   its rows' words record each row's declaration as it is called, made
//!   and checked by the rows' crate's own constructors and checks, as
//!   Stick's expansion makes a diagram's; `place_rows`, once, places them
//!   by the request that the rows' inputs' crate derives
//!   (`rows_inputs::request`) and checks their pairs against the
//!   schematic's, and gives the placed rows; then the checks after the run
//!   hold that the rows were placed and that `place_rows` took each row's
//!   and gap's value. It gives the outputs, or every error as a
//!   [`Diagnostic`], which [`Diagnostic::render`] shows at its place.
//! - [`describe`] writes the outputs as text, a line each.
//!
//! What a script reads beside its rows: `p()` and `value_in`, every host's
//! (`procedural_host`); `pdk()`, the PDK's name; `rules()`, the PDK's rules
//! as Ledare draws by them, the methods of the rows' Rust `tech::Tech`;
//! and `matched_nets(net)`, the schematic's pair of a net and its image, as
//! routing/assistance.py's `MatchedNets` finds and checks it. Its routing's
//! words are step 3c's.
//!
//! The run, its dialect and bounds, the places and the diagnostics are
//! what every host shares, the crate `procedural_host`
//! (ledare/procedural/), whose run evaluates the script with this host's
//! words and state (host.rs). The host gives a script no clock,
//! randomness, file or environment, so a script is a function of its
//! inputs, and bounds the depth of its calls and the steps that it takes.
//! It shares with Stick the rows' crate, the IR and the `Expanded`'s
//! message and text's writer (`expanded_text`), never the front end's or
//! the expansion's code.

#![deny(missing_docs)]

mod checks;
mod describe;
mod host;
mod matched;
mod recorder;
mod rows;
mod rules;
#[cfg(test)]
mod testing;
mod values;
mod words;

pub use describe::describe;
pub use host::{Inputs, Outputs, run};
pub use procedural_host::Diagnostic;
