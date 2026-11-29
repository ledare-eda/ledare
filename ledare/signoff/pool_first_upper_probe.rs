// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The crate's upper case of a str's first character (`first_upper`), for
//! pool_first_upper_test.py, which holds it to the interpreter's `str.upper`
//! of every non-surrogate code point, so that an upgrade of Rust's Unicode
//! or of Python's that moves one fails there. A test's program alone, which
//! no action runs.
//!
//!     pool_first_upper_probe   each line of stdin a str's code points, in
//!                              hex, apart by spaces (empty line for "");
//!                              each line of stdout `first_upper`'s, alike

use std::io::{self, BufRead, BufWriter, Write};

fn main() {
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    for line in io::stdin().lock().lines() {
        let line = line.expect("stdin");
        let text: String = line
            .split_whitespace()
            .map(|word| {
                let point = u32::from_str_radix(word, 16).expect("a code point in hex");
                char::from_u32(point).expect("a Unicode scalar value")
            })
            .collect();
        let upper = pool_reading::first_upper(&text);
        let mut chars = upper.chars();
        if let Some(first) = chars.next() {
            write!(out, "{:x}", u32::from(first)).expect("stdout");
            for c in chars {
                write!(out, " {:x}", u32::from(c)).expect("stdout");
            }
        }
        writeln!(out).expect("stdout");
    }
}
