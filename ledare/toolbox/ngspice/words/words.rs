// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The words of a request's deck that the deck compiler writes
//! (ledare/toolbox/ngspice/compile) and the solver kernel reads
//! (ledare/toolbox/ngspice/solver/commands.rs) alike: the placeholders of
//! the request's directories, the vectors that a deck saves, the model files
//! that it includes, the names of the cards inside a device that Ledare
//! writes, and the files that it writes. The compiler writes each of these
//! through this crate, and refuses a deck of one outside it, naming it; the
//! kernel runs a deck of these alone; so whatever the compiler writes, the
//! kernel runs. Their names are the circuit's (`circuit_names`): a net's, a
//! device's or an instance's, as validation takes them.

use std::fmt::Display;

use circuit_names::{is_name, is_name_character, is_net_name};

/// The placeholder of the directory of the PDKs' models in a request's
/// deck, which the kernel replaces with the model root.
pub const MODELS: &str = "@LEDARE_MODELS@";

/// The placeholder of the session's directory in a request's deck, which
/// the kernel replaces with `.`, where ngspice runs.
pub const OUTPUT: &str = "@LEDARE_OUTPUT@";

/// The separator of the name of a card that Ledare writes inside a
/// device, `<device>#<part>`, as a switch's control's
/// (ledare/toolbox/ngspice/compile/spice_writer.rs, `switch_control`): no
/// name of the circuit's holds it (`circuit_names`), so that no such card
/// is ever a net's, a device's or an instance's.
pub const INTERNAL: char = '#';

/// The vectors of its own that a noise analysis saves.
pub const NOISE_VECTORS: [&str; 4] = [
    "onoise_spectrum",
    "inoise_spectrum",
    "onoise_total",
    "inoise_total",
];

/// The name of `part` of a card that Ledare writes inside `device`,
/// `<device>#<part>` ([`INTERNAL`]).
pub fn internal(device: &str, part: &str) -> String {
    format!("{device}{INTERNAL}{part}")
}

/// Whether `node` is a node whose voltage a deck saves, `v(<node>)`, and a
/// noise analysis's output: a net's name, or the path to a net inside
/// instances, `x<instance>.<net>`, which is of a net's name's form too
/// (`is_net_name`), each name the circuit's; whole, on one line.
pub fn is_node(node: &str) -> bool {
    !node.contains('\n') && is_net_name(node)
}

/// Whether `source` is a source's SPICE name, as a deck saves its current,
/// sweeps it and alters it: `V` or `I` and the device's name
/// (ledare/toolbox/ngspice/compile/spice_writer.rs, `spice_name`).
pub fn is_source(source: &str) -> bool {
    source
        .strip_prefix(['V', 'I'])
        .is_some_and(|name| !name.contains('\n') && is_name(name))
}

/// Whether `device` is a device's flat name as a deck's noise totals name
/// it, lower-case as ngspice gives it: names separated by `.`, of the
/// device's kind's letter, its instances' names, and its own or that of its
/// cell's device as the PDK lists it (ledare/pdk/cell_devices.proto), each
/// of a name's characters ([`is_name_character`]), and of a card that
/// Ledare writes inside a device ([`INTERNAL`]). The compiler refuses a deck
/// of a device of another name, as of every vector that it saves.
pub fn is_device(device: &str) -> bool {
    device.split('.').all(|name| {
        name.split(INTERNAL).all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| is_name_character(c) && !c.is_ascii_uppercase())
        })
    })
}

/// The vector of a MOSFET's total noise, and the suffixes of its drain
/// current's and its flicker noise's: `onoise_total.<device>`, `.id` and
/// `.1overf`.
const MOSFET_TOTAL: &str = "onoise_total.";
const MOSFET_PARTS: [&str; 2] = [".id", ".1overf"];

/// The vector of a resistor's or a diode's total noise,
/// `onoise_total_<device>`.
const TOTAL: &str = "onoise_total_";

/// The vectors of `device`'s noise totals that a noise analysis saves, of
/// its flat name ([`is_device`]): a MOSFET's, `onoise_total.<device>` and
/// its parts', `.id` and `.1overf`; a resistor's or a diode's,
/// `onoise_total_<device>`; none of another's.
pub fn noise_totals(device: &str) -> Vec<String> {
    if device.starts_with('m') {
        let total = format!("{MOSFET_TOTAL}{device}");
        let parts = MOSFET_PARTS.iter().map(|part| format!("{total}{part}"));
        std::iter::once(total.clone()).chain(parts).collect()
    } else if device.starts_with('r') || device.starts_with('d') {
        vec![format!("{TOTAL}{device}")]
    } else {
        Vec::new()
    }
}

/// Whether `word` is one of a device's noise totals ([`noise_totals`]).
fn is_noise_total(word: &str) -> bool {
    if let Some(device) = word.strip_prefix(MOSFET_TOTAL) {
        let device = MOSFET_PARTS
            .iter()
            .find_map(|part| device.strip_suffix(part))
            .unwrap_or(device);
        return device.starts_with('m') && is_device(device);
    }
    word.strip_prefix(TOTAL).is_some_and(|device| {
        (device.starts_with('r') || device.starts_with('d')) && is_device(device)
    })
}

