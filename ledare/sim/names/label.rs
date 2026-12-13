// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Escaped vector labels and Arrow column field names
//! (proposals/done/pdk_packages.md, "Ledare's names", user's decision 24),
//! a label's path written as a reference's, its parts joined by `/`
//! (proposals/done/names_and_terminals.md, "Vector labels").

use crate::identity::{NameError, Part, is_quantity, quantities};

/// What joins a label's path's parts: the references' "inside"
/// (`circuit_references::INSIDE`, ledare/circuit/references.rs). Stated here
/// rather than linked, as the solver's kernel links this crate and an edit
/// of the references' crate would then rerun every simulation;
/// `//ledare/sim/names:names_test` holds the two equal.
pub const SEPARATOR: char = '/';

/// Escapes one path component of a label: prefixes each `\`, `/`, `(`, `)`,
/// `[` or `]` with `\`. A dot is a part's own (`M1.d`, an extracted block's
/// `XX1.mid`) and isn't escaped.
#[must_use]
pub fn escape_component(component: &str) -> String {
    let mut out = String::with_capacity(component.len());
    for ch in component.chars() {
        if matches!(ch, '\\' | SEPARATOR | '(' | ')' | '[' | ']') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// Joins path components with [`SEPARATOR`], escaping each component with
/// [`escape_component`].
#[must_use]
pub fn format_path<S: AsRef<str>>(path: &[S]) -> String {
    let mut out = String::new();
    for (index, component) in path.iter().enumerate() {
        if index > 0 {
            out.push(SEPARATOR);
        }
        out.push_str(&escape_component(component.as_ref()));
    }
    out
}

/// Writes a vector's `(quantity, path)` identity as its single canonical
/// label:
///
/// - Any quantity without a path (`path.is_empty()`): `<quantity>`
/// - `voltage` with a path: `v(<escaped path>)`
/// - `current` with a path: `i(<escaped path>)`
/// - Any other quantity with a path: `<escaped path>[<quantity>]`
///
/// Readers construct labels through this function and compare them whole;
/// labels are never parsed back.
///
/// # Errors
///
/// Returns [`NameError`] if `quantity` is not a valid quantity name
/// ([`is_quantity`]), any path component is empty, or `quantity` is
/// `"voltage"` or `"current"` with an empty `path`.
pub fn label<S: AsRef<str>>(quantity: &str, path: &[S]) -> Result<String, NameError> {
    if !is_quantity(quantity) {
        return Err(NameError(format!(
            "quantity {quantity:?} must be non-empty lower-case ASCII letters, digits and `_`"
        )));
    }
    if let Some(index) = path.iter().position(|c| c.as_ref().is_empty()) {
        return Err(NameError(format!("vector path component {index} is empty")));
    }
    if path.is_empty() {
        if matches!(quantity, quantities::VOLTAGE | quantities::CURRENT) {
            return Err(NameError(format!(
                "a {quantity} vector's path must have at least one component"
            )));
        }
        return Ok(quantity.to_string());
    }
    let formatted = format_path(path);
    match quantity {
        quantities::VOLTAGE => Ok(format!("v({formatted})")),
        quantities::CURRENT => Ok(format!("i({formatted})")),
        _ => Ok(format!("{formatted}[{quantity}]")),
    }
}

/// The Arrow field name of a column for `vector_label` and optional complex
/// [`Part`]: `<label>` for a real plot, or `real(<label>)` / `imag(<label>)`
/// for a complex plot.
#[must_use]
pub fn field_name(vector_label: &str, part: Option<Part>) -> String {
    match part {
        None => vector_label.to_string(),
        Some(Part::Real) => format!("real({vector_label})"),
        Some(Part::Imaginary) => format!("imag({vector_label})"),
    }
}
