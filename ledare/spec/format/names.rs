//! The rules of the model's names and of a fixture's parameters'
//! dimensions, which the reader holds a file to and the checker holds any
//! model to, as a GUI edits the proto without a file: one statement of each
//! rule, and of its words, for both.

use quantity::evaluator::FUNCTIONS;
use quantity_from_python::{CONVERT, QUANTITY};

use crate::expression::STATISTICS;

/// The kinds of name that a key of the model takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A fixture, a measurement, a test, a DC state, an activity.
    Name,
    /// A fixture's parameter or a test's measure, which expressions read.
    Scoped,
    /// An element of a drawing.
    Element,
}

/// The names that nothing else may take, as a fixture's parameter or a
/// test's measure: the scopes of expressions, and the functions.
fn reserved(name: &str) -> bool {
    [
        "condition",
        "parameters",
        "requirements",
        "layout",
        "process",
        "bench",
        "pi",
        QUANTITY,
        CONVERT,
    ]
    .contains(&name)
        || FUNCTIONS.contains(&name)
        || STATISTICS.iter().any(|statistic| statistic.name == name)
}

/// Whether `name` is a name of the format's: a lower-case letter, then
/// lower-case letters, digits and underscores.
pub fn is_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Whether `name` is an element's name in a drawing (docs/schematic_syntax.md,
/// "Elements"): an upper-case letter, then upper-case letters and digits.
pub fn is_element_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_uppercase())
        && chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

/// Why `name` can't be a key of `what`, of `key`'s kind, if it can't.
pub fn refusal(name: &str, what: &str, key: Key) -> Option<String> {
    let valid = match key {
        Key::Name | Key::Scoped => is_name(name),
        Key::Element => is_element_name(name),
    };
    if !valid {
        let form = match key {
            Key::Name | Key::Scoped => {
                "a lower-case letter, then lower-case letters, digits and underscores, as \"follower\""
            }
            Key::Element => {
                "an element's name in the drawing: an upper-case letter, then upper-case letters and digits, as \"VDD\""
            }
        };
        return Some(format!("{name:?} is no name of {what}: a name is {form}"));
    }
    if key == Key::Scoped && reserved(name) {
        return Some(format!(
            "{name} is reserved, as the expressions read it: name it otherwise"
        ));
    }
    None
}

/// What a second key of one name in `what` is.
pub fn twice(what: &str, name: &str) -> String {
    format!("{what} has {name} twice")
}

/// What a second keyword of one name in a call is: a type's parameter, a
/// fixture's binding.
pub fn given_twice(name: &str) -> String {
    format!("{name} is given twice")
}

/// What a temperature and a supply of a condition are, as their refusals
/// name them.
pub const TEMPERATURE: &str = "a temperature, in degC,";
pub const SUPPLY: &str = "a supply, a fraction of the nominal one,";

/// Why `value`, `what` (`TEMPERATURE`, `SUPPLY`), can't be one, if it can't:
/// a number is finite.
pub fn number_refusal(value: f64, what: &str) -> Option<String> {
    (!value.is_finite()).then(|| not_a_number(what))
}

/// What `what` is, where something else stands for it.
pub fn not_a_number(what: &str) -> String {
    format!("{what} is a number, as 27 or 0.9")
}

/// Why a test can't be named `name`, beside `refusal`'s: its reports add
/// `test_`.
pub fn test_refusal(name: &str) -> Option<String> {
    name.strip_prefix("test_")
        .map(|rest| format!("a test is named without test_, which its reports add: \"{rest}\""))
}

/// Why `dimension` can't be a fixture's parameter's, if it can't: one that
/// its elements' values are checked in, so not `any`, and no level.
pub fn dimension_refusal(dimension: &str) -> Option<String> {
    let why = if dimension == quantity::ANY {
        "a fixture's parameter states its dimension, which its elements' values are checked in"
            .to_string()
    } else {
        match quantity::check_dimension(dimension) {
            Ok(()) => return None,
            Err(error) => error.to_string(),
        }
    };
    Some(format!("{dimension:?} is no dimension: {why}"))
}

/// The least number of Monte Carlo samples, which a statistic of their
/// spread needs.
pub const LEAST_SAMPLES: u32 = 2;
