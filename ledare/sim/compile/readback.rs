// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Deck-writing side of stress read-back (port of `ledare/sim/readback.py`'s
//! `PARAMETERS`, `NEGATED`, `Shown.written`, `tags`, and `named`). The
//! reading/checking side stays untouched in `ledare/spec/runner/readback.rs`.

use python_format::repr;
use session_buffa_proto::ledare::sim::Output;

/// BSIM4 instance parameters read back from ngspice (`readback.py`'s
/// `PARAMETERS`).
pub const PARAMETERS: [&str; 7] = ["w", "l", "sa", "sb", "nf", "delvto", "mulu0"];

/// Suffix of the tag of a sample's read-back with every dealt value negated
/// (`readback.py`'s `NEGATED`).
pub const NEGATED: &str = "n";

/// A read-back's lines of a deck and the outputs that they write
/// (`readback.py`'s `Written`).
#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    pub commands: Vec<String>,
    pub outputs: Vec<Output>,
}

/// Known read-back sources (`readback.py`'s `SOURCES`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Shown,
}

impl Source {
    /// The source's name as stored in a session plan (`"show"`).
    pub fn name(self) -> &'static str {
        match self {
            Self::Shown => "show",
        }
    }

    /// The commands and output declarations that read back every MOSFET
    /// instance ngspice built under `tag` into `directory` (`Shown.written`).
    pub fn written(self, tag: &str, directory: &str) -> Written {
        match self {
            Self::Shown => {
                let output = format!("stress_{tag}.show");
                let target = join_posix(directory, &output);
                Written {
                    commands: vec![
                        "set show_exact".to_string(),
                        format!("show m : {} > {target}", PARAMETERS.join(" ")),
                    ],
                    outputs: vec![Output {
                        name: output,
                        text: true,
                        ..Default::default()
                    }],
                }
            }
        }
    }
}

/// Joins `directory` and `file` as Python's `pathlib.PurePosixPath(directory) / file`
/// does: collapses repeated `/`, preserves a POSIX `//` root (exactly two leading
/// slashes), and drops `.` parts without resolving `..`.
fn join_posix(directory: &str, file: &str) -> String {
    let root = if directory.starts_with("//") && !directory.starts_with("///") {
        "//"
    } else if directory.starts_with('/') {
        "/"
    } else {
        ""
    };
    let rest = directory.trim_start_matches('/');
    let mut parts: Vec<&str> = rest
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    parts.push(file);
    format!("{root}{}", parts.join("/"))
}

/// The read-back source called `name`, or an error naming the known sources
/// (`ledare/sim/readback.py`'s `named`).
pub fn named(name: &str) -> Result<Source, String> {
    match name {
        "show" => Ok(Source::Shown),
        _ => Err(format!(
            "unknown read-back source {} (known: 'show')",
            repr(name),
        )),
    }
}

/// The tags of a seed's read-backs: its own, and with `negated` for a Monte
/// Carlo sample (`seed > 0`), its circuit's with every dealt value negated
/// (`ledare/sim/readback.py`'s `tags`).
pub fn tags(seed: u32, negated: bool) -> Vec<String> {
    if negated && seed > 0 {
        vec![seed.to_string(), format!("{seed}{NEGATED}")]
    } else {
        vec![seed.to_string()]
    }
}
