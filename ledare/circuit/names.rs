// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The names that validation takes (the crate `circuit_names`, which the
//! crate `circuit` gives as its `names`): validate.py's `_NAME`, `_MODULE`
//! and `_NET` as `re.match` reads them, whose `$` matches at the end and before
//! a final `\n` too, so that `"M1\n"` is a name. Their classes are ASCII.

/// `name` without one final `\n`, where `$` also matches.
fn before_end(name: &str) -> &str {
    name.strip_suffix('\n').unwrap_or(name)
}

/// Whether `name`'s first character is of `first` and its others of
/// `rest`, before the end that `$` matches.
fn matches(name: &str, first: fn(char) -> bool, rest: fn(char) -> bool) -> bool {
    let mut chars = before_end(name).chars();
    chars.next().is_some_and(first) && chars.all(rest)
}

fn letter_or_underscore(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

fn word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Whether `c` is a character of a name past its first, `[A-Za-z0-9_]`, of
/// which a device's or an instance's name is, and a net's but for its dots
/// and brackets.
pub fn is_name_character(c: char) -> bool {
    word(c)
}

/// Whether `name` is a module's, an instance's or a device's name,
/// `^[A-Za-z_][A-Za-z0-9_]*$`: an identifier that is also SPICE's.
pub fn is_name(name: &str) -> bool {
    matches(name, letter_or_underscore, word)
}

/// Whether `name` is a module's name, `^[A-Za-z][A-Za-z0-9_]*$`, which
/// starts with a letter, as it names a layout's cell.
pub fn is_module_name(name: &str) -> bool {
    matches(name, |c| c.is_ascii_alphabetic(), word)
}

/// Whether `name` is a net's name, `^[A-Za-z_][A-Za-z0-9_.\[\]]*$`, which
/// may also hold dots and brackets: "M1.d", "d[3]".
pub fn is_net_name(name: &str) -> bool {
    matches(name, letter_or_underscore, |c| {
        word(c) || matches!(c, '.' | '[' | ']')
    })
}

/// A part of a name in the natural order of names, as the matching test
/// orders them (matching_rules.py's `natural`) and the sign-off checks
/// their items (their `_natural`s): its letters before its numbers, its
/// numbers by their value. Its numbers are runs of ASCII digits, where
/// Python's `\d` reads every decimal digit: the names that validation takes
/// are ASCII.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum NamePart {
    /// A run of letters and other characters.
    Text(String),
    /// A run of digits, without their leading zeros, by their count first,
    /// so that two numbers are in the order of their values.
    Number(usize, String),
}

/// `name`'s key in the natural order of names: M9 before M10, and "M01"
/// as "M1".
pub fn natural(name: &str) -> Vec<NamePart> {
    let mut parts = Vec::new();
    let mut run = String::new();
    let mut digits = false;
    for c in name.chars() {
        let digit = c.is_ascii_digit();
        if digit != digits && !run.is_empty() {
            let part = std::mem::take(&mut run);
            parts.push(if digits {
                let value = part.trim_start_matches('0').to_string();
                NamePart::Number(value.len(), value)
            } else {
                NamePart::Text(part)
            });
        }
        digits = digit;
        run.push(c);
    }
    if !run.is_empty() {
        parts.push(if digits {
            let value = run.trim_start_matches('0').to_string();
            NamePart::Number(value.len(), value)
        } else {
            NamePart::Text(run)
        });
    }
    parts
}

#[cfg(test)]
#[path = "names_tests.rs"]
mod tests;

/// `names` in their natural order (`natural`), and of names that number
/// alike, as `M007` and `M7`, in the order of their bytes: one order of
/// every order that they come in, as a matched group's members are named,
/// "M007+M7+M9+M10", by every check and report that names one.
pub fn in_order<S: AsRef<str>>(names: &[S]) -> Vec<&str> {
    let mut keyed: Vec<(Vec<NamePart>, &str)> = names
        .iter()
        .map(|name| (natural(name.as_ref()), name.as_ref()))
        .collect();
    keyed.sort();
    keyed.into_iter().map(|(_, name)| name).collect()
}
