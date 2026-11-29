// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A command line written to a file, a word a line: `written_line <path>
//! <word>...`. A subcell level's template runs it beside each subcell's
//! drawing, on the drawing's own words, so that the layout's comparison
//! of the drawing program with the Python reads the line that the drawing
//! ran (ledare/layout/layout.bzl, `_subcells_level`; proposals/done/
//! layout_in_rust.md, step 7). Each word is written as its bytes are, and
//! no word of a command line holds a newline.

use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut words = std::env::args_os().skip(1);
    let Some(path) = words.next() else {
        eprintln!("written_line: give the file to write, then the words");
        return ExitCode::from(2);
    };
    let words: Vec<OsString> = words.collect();
    let mut text = Vec::new();
    for word in &words {
        if word.as_bytes().contains(&b'\n') {
            eprintln!(
                "written_line: a word holds a newline: {}",
                word.to_string_lossy()
            );
            return ExitCode::from(2);
        }
        text.extend_from_slice(word.as_bytes());
        text.push(b'\n');
    }
    match std::fs::write(&path, text) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("written_line: {}: {error}", path.to_string_lossy());
            ExitCode::from(1)
        }
    }
}
