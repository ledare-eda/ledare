//! The names that validation takes: validate.py's `_NAME`, `_MODULE` and
//! `_NET` as `re.match` reads them, whose `$` matches at the end and before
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

#[cfg(test)]
#[path = "names_tests.rs"]
mod tests;