/// Whether `word` is a vector that a deck saves: a node's voltage,
/// `v(<node>)` ([`is_node`]), a source's current, `i(<source>)`
/// ([`is_source`]), one of a noise analysis's own ([`NOISE_VECTORS`]), or
/// a device's noise total ([`noise_totals`]).
pub fn is_vector(word: &str) -> bool {
    if let Some(node) = word
        .strip_prefix("v(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        return is_node(node);
    }
    if let Some(source) = word
        .strip_prefix("i(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        return is_source(source);
    }
    NOISE_VECTORS.contains(&word) || is_noise_total(word)
}

/// Whether `path` is a model file's path as a PDK's configuration names it
/// under the PDK's root (ledare/pdk/simulation.proto), which a deck
/// includes: relative and of no `..`, so that it is under the model root,
/// and of no `"`, which would end the deck's quoted path, nor a control
/// character, as a line break, which would end its line. ngspice reads the
/// path between its quotes as it is, spaces and all.
pub fn is_model_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && path.split('/').all(|name| name != "..")
        && !path.chars().any(|c| c == '"' || c.is_control())
}

/// The card by which a deck includes the model file at `path`, as its
/// quoted path.
pub fn include(path: &str) -> String {
    format!(".include \"{path}\"")
}

/// Whether `line` is a deck's include of a model file as the compiler
/// writes it: [`include`] of [`MODELS`], `/` and a model's path
/// ([`is_model_path`]), of no empty name nor `.`, as the compiler joins it.
pub fn is_model_include(line: &str) -> bool {
    line.strip_prefix(".include \"")
        .and_then(|rest| rest.strip_suffix('"'))
        .and_then(|path| path.strip_prefix(MODELS))
        .and_then(|path| path.strip_prefix('/'))
        .is_some_and(|path| {
            is_model_path(path) && path.split('/').all(|name| !name.is_empty() && name != ".")
        })
}

/// The prefix of the files of member `position` of a merged session,
/// `m<position>_` (ledare/toolbox/ngspice/merge).
pub fn member(position: impl Display) -> String {
    format!("m{position}_")
}

/// A seed's plot of its analysis `index`, `<seed>_<index>.raw`.
pub fn plot(seed: impl Display, index: impl Display) -> String {
    format!("{seed}_{index}.raw")
}

/// A seed's plot of the totals of its noise analysis `index`,
/// `<seed>_<index>_noise.raw`.
pub fn noise_plot(seed: impl Display, index: impl Display) -> String {
    format!("{seed}_{index}_noise.raw")
}

/// A seed's operating point, which its capture writes, `<seed>_op.raw`.
pub fn point(seed: impl Display) -> String {
    format!("{seed}_op.raw")
}

/// A seed's listing of each device, which its capture writes,
/// `<seed>_devices.show`.
pub fn listing(seed: impl Display) -> String {
    format!("{seed}_devices.show")
}

/// The read-back of a seed's stress, of its tag, `<seed>` or, of its
/// negated mismatch, `<seed>n` (ledare/toolbox/ngspice/compile/readback.rs,
/// `tags`): `stress_<tag>.show`.
pub fn stress(tag: &str) -> String {
    format!("stress_{tag}.show")
}

/// The files of a session's directory that a deck writes, each by its own
/// command ([`is_output`]).
#[derive(Clone, Copy, Debug)]
pub enum File {
    /// A seed's plot of an analysis ([`plot`]) or of a noise analysis's
    /// totals ([`noise_plot`]), by `write`.
    Plot,
    /// A seed's operating point ([`point`]), the capture's `ledare_point`.
    Point,
    /// A seed's listing ([`listing`]), the capture's `ledare_listed`.
    Listed,
    /// The read-back of a seed's stress ([`stress`]), by `show`.
    Stress,
}

/// Whether `word` is a nonnegative integer, of decimal digits.
fn integer(word: &str) -> bool {
    !word.is_empty() && word.bytes().all(|byte| byte.is_ascii_digit())
}

/// Whether `path` is a file of the session's directory, `file`, as the
/// compiler names it: [`OUTPUT`], `/`, a merged session's member's prefix
/// ([`member`]) or none, and the file's name.
pub fn is_output(path: &str, file: File) -> bool {
    let Some(name) = path
        .strip_prefix(OUTPUT)
        .and_then(|rest| rest.strip_prefix('/'))
    else {
        return false;
    };
    let name = name
        .strip_prefix('m')
        .and_then(|rest| rest.split_once('_'))
        .filter(|(position, _)| integer(position))
        .map_or(name, |(_, rest)| rest);
    match file {
        File::Plot => name
            .strip_suffix("_noise.raw")
            .or_else(|| name.strip_suffix(".raw"))
            .and_then(|both| both.split_once('_'))
            .is_some_and(|(seed, index)| integer(seed) && integer(index)),
        File::Point => name.strip_suffix("_op.raw").is_some_and(integer),
        File::Listed => name.strip_suffix("_devices.show").is_some_and(integer),
        File::Stress => name
            .strip_prefix("stress_")
            .and_then(|rest| rest.strip_suffix(".show"))
            .is_some_and(|tag| integer(tag.strip_suffix('n').unwrap_or(tag))),
    }
}

#[cfg(test)]
#[path = "words_tests.rs"]
mod tests;
