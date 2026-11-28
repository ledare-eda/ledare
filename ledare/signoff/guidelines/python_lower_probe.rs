//! The crate's lower case of a str (`python_lower`) and its tables of
//! Python's Unicode (`casing`), for python_lower_test.py, which holds them to
//! the interpreter's `str.lower` of every code point, so that an upgrade of
//! Rust's Unicode or of Python's that moves one fails there. A test's
//! program alone, which no action runs.
//!
//!     python_lower_probe          each line of stdin a str's code points,
//!                                 in hex, apart by spaces; each line of
//!                                 stdout its lower case's, alike
//!     python_lower_probe casing   the case-ignorable characters' ranges,
//!                                 `ignorable <first> <last>`, and the cased
//!                                 ones', `cased <first> <last>`, in hex

use std::io::{self, BufRead, BufWriter, Write};

/// The bytes of `points` as the crate reads a str: UTF-8, a lone
/// surrogate's three bytes as surrogatepass writes them.
fn encoded(points: &[u32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(points.len() * 4);
    for &p in points {
        match char::from_u32(p) {
            Some(c) => bytes.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes()),
            None => bytes.extend([
                0xE0 | (p >> 12) as u8,
                0x80 | ((p >> 6) & 0x3F) as u8,
                0x80 | (p & 0x3F) as u8,
            ]),
        }
    }
    bytes
}

fn main() {
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    if std::env::args().nth(1).as_deref() == Some("casing") {
        let (ignorable, cased) = guidelines::casing();
        for (name, ranges) in [("ignorable", ignorable), ("cased", cased)] {
            for (first, last) in ranges {
                writeln!(out, "{name} {first:x} {last:x}").expect("stdout");
            }
        }
        return;
    }
    for line in io::stdin().lock().lines() {
        let line = line.expect("stdin");
        let points: Vec<u32> = line
            .split_whitespace()
            .map(|word| u32::from_str_radix(word, 16).expect("a code point in hex"))
            .collect();
        let lowered = listing::code_points(&guidelines::python_lower(&encoded(&points)));
        let words: Vec<String> = lowered.iter().map(|p| format!("{p:x}")).collect();
        writeln!(out, "{}", words.join(" ")).expect("stdout");
    }
}
