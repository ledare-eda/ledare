// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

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
//!   that is its program, as the layout's host calls `layout()`, or another
//!   that the host calls alone, as a subcell's; the words that
//!   [`program_words`] gives are refused at the script's top level.
//!   [`defined`] gives the functions that the script's top level defines by
//!   a `def` of its own, with their parameters ([`Parameter`]), and
//!   [`function_of`] tells a value that a word is given as a function, one
//!   of those or another ([`Function`]), by its identity, never by its name
//!   alone. [`evaluate_call`] runs it, then calls a function of the
//!   script's own with the arguments of a call that the script made of it
//!   in another run ([`Calling`]), plain values ([`Plain`]) that bind to its
//!   parameters by Starlark's rules ([`bind`]), its defaults' values
//!   ([`defaults`]) among them, as the layout's host calls a
//!   subcell's function with the arguments that `subcell` was given.
//! - [`Place`] is where a word's call stands, with the calls of the
//!   script's own functions that made it.
//! - [`read_parameters`] reads the parameters as `p()` gives them, as
//!   [`MessageValue`] and [`QuantityValue`], which `value_in` reads.
//! - [`ReferenceValue`] is a reference to a circuit's object, `net("tail")`,
//!   which a host's word of its kind makes by [`reference_word`], and its
//!   other words take by [`reference_of`] and [`references_of`]. A script's
//!   comparison of one with a str is an error.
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

mod calls;
mod diagnostic;
mod place;
mod program;
mod reading;
mod references;
mod run;
#[cfg(test)]
mod testing;
mod values;
mod words;

pub use calls::{Bound, Calling, Given, PLAIN, Parameter, Plain, bind, defaults};
pub use diagnostic::Diagnostic;
pub use place::{Place, line_and_column};
pub use program::program_words;
pub use reading::{MessageReading, QuantityReading, Reading, read_parameters};
pub use references::{
    Circuit, Field, Record, ReferenceValue, pin_refused, record_value, reference_of,
    reference_word, references_of, spelled,
};
pub use run::{
    Defined, Function, Host, MAX_STEPS, Script, defined, evaluate, evaluate_call,
    evaluate_call_with_return, evaluate_calling, evaluate_calling_with_return, function_of,
    globals, steps_error,
};
pub use values::{MessageValue, QuantityValue};
pub use words::{
    Call, Keywords, bool_of, described, known_keywords, listed, nearest, no_keywords, str_of, strs,
};
