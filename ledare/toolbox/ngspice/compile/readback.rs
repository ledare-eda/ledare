// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Deck-writing side of stress read-back: the lines that read back ngspice's
//! instances, their outputs' tags, and the sources by name. The
//! reading/checking side stays untouched in `ledare/spec/runner/readback.rs`.

use ledare_literals::quoted;
use session_buffa_proto::ledare::sim::Output;

/// BSIM4 instance parameters read back from ngspice (the runner's
/// readback.rs's `PARAMETERS`, which reads them).
pub const PARAMETERS: [&str; 7] = ["w", "l", "sa", "sb", "nf", "delvto", "mulu0"];

/// Suffix of the tag of a sample's read-back with every dealt value negated
/// (the runner's readback.rs's `NEGATED`).
pub const NEGATED: &str = "n";

/// A read-back's lines of a deck and the outputs that they write, each named
/// once in them, so that merging names each member's own.
#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    pub commands: Vec<String>,
    pub outputs: Vec<Output>,
}

/// Known read-back sources, by name.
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
/// does: if `file` starts with `/`, it replaces `directory`; otherwise joins
/// their non-empty non-`.` segments while preserving a POSIX `//` root (exactly
/// two leading slashes) and without resolving `..`.
pub(crate) fn join_posix(directory: &str, file: &str) -> String {
    fn normalize(path: &str) -> (&'static str, Vec<&str>) {
        let root = if path.starts_with("//") && !path.starts_with("///") {
            "//"
        } else if path.starts_with('/') {
            "/"
        } else {
            ""
        };
        let parts: Vec<&str> = path
            .trim_start_matches('/')
            .split('/')
            .filter(|part| !part.is_empty() && *part != ".")
            .collect();
        (root, parts)
    }
    let (file_root, file_parts) = normalize(file);
    let (root, parts) = if !file_root.is_empty() {
        (file_root, file_parts)
    } else {
        let (dir_root, mut dir_parts) = normalize(directory);
        dir_parts.extend(file_parts);
        (dir_root, dir_parts)
    };
    if root.is_empty() && parts.is_empty() {
        return ".".to_string();
    }
    format!("{root}{}", parts.join("/"))
}

/// The read-back source called `name`, or an error naming the known sources
/// in their words.
pub fn named(name: &str) -> Result<Source, String> {
    match name {
        "show" => Ok(Source::Shown),
        _ => Err(format!(
            "unknown read-back source {} (known: 'show')",
            quoted(name),
        )),
    }
}

/// The tags of a seed's read-backs: its own, and with `negated` for a Monte
/// Carlo sample (`seed > 0`), its circuit's with every dealt value negated
/// (ledare/spec/runner/readback.rs's `tags`, which reads them).
pub fn tags(seed: u32, negated: bool) -> Vec<String> {
    if negated && seed > 0 {
        vec![seed.to_string(), format!("{seed}{NEGATED}")]
    } else {
        vec![seed.to_string()]
    }
}
