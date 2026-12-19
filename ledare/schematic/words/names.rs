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
    /// What it was to be: `part's name`, `port's name`, `port group's name` or `net's name`.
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

    /// `name` as a port group's name, or the refusal of its form.
    pub fn port_group(name: &str) -> Result<Name, NotOfItsForm> {
        Name::of(name, "port group's name")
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

/// Why a block's net `net` is refused where its first name, before its
/// first `.`, is one that Magic's extraction gives a device, `X` and a
/// number as Magic prints it, without a leading zero, in any case, as `x2`
/// and `X1.y` begin, and not `x01`: "begins with `x2`, ...".
/// The extraction names a net's nodes `<net>.t0`, `<net>.n1`, which ngspice
/// reads as nodes inside the device of that name. Validation refuses it
/// alike (ledare/circuit/validate.rs, `extracted_device_name`).
pub fn extracted_device_name(net: &str) -> Option<String> {
    let first = net.split('.').next().unwrap_or_default();
    let mut chars = first.chars();
    let x = chars.next().is_some_and(|c| c.eq_ignore_ascii_case(&'x'));
    let digits = chars.as_str();
    let number = !digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_digit())
        && (digits == "0" || !digits.starts_with('0'));
    (x && number).then(|| {
        format!(
            "begins with `{first}`, a name that the extraction gives a device (X0, X1, ...): \
             ngspice would read the net's extracted nodes (`{net}.t0`, ...) as nodes inside \
             that device"
        )
    })
}

#[cfg(test)]
#[path = "names_tests.rs"]
mod tests;
