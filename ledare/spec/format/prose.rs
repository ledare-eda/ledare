//! Prose: a doc's or a reason's string written as a `"""` block, wrapped to
//! the lines' width, by the user's decision of 2026-11-19
//! (docs/bench_format.md, "Formatting"; decisions/specs.md, "A long prose
//! string is printed as a `"""` block, ..."). The prose strings are an
//! entry's `doc` and a spec's reasons, `no_dc_state`, `no_activity` and
//! `no_steering`; nothing else is, neither a name, a net, a label, a unit
//! nor a drawing.
//!
//! A block reads as its words: each line's indentation and trailing blanks
//! are dropped, and so are the blank lines before and after its text; within
//! a paragraph its line breaks and runs of blanks read as one space; a blank
//! line, or several, separates paragraphs, which the model holds apart by
//! `"\n\n"`. A blank is a space or a tab: any other character, a non-ASCII
//! space too, is a word's. A block holds no `\`, which the reader refuses.
//!
//! The printer writes a string as a block only where reading the block back
//! gives the string exactly, [`wrap_safe`], and where it doesn't fit on its
//! line or holds a paragraph break; else as one `"..."` string, however
//! long. So it never changes a string's value, and never refuses one.

use crate::print::{INDENT, WIDTH};

/// Whether `c` is a blank of a block: what separates its words and indents
/// its lines.
fn blank(c: char) -> bool {
    c == ' ' || c == '\t'
}

/// The value of a block whose text, between its quotes, is `written`: its
/// paragraphs, each its words joined by one space, joined by `"\n\n"`. Its
/// lines end at `\n`, `\r\n` and a `\r` alone, as a file's do.
pub(crate) fn read(written: &str) -> String {
    let written = written.replace("\r\n", "\n").replace('\r', "\n");
    let mut paragraphs: Vec<String> = Vec::new();
    let mut words: Vec<&str> = Vec::new();
    for line in written.split('\n') {
        let before = words.len();
        words.extend(line.split(blank).filter(|word| !word.is_empty()));
        if words.len() == before && !words.is_empty() {
            paragraphs.push(words.join(" "));
            words.clear();
        }
    }
    if !words.is_empty() {
        paragraphs.push(words.join(" "));
    }
    paragraphs.join("\n\n")
}

/// Whether `value` reads back from the block that [`block`] writes of it as
/// itself: its paragraphs, apart by exactly `"\n\n"`, each of words apart by
/// one space, none empty; and no word holds a `\`, which a block refuses,
/// whitespace, which a block reads as a blank or a line's end, or a control
/// character, which its `"..."` form escapes and a block would hold unseen;
/// nor does it hold `"""`, which would end the block. A space that isn't
/// ASCII's, as U+00A0 or U+3000, a block would keep, but one reads as a
/// space, so it stays in a `"..."` string, as every whitespace but a space
/// does.
pub(crate) fn wrap_safe(value: &str) -> bool {
    !value.contains("\"\"\"")
        && value.split("\n\n").all(|paragraph| {
            paragraph.split(' ').all(|word| {
                !word.is_empty()
                    && word
                        .chars()
                        .all(|c| c != '\\' && !c.is_whitespace() && !c.is_control())
            })
        })
}

/// `value`'s block at `indent`, after `prefix`, `doc = `, and before
/// `suffix`, `,`: `"""` after the prefix, each paragraph wrapped greedily at
/// its words one level deeper, each line with its indentation at most
/// [`WIDTH`] characters, but a word longer, which stands on a line of its
/// own; a blank line between paragraphs; and the closing `"""` on its own
/// line, at `indent`. Of a `value` that is [`wrap_safe`].
pub(crate) fn block(value: &str, indent: &str, prefix: &str, suffix: &str) -> Vec<String> {
    let inner = format!("{indent}{INDENT}");
    let room = WIDTH.saturating_sub(inner.chars().count());
    let mut lines = vec![format!("{indent}{prefix}\"\"\"")];
    for (index, paragraph) in value.split("\n\n").enumerate() {
        if index > 0 {
            lines.push(String::new());
        }
        let mut line = String::new();
        let mut width = 0;
        for word in paragraph.split(' ') {
            let length = word.chars().count();
            if width > 0 && width + 1 + length > room {
                lines.push(format!("{inner}{line}"));
                line.clear();
                width = 0;
            }
            if width > 0 {
                line.push(' ');
                width += 1;
            }
            line.push_str(word);
            width += length;
        }
        lines.push(format!("{inner}{line}"));
    }
    lines.push(format!("{indent}\"\"\"{suffix}"));
    lines
}

