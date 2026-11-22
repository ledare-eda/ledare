//! What the hosts of procedural scripts share, the schematic's
//! (ledare/schematic/procedural/) and the layout's
//! (proposals/done/procedural_layouts.md, "The host"): a host evaluates a
//! Starlark script in one variant of its block with the `starlark` crate,
//! and gives what its words recorded, or its errors at their places.
//!
//! - [`Script`] is a script's name and text and the variant's parameters.
//! - [`evaluate`] runs it: in the dialect and the bounds that every host's
//!   script has, with Starlark's specified functions, the words that every
//!   host gives, `p` and `value_in`, and the host's own words, which read
//!   and record into the host's own state through the run's [`Host`], the
//!   evaluator's `extra`. It gives the error that stopped the run, as a
//!   [`Diagnostic`], which [`Diagnostic::render`] shows at its place.
//!   [`evaluate_calling`] runs it, then calls the function of the script's
//!   that is its program, as the layout's host calls `layout()`; the words
//!   that [`program_words`] gives are refused at the script's top level.
//! - [`Place`] is where a word's call stands, with the calls of the
//!   script's own functions that made it.
//! - [`read_parameters`] reads the parameters as `p()` gives them, as
//!   [`MessageValue`] and [`QuantityValue`], which `value_in` reads.
//! - [`Call`] and the refusals of an argument ([`described`], [`str_of`],
//!   [`bool_of`], [`strs`], [`Keywords`], [`known_keywords`],
//!   [`no_keywords`], [`nearest`]) are what a host's words read their calls
//!   by, so that every host words them alike.
//!
//! A host gives a script no clock, randomness, file or environment, so a
//! script is a function of its inputs, and bounds the depth of its calls
//! and the steps that it takes. The crate knows no circuit, schematic or
//! layout: each host's words and checks are its own.

#![deny(missing_docs)]

mod diagnostic;
mod place;
mod program;
mod reading;
mod run;
#[cfg(test)]
mod testing;
mod values;
mod words;

pub use diagnostic::Diagnostic;
pub use place::{Place, line_and_column};
pub use program::program_words;
pub use reading::{MessageReading, QuantityReading, Reading, read_parameters};
pub use run::{Host, MAX_STEPS, Script, evaluate, evaluate_calling, globals, steps_error};
pub use values::{MessageValue, QuantityValue};
pub use words::{
    Call, Keywords, bool_of, described, known_keywords, listed, nearest, no_keywords, str_of, strs,
};
