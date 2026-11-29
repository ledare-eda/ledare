// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Leading Python comments shared by Stick, drawn schematics, benches and specs.

const LINE_WHITESPACE: [char; 5] = [' ', '\t', '\x0c', '\n', '\r'];

/// Whether a model entry is one comment line's body in canonical form.
pub fn is_file_comment_line(body: &str) -> bool {
    !body.contains(['\n', '\r']) && !body.ends_with(LINE_WHITESPACE)
}

/// Reads the leading comment lines and the byte offset where they and the
/// leading blank lines end. Each stored line omits its '#' marker, one
/// optional space after the marker, and trailing horizontal whitespace.
/// Readers use that offset to diagnose comment tokens elsewhere in the file.
pub fn read_file_comment(text: &str) -> (Vec<String>, usize) {
    let source = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut end = text.len() - source.len();
    let mut comment = Vec::new();
    for line in source.split_inclusive(['\n', '\r']) {
        let content = line.trim_matches(LINE_WHITESPACE);
        if let Some(body) = content.strip_prefix('#') {
            comment.push(body.strip_prefix(' ').unwrap_or(body).to_owned());
        } else if !content.is_empty() {
            break;
        }
        end += line.len();
    }
    (comment, end)
}

/// The canonical file text, with '#' for an empty comment line and '# '
/// before a nonempty one, without wrapping. A blank line follows the comment.
pub fn with_file_comment(comment: &[String], body: String) -> String {
    if comment.is_empty() {
        return body;
    }
    let mut text = String::with_capacity(body.len());
    for line in comment {
        text.push('#');
        if !line.is_empty() {
            text.push(' ');
            text.push_str(line);
        }
        text.push('\n');
    }
    text.push('\n');
    text.push_str(&body);
    text
}
