// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The files that a deck names, each formatter beside its recognizer and
//! both of the same pieces: the placeholders of a request's directories,
//! the model files that a deck includes, and the files of the session's
//! directory that it writes.

use std::fmt::Display;

use crate::lines::is_count;

/// The placeholder of the directory of the PDKs' models in a request's
/// deck, which the kernel replaces with the model root.
pub const MODELS: &str = "@LEDARE_MODELS@";

/// The placeholder of the session's directory in a request's deck, which
/// the kernel replaces with `.`, where ngspice runs.
pub const OUTPUT: &str = "@LEDARE_OUTPUT@";

/// The separator of a path's names.
const SEPARATOR: char = '/';

/// The card that includes a file, before its quoted path, and the quote.
const INCLUDE: &str = ".include ";
const QUOTE: char = '"';

/// Whether `path` is a model file's path as a PDK's configuration names it
/// under the PDK's root (ledare/pdk/simulation.proto), which a deck
/// includes: relative and of no `..`, so that it is under the model root,
/// and of no `"`, which would end the deck's quoted path, nor a control
/// character, as a line break, which would end its line. ngspice reads the
/// path between its quotes as it is, spaces and all.
pub fn is_model_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with(SEPARATOR)
        && path.split(SEPARATOR).all(|name| name != "..")
        && !path.chars().any(|c| c == QUOTE || c.is_control())
}

/// The card by which a deck includes the model file at `path`, as its
/// quoted path.
pub fn include(path: &str) -> String {
    format!("{INCLUDE}{QUOTE}{path}{QUOTE}")
}

/// Whether `line` is a deck's include of a model file as the compiler
/// writes it: [`include`] of [`MODELS`], `/` and a model's path
/// ([`is_model_path`]), of no empty name nor `.`, as the compiler joins it.
pub fn is_model_include(line: &str) -> bool {
    line.strip_prefix(INCLUDE)
        .and_then(|rest| rest.strip_prefix(QUOTE))
        .and_then(|rest| rest.strip_suffix(QUOTE))
        .and_then(|path| path.strip_prefix(MODELS))
        .and_then(|path| path.strip_prefix(SEPARATOR))
        .is_some_and(|path| {
            is_model_path(path)
                && path
                    .split(SEPARATOR)
                    .all(|name| !name.is_empty() && name != ".")
        })
}

/// The pieces of the names of the files that a deck writes: a merged
/// session's member's prefix, `m<position>_`; the separator of a seed and
/// what follows it; a plot's extension; a noise analysis's totals'; a
/// break's shunt run's; an operating point's; a device listing's; a
/// read-back's prefix and extension; and the mark of a read-back of a
/// seed's negated mismatch.
const MEMBER: char = 'm';
const PART: char = '_';
const RAW: &str = ".raw";
const NOISE: &str = "_noise";
const SHUNT: &str = "_shunt";
const POINT: &str = "_op";
const LISTING: &str = "_devices";
const STRESS: &str = "stress_";
const SHOW: &str = ".show";

/// The mark of the tag of a sample's read-back with every dealt value
/// negated, `<seed>n` ([`tag`]).
pub const NEGATED: char = 'n';

/// The prefix of the files of member `position` of a merged session,
/// `m<position>_` (ledare/toolbox/ngspice/merge).
pub fn member(position: impl Display) -> String {
    format!("{MEMBER}{position}{PART}")
}

/// A seed's plot of its analysis `index`, `<seed>_<index>.raw`.
pub fn plot(seed: impl Display, index: impl Display) -> String {
    format!("{seed}{PART}{index}{RAW}")
}

/// A seed's plot of the totals of its noise analysis `index`,
/// `<seed>_<index>_noise.raw`.
pub fn noise_plot(seed: impl Display, index: impl Display) -> String {
    format!("{seed}{PART}{index}{NOISE}{RAW}")
}

/// A seed's plot of the second run of its analysis `index`, at a break, of
/// its shunt current injection, `<seed>_<index>_shunt.raw`; [`plot`] is its
/// first's, of its series voltage injection.
pub fn shunt_plot(seed: impl Display, index: impl Display) -> String {
    format!("{seed}{PART}{index}{SHUNT}{RAW}")
}

/// A seed's operating point, which its capture writes, `<seed>_op.raw`.
pub fn point(seed: impl Display) -> String {
    format!("{seed}{POINT}{RAW}")
}

/// A seed's listing of each device, which its capture writes,
/// `<seed>_devices.show`.
pub fn listing(seed: impl Display) -> String {
    format!("{seed}{LISTING}{SHOW}")
}

/// The tag of a seed's read-back of its stress: the seed, or, of its
/// negated mismatch where `negated`, the seed and [`NEGATED`].
pub fn tag(seed: impl Display, negated: bool) -> String {
    if negated {
        format!("{seed}{NEGATED}")
    } else {
        seed.to_string()
    }
}

/// The read-back of a seed's stress, of its [`tag`], `stress_<tag>.show`.
pub fn stress(tag: &str) -> String {
    format!("{STRESS}{tag}{SHOW}")
}

/// The files of a session's directory that a deck writes, each by its own
/// command ([`is_output`]).
#[derive(Clone, Copy, Debug)]
pub enum File {
    /// A seed's plot of an analysis ([`plot`]), of a noise analysis's
    /// totals ([`noise_plot`]) or of a break's shunt run ([`shunt_plot`]),
    /// by `write`.
    Plot,
    /// A seed's operating point ([`point`]), the capture's.
    Point,
    /// A seed's listing ([`listing`]), the capture's.
    Listed,
    /// The read-back of a seed's stress ([`stress`]), by `show`.
    Stress,
}

/// Whether `path` is a file of the session's directory, `file`, as the
/// compiler names it: [`OUTPUT`], `/`, a merged session's member's prefix
/// ([`member`]) or none, and the file's name, of its formatter.
pub fn is_output(path: &str, file: File) -> bool {
    let Some(name) = path
        .strip_prefix(OUTPUT)
        .and_then(|rest| rest.strip_prefix(SEPARATOR))
    else {
        return false;
    };
    let name = name
        .strip_prefix(MEMBER)
        .and_then(|rest| rest.split_once(PART))
        .filter(|(position, _)| is_count(position))
        .map_or(name, |(_, rest)| rest);
    let seeded = |rest: Option<&str>| rest.is_some_and(is_count);
    match file {
        File::Plot => name
            .strip_suffix(RAW)
            .map(|rest| {
                rest.strip_suffix(NOISE)
                    .or_else(|| rest.strip_suffix(SHUNT))
                    .unwrap_or(rest)
            })
            .and_then(|rest| rest.split_once(PART))
            .is_some_and(|(seed, index)| is_count(seed) && is_count(index)),
        File::Point => seeded(
            name.strip_suffix(RAW)
                .and_then(|rest| rest.strip_suffix(POINT)),
        ),
        File::Listed => seeded(
            name.strip_suffix(SHOW)
                .and_then(|rest| rest.strip_suffix(LISTING)),
        ),
        File::Stress => name
            .strip_prefix(STRESS)
            .and_then(|rest| rest.strip_suffix(SHOW))
            .is_some_and(|tag| is_count(tag.strip_suffix(NEGATED).unwrap_or(tag))),
    }
}
