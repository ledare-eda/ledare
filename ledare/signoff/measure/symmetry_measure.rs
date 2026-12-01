// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The crate `symmetry_measure`: the symmetry test's calibration in Rust
//! (proposals/done/measurement_api.md, step 7, 7d), on the crate
//! `signoff_measure`'s testbenches, readers and hooks and the crate
//! `signoff_prepared`'s stages, which the planner and the readings' writer
//! of a block's symmetry pool link (//ledare/signoff/symmetry:plan_rust and
//! :read_rust):
//!
//! - the calibration's plan and its stages, as
//!   ledare/signoff/symmetry/calibration.py's `plan` and `_CalibrationBench`
//!   planned them (`symmetry_plan`), a measurement of a pool's stages
//!   (`signoff_prepared::Measurement`), each session held to what it read
//!   back of Ledare's estimate of each finger's stress;
//! - the readings that the check's report reads, the calibration reduced
//!   (`symmetry_readings`, read.py's `written`).
//!
//! A crate of its own beside `signoff_measure`, which it links, so that the
//! electromigration and channels' planners and this one are built and
//! reviewed apart. Each refusal is the Python's, by its class and its words
//! (`signoff_prepared::Fault`).

pub mod symmetry_plan;
pub mod symmetry_readings;

#[cfg(test)]
mod symmetry_physics_tests;
#[cfg(test)]
mod symmetry_testing;

pub use signoff_prepared::Fault;
use signoff_readings::{Class, Raised};

/// A Python error of `class`, of `words`.
pub(crate) fn raised(class: Class, words: impl Into<String>) -> Fault {
    Fault::Raised(Raised::new(class, words))
}

/// What the symmetry crate raised, its class by the name that a traceback
/// gives it, as the sign-off crates raise it: an `OSError` the system's,
/// a `KeyError` of the key whose repr its words are, and a class that it
/// doesn't raise a `RuntimeError` naming it.
pub fn of_symmetry(raised: signoff_symmetry::Raised) -> Fault {
    let class = match raised.class.as_str() {
        "ValueError" => Class::ValueError,
        "IndexError" => Class::IndexError,
        "MemoryError" => Class::MemoryError,
        "RecursionError" => Class::RecursionError,
        "RuntimeError" => Class::RuntimeError,
        "ZeroDivisionError" => Class::ZeroDivisionError,
        "ledare.circuit.external_spice.SpiceError" => Class::SpiceError,
        "ledare.circuit.symmetry.SymmetryError" => Class::SymmetryError,
        "ledare.signoff.symmetry.mirror.MirrorError" => Class::MirrorError,
        "OSError" => return Fault::Io(raised.words),
        "KeyError" => return key_error(raised.words),
        other => {
            return Fault::Raised(Raised::new(
                Class::RuntimeError,
                format!("{other}: {}", raised.words),
            ));
        }
    };
    Fault::Raised(Raised::new(class, raised.words))
}

/// A `KeyError` whose words, `str` of it, are `shown`, its key's repr: of a
/// str's key the str, which `Raised` shows by its repr, else `shown`.
fn key_error(shown: String) -> Fault {
    let inner = shown
        .strip_prefix('\'')
        .and_then(|rest| rest.strip_suffix('\''))
        .filter(|inner| ledare_literals::quoted(inner) == shown);
    let key = inner.map_or(shown.clone(), str::to_string);
    Fault::Raised(Raised::key(&key))
}
