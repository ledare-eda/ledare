// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A name as Python reads one, which Ruff's parser reads a stick diagram's
//! labels by: what a front end that has no parser of Python's takes as a
//! label's name, so that its names and a diagram's are one set.

use unicode_normalization::UnicodeNormalization;

/// Python's keywords, which no name is; its soft keywords (`match`, `case`,
/// `type`, `_`) are names.
const KEYWORDS: [&str; 35] = [
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue",
    "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import",
    "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while",
    "with", "yield",
];

/// Whether `text` is a Unicode identifier: `_` or an `XID_Start` character,
/// followed by `XID_Continue` characters.
pub fn is_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|c| c == '_' || unicode_ident::is_xid_start(c))
        && chars.all(unicode_ident::is_xid_continue)
}

/// Whether `text` is a name as Python reads one, in its canonical form: an
/// identifier (`is_identifier`); in Unicode's normal form NFKC, as Python
/// normalizes an identifier that it reads, so that `ﬁx`, which it reads as
/// `fix`, is none; and no keyword. A stick diagram's label is one, as Ruff's
/// parser reads it.
pub fn is_name(text: &str) -> bool {
    is_identifier(text) && text.nfkc().eq(text.chars()) && !KEYWORDS.contains(&text)
}

#[cfg(test)]
#[path = "name_tests.rs"]
mod tests;
