// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A name's and a net's form, the host's rule as words.rs had it, so that
//! nothing that a script may state changed when it moved here. Validation
//! has another rule, which takes a name with one final newline, as Python's
//! `$` does (ledare/circuit/names.rs); the vocabulary doesn't use it.

use std::fmt;

/// The form of a part's and a port's name, as a refusal words it.
pub const NAME_FORM: &str = "a letter or `_`, then letters, digits and `_`";

/// The form of a net's name, as a refusal words it.
pub const NET_FORM: &str = "a letter or `_`, then letters, digits, `_`, `.`, `[` and `]`";

/// Whether `name` is a part's or a port's name: a letter or `_`, then
/// letters, digits and `_` (`_NAME` in ledare/schematic/schematic.py).
fn is_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Whether `name` is a net's name: a letter or `_`, then letters, digits,
/// `_`, `.`, `[` and `]` (`_NET` in ledare/circuit/validate.py).
fn is_net(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '[' | ']'))
}

/// A name refused for its form: "`3a` is no part's name: a letter or `_`,
/// then letters, digits and `_`".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotOfItsForm {
    /// The name as given.
    pub name: String,
    /// What it was to be: `part's name`, `port's name` or `net's name`.
    pub what: &'static str,
    /// Its form: [`NAME_FORM`] or [`NET_FORM`].
    pub form: &'static str,
}

impl fmt::Display for NotOfItsForm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` is no {}: {}", self.name, self.what, self.form)
    }
}

impl std::error::Error for NotOfItsForm {}

/// A part's or a port's name, of its form.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Name(String);

impl Name {
    /// `name` as a part's name, or the refusal of its form.
    pub fn part(name: &str) -> Result<Name, NotOfItsForm> {
        Name::of(name, "part's name")
    }

    /// `name` as a port's name, or the refusal of its form.
    pub fn port(name: &str) -> Result<Name, NotOfItsForm> {
        Name::of(name, "port's name")
    }

    fn of(name: &str, what: &'static str) -> Result<Name, NotOfItsForm> {
        if !is_name(name) {
            return Err(NotOfItsForm {
                name: name.to_string(),
                what,
                form: NAME_FORM,
            });
        }
        Ok(Name(name.to_string()))
    }

    /// The name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<Name> for String {
    fn from(name: Name) -> String {
        name.0
    }
}

/// A net's name, of its form.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Net(String);

impl Net {
    /// `name` as a net's name, or the refusal of its form.
    pub fn new(name: &str) -> Result<Net, NotOfItsForm> {
        if !is_net(name) {
            return Err(NotOfItsForm {
                name: name.to_string(),
                what: "net's name",
                form: NET_FORM,
            });
        }
        Ok(Net(name.to_string()))
    }

    /// The net's name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<Net> for String {
    fn from(net: Net) -> String {
        net.0
    }
}

#[cfg(test)]
#[path = "names_tests.rs"]
mod tests;
