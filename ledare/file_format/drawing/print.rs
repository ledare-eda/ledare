//! A drawing as a printer writes it, and whether a file can.

/// What a drawing that no file can hold as it is, a model's, is refused
/// with: one that ends both `r"""` and `r'''` early, or that ends in a `\`
/// that would escape the closing quote.
pub const UNQUOTABLE: &str = "a drawing that no raw triple-quoted string, r\"\"\"...\"\"\" or r'''...''', holds as it is, as it would end each early: a file can't write it";

/// Whether `text` stands as it is in a raw string between three of
/// `quote`, as Python's lexer reads one: where three of `quote` don't end it
/// early, and its last character, unless a `\` escapes it, is neither a
/// `\`, which would escape the first closing quote, nor `quote`, which
/// would close it with the first two.
pub fn holds(text: &str, quote: char) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' {
            if i + 1 == chars.len() {
                return false;
            }
            i += 2;
            continue;
        }
        if chars[i] == quote
            && (i + 1 == chars.len() || (chars[i + 1] == quote && chars.get(i + 2) == Some(&quote)))
        {
            return false;
        }
        i += 1;
    }
    true
}

/// Whether a file can write `text` as a drawing, as it is, in a raw
/// triple-quoted string of either quote; where it can't, [`UNQUOTABLE`]
/// says why.
pub fn quotable(text: &str) -> bool {
    holds(text, '"') || holds(text, '\'')
}

/// A drawing as it is, raw and triple-quoted, so that its lines and columns
/// are the file's: `r"""..."""`, or `r'''...'''` where it would end the
/// first early. A drawing that neither holds no file can write, which a
/// format refuses of a model ([`quotable`]).
pub fn print(text: &str) -> String {
    let quotes = if !holds(text, '"') && holds(text, '\'') {
        "'''"
    } else {
        "\"\"\""
    };
    format!("r{quotes}{text}{quotes}")
}
