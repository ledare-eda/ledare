//! The rules of the model's names, of a fixture's parameters' dimensions
//! and of a doc, which the reader holds a file to and the checker holds any
//! model to, as a GUI edits the proto without a file: one statement of each
//! rule, and of its words, for both.
//!
//! A name is the file's own, and no word of the format's can be one: a word
//! stands before `(`, always with its brackets, a keyword before `=`, and a
//! bare name is one that the file binds (docs/stick_format.md, "Words,
//! keywords and names"). So a measure may be named `layout` or `max`, and
//! no name is reserved.

/// The kinds of name that a key of the model takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A fixture, a measurement, a test, a DC state, an activity, a
    /// fixture's parameter, a test's measure.
    Name,
    /// An element of a drawing.
    Element,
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
        Key::Name => is_name(name),
        Key::Element => is_element_name(name),
    };
    if !valid {
        let form = match key {
            Key::Name => {
                "a lower-case letter, then lower-case letters, digits and underscores, as \"follower\""
            }
            Key::Element => {
                "an element's name in the drawing: an upper-case letter, then upper-case letters and digits, as \"VDD\""
            }
        };
        return Some(format!("{name:?} is no name of {what}: a name is {form}"));
    }
    None
}

/// The keyword of an entry's doc: free text that describes it, literal,
/// kept and shown, without meaning, and its last keyword.
pub const DOC: &str = "doc";

/// The keyword of an instance's own condition, `at = pvt(...)`.
pub const AT: &str = "at";

/// The keywords that an instance's call takes as the format's, beside its
/// type's parameters, each with what it gives: so that no field of a type's
/// parameters may be named so, which an instance couldn't set
/// (`Schema::new`).
pub const INSTANCE: &[(&str, &str)] = &[
    (AT, "its own condition, at = pvt(...)"),
    (DOC, "its doc, doc = \"...\""),
];

/// What a doc is, as its refusals say.
pub const DOC_IS: &str = "a doc describes its entry, which a reader of the file, or a GUI that edits it, shows beside it";

/// Why `doc`, written on an entry, can't be its doc, if it can't: it is
/// blank. A model's empty one is none, as it leaves the field unset.
pub fn doc_refusal(doc: &str) -> Option<String> {
    doc.trim()
        .is_empty()
        .then(|| format!("a blank doc: {DOC_IS}: write it, or leave doc out"))
}

/// What the form of an earlier version of the format is now written as:
/// each name that an expression read as a scope, by the word that reads it,
/// with its brackets.
pub const RENAMED: &[(&str, &str)] = &[
    ("parameters", "p()"),
    ("requirements", "r()"),
    ("condition", "condition()"),
    ("layout", "layout()"),
    ("process", "process()"),
    ("p", "p()"),
    ("r", "r()"),
];

/// What a second key of one name in `what` is.
pub fn twice(what: &str, name: &str) -> String {
    format!("{what} has {name} twice")
}

/// What a second keyword of one name in a call is: a type's parameter, a
/// fixture's binding.
pub fn given_twice(name: &str) -> String {
    format!("{name} is given twice")
}

/// What an instance's condition that changes nothing is refused with.
pub const PVT_EMPTY: &str = "pvt(...) changes the corner, the temperature or the supply: give one";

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
