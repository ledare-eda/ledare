//! A drawing read from Ruff's syntax tree.

use ruff_python_ast::{Expr, StringFlags};
use ruff_text_size::{Ranged, TextRange};

/// A drawing's text as its file writes it, between its quotes, and its
/// range there, which is its value: its file's lines and columns are its
/// parser's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Written<'s> {
    /// The text between the quotes.
    pub text: &'s str,
    /// Where it stands in its file, in bytes.
    pub range: TextRange,
}

/// The drawing that `expr` of `source`, its file's text, writes: one
/// string, whose text is its value, without escapes, raw or holding no
/// `\`. Or why it isn't one, and where.
pub fn read<'s>(source: &'s str, expr: &Expr) -> Result<Written<'s>, (TextRange, &'static str)> {
    let Expr::StringLiteral(literal) = expr else {
        return Err((
            expr.range(),
            "a drawing is a string, as \"\"\"...\"\"\" over its lines",
        ));
    };
    if literal.value.is_implicit_concatenated() {
        return Err((
            literal.range,
            "strings written side by side: a drawing is one string",
        ));
    }
    let part = literal.value.iter().next().expect("a string has a part");
    let range = TextRange::new(
        part.range.start() + part.flags.opener_len(),
        part.range.end() - part.flags.quote_len(),
    );
    let text = &source[range];
    if !part.flags.prefix().is_raw() && text.contains('\\') {
        return Err((
            part.range,
            "a drawing holds `\\`, which a string reads as an escape: write it raw, r\"\"\"...\"\"\"",
        ));
    }
    Ok(Written { text, range })
}
