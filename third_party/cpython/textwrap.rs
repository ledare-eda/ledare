// SPDX-License-Identifier: PSF-2.0
// SPDX-FileCopyrightText: Copyright (c) 2001 Python Software Foundation
// SPDX-FileCopyrightText: Copyright (C) 1999-2001 Gregory P. Ward
// SPDX-FileCopyrightText: Copyright (C) 2002, 2003 Python Software Foundation

//! `fill` is derived from CPython 3.12's Lib/textwrap.py
//! (`TextWrapper._munge_whitespace`, `_split`, `_wrap_chunks`,
//! `_handle_long_word`), Copyright (C) 1999-2001 Gregory P. Ward,
//! Copyright (C) 2002, 2003 Python Software Foundation, as the file says,
//! and Copyright (c) 2001 Python Software Foundation; All Rights Reserved;
//! under the PSF License Agreement, as third_party/licenses/README.md says.

/// The width that the summary wraps its lines to, and their indents.
const WIDTH: usize = 79;
const INITIAL_INDENT: &str = "  ";
const SUBSEQUENT_INDENT: &str = "    ";

/// `text` wrapped as Python's `textwrap.fill(text, width=79,
/// initial_indent="  ", subsequent_indent="    ", break_on_hyphens=False)`
/// wraps it: tabs expanded to columns of 8 and each of "\t\n\x0b\x0c\r "
/// made a space; split into runs of spaces and runs of the rest; and those
/// put on lines of at most 79 characters with their indent, a run longer
/// than a line broken, a run of Python's spaces (`str.strip`) dropped at a
/// line's end and at the start of every line but the first. Lengths are
/// in characters, as Python's are in code points.
pub fn fill(text: &str, is_space: fn(char) -> bool) -> String {
    let mut munged: Vec<char> = Vec::with_capacity(text.len());
    let mut column = 0;
    for c in text.chars() {
        match c {
            '\t' => {
                let spaces = 8 - column % 8;
                munged.extend(std::iter::repeat_n(' ', spaces));
                column += spaces;
            }
            '\n' | '\r' => {
                munged.push(' ');
                column = 0;
            }
            '\x0b' | '\x0c' => {
                munged.push(' ');
                column += 1;
            }
            c => {
                munged.push(c);
                column += 1;
            }
        }
    }
    let mut chunks: Vec<Vec<char>> = Vec::new();
    for c in munged {
        match chunks.last_mut() {
            Some(chunk) if (chunk[0] == ' ') == (c == ' ') => chunk.push(c),
            _ => chunks.push(vec![c]),
        }
    }
    let blank = |chunk: &[char]| chunk.iter().all(|&c| is_space(c));
    chunks.reverse();
    let mut lines: Vec<String> = Vec::new();
    while !chunks.is_empty() {
        let mut line: Vec<Vec<char>> = Vec::new();
        let mut length = 0;
        let indent = if lines.is_empty() {
            INITIAL_INDENT
        } else {
            SUBSEQUENT_INDENT
        };
        let width = WIDTH - indent.len();
        if !lines.is_empty() && chunks.last().is_some_and(|c| blank(c)) {
            chunks.pop();
        }
        while let Some(chunk) = chunks.last() {
            if length + chunk.len() > width {
                break;
            }
            length += chunk.len();
            line.push(chunks.pop().expect("a chunk"));
        }
        if let Some(mut chunk) = chunks.pop_if(|c| c.len() > width) {
            // A run too long for any line, broken where this one ends.
            let rest = chunk.split_off(width - length);
            line.push(chunk);
            chunks.push(rest);
        }
        if line.last().is_some_and(|c| blank(c)) {
            line.pop();
        }
        if !line.is_empty() {
            let mut text = indent.to_string();
            text.extend(line.iter().flatten());
            lines.push(text);
        }
    }
    lines.join("\n")
}