/// What a block of prose is, as the reader's refusals say.
const IS: &str =
    "a block of prose, \"\"\"...\"\"\", reads as its words, its paragraphs apart by blank lines";

/// What `what`, a string that isn't prose, a name, a net, a label or a
/// unit, is refused with where it is written triple-quoted.
pub(crate) fn not_prose(what: &str) -> String {
    format!(
        "{what} is a string, as \"...\": {IS}, which only a doc and a reason are, no_dc_state, no_activity and no_steering"
    )
}

/// What `what`, a doc or a reason, is refused with where it is written raw
/// and triple-quoted, as a drawing is.
pub(crate) fn raw(what: &str) -> String {
    format!(
        "{what} is prose, which r\"\"\"...\"\"\" doesn't write, a drawing's form, as it is: write \"\"\"...\"\"\", which {IS}, or \"...\", whose whitespace is exact"
    )
}

/// What `what`, a doc or a reason, written as a block, is refused with
/// where it holds `\`.
pub(crate) fn escaped(what: &str) -> String {
    format!(
        "a block of prose holds no `\\`, which a string reads as an escape: write {what} as \"...\", whose escapes are exact"
    )
}

/// `value`'s block as a hand might write it, untidy, of a `value` that is
/// [`wrap_safe`], which reads as `value`: in `"""`, `'''` or `u"""`; its text
/// on the opening line or below it, after blank lines; its lines indented
/// anyhow, by spaces and tabs, with blanks after them, a few words each,
/// which runs of blanks part, and ended by `\n` or `\r\n`; paragraphs apart
/// by several blank lines, some of blanks; and the closing quotes after its
/// last word or on a line of their own. Each choice is made of `value`
/// itself, so that a text repeats; the printer's tests write a model so
/// with every expression as its text (print.rs, `AS_WRITTEN`).
#[cfg(test)]
pub(crate) fn untidy(value: &str, indent: &str, prefix: &str, suffix: &str) -> Vec<String> {
    let mut seed = value.chars().fold(value.len() as u64, |seed, c| {
        seed.wrapping_mul(31) ^ c as u64
    });
    let mut next = |n: u64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % n
    };
    let single = next(3) == 0
        && !value.contains("'''")
        && !value.starts_with('\'')
        && !value.ends_with('\'');
    let quotes = if single { "'''" } else { "\"\"\"" };
    let opener = if next(5) == 0 {
        format!("u{quotes}")
    } else {
        quotes.to_string()
    };
    let close_on_text = next(2) == 0 && !value.ends_with(&quotes[..1]);
    const MARGINS: &[&str] = &["", " ", "\t", "        ", "  \t ", "                "];
    const GAPS: &[&str] = &[" ", "  ", "\t", " \t  "];
    const AFTER: &[&str] = &["", "", " ", "\t", "   "];
    // The text as one string, its line ends among it.
    let mut text = String::new();
    if next(2) == 0 {
        for _ in 0..next(3) {
            text.push_str(AFTER[next(5) as usize]);
            text.push('\n');
        }
        text.push_str(MARGINS[next(6) as usize]);
    }
    for (index, paragraph) in value.split("\n\n").enumerate() {
        if index > 0 {
            text.push_str(AFTER[next(5) as usize]);
            text.push('\n');
            for _ in 0..1 + next(3) {
                text.push_str(AFTER[next(5) as usize]);
                text.push_str(if next(4) == 0 { "\r\n" } else { "\n" });
            }
            text.push_str(MARGINS[next(6) as usize]);
        }
        let mut on_line = 0;
        let per_line = 1 + next(6);
        for (at, word) in paragraph.split(' ').enumerate() {
            if at > 0 {
                if on_line >= per_line {
                    text.push_str(AFTER[next(5) as usize]);
                    text.push_str(if next(4) == 0 { "\r\n" } else { "\n" });
                    text.push_str(MARGINS[next(6) as usize]);
                    on_line = 0;
                } else {
                    text.push_str(GAPS[next(4) as usize]);
                }
            }
            text.push_str(word);
            on_line += 1;
        }
    }
    if !close_on_text {
        for _ in 0..1 + next(3) {
            text.push_str(AFTER[next(5) as usize]);
            text.push('\n');
        }
        text.push_str(MARGINS[next(6) as usize]);
    }
    // The printer joins its lines by `\n`, so a line that ends in `\r` ends
    // in `\r\n`.
    format!("{indent}{prefix}{opener}{text}{quotes}{suffix}")
        .split('\n')
        .map(str::to_string)
        .collect()
}
