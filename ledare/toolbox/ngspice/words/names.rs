// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The names that a deck's control lines hold, each formatter beside its
//! recognizer and both of the same pieces: nodes and the paths to them
//! inside instances, and their voltages, which the framework reads by the
//! same pieces (ledare/sim/compile/vectors.rs, `sim_vectors`, whose words
//! these are); sources, ngspice's flat names of devices inside instances,
//! the sources that a deck sweeps, and the vectors that it saves. Their
//! names are the circuit's (`circuit_names`).

use circuit_names::{is_name, is_name_character};
pub use sim_vectors::{
    CLOSE, HIERARCHY, INSTANCE, INSTANCE_CARD, instance, instance_card, is_node, is_voltage, node,
    voltage,
};

/// The separator of the name of a card that Ledare writes inside a device,
/// `<device>#<part>`, as a switch's control's
/// (ledare/toolbox/ngspice/compile/spice_writer.rs, `switch_control`): no
/// name of the circuit's holds it (`circuit_names`), so that no such card
/// is ever a net's, a device's or an instance's.
pub const INTERNAL: char = '#';

/// The letters of a voltage source's card and a current source's.
pub const VOLTAGE: &str = "V";
pub const CURRENT: &str = "I";

/// The vector of a source's current, `i(<source>)`, which closes as a
/// node's voltage does ([`CLOSE`]).
const CURRENT_OF: &str = "i(";

/// The vectors of its own that a noise analysis saves.
pub const NOISE_VECTORS: [&str; 4] = [
    "onoise_spectrum",
    "inoise_spectrum",
    "onoise_total",
    "inoise_total",
];

/// The vector of a MOSFET's total noise, and the suffixes of its drain
/// current's and its flicker noise's: `onoise_total.<device>`, `.id` and
/// `.1overf`.
const MOSFET_TOTAL: &str = "onoise_total.";
const MOSFET_PARTS: [&str; 2] = [".id", ".1overf"];

/// The vector of a resistor's or a diode's total noise,
/// `onoise_total_<device>`.
const TOTAL: &str = "onoise_total_";

/// The name of `part` of a card that Ledare writes inside `device`,
/// `<device>#<part>` ([`INTERNAL`]).
pub fn internal(device: &str, part: &str) -> String {
    format!("{device}{INTERNAL}{part}")
}

/// The card's name of the source `name` of the top module, of its kind's
/// `letter`, [`VOLTAGE`] or [`CURRENT`]
/// (ledare/toolbox/ngspice/compile/spice_writer.rs, `spice_name`): its
/// letter and its name, as a deck saves its current and alters it.
pub fn source(letter: &str, name: &str) -> String {
    format!("{letter}{name}")
}

/// Whether `word` is a source's card's name of [`source`]: [`VOLTAGE`] or
/// [`CURRENT`] and a device's name (`is_name`).
pub fn is_source(word: &str) -> bool {
    word.strip_prefix(VOLTAGE)
        .or_else(|| word.strip_prefix(CURRENT))
        .is_some_and(|name| !name.contains('\n') && is_name(name))
}

/// The vector of the current of `source`, a source's card's name
/// ([`source`]), `i(<source>)`.
pub fn current(source: &str) -> String {
    format!("{CURRENT_OF}{source}{CLOSE}")
}

/// Whether `word` is a vector of [`current`] of a source ([`is_source`]).
pub fn is_current(word: &str) -> bool {
    word.strip_prefix(CURRENT_OF)
        .and_then(|rest| rest.strip_suffix(CLOSE))
        .is_some_and(is_source)
}

/// Whether `card` is a card's name as a flat name holds it, lower-case: of a
/// name's characters ([`is_name_character`]), and of [`INTERNAL`] between
/// names of them where Ledare wrote the card inside a device.
fn is_card(card: &str) -> bool {
    card.split(INTERNAL).all(|part| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| is_name_character(c) && !c.is_ascii_uppercase())
    })
}

/// ngspice's flat name of the card `card` inside the instances `path`, of
/// their cards' names, outermost first, as it names a device that it built
/// of a subcircuit: lower-case, as ngspice folds the case of a name's ASCII
/// letters alone, the card's letter, the instances' cards and the card,
/// joined by [`HIERARCHY`]; the card alone at the top
/// (`m.xdut.xm1.m0`, `v.xdut.vvin`, `rr1`). A deck names a device's noise
/// totals by it ([`noise_totals`]), and a source inside instances that it
/// sweeps ([`swept`]).
pub fn flat(card: &str, path: &[impl AsRef<str>]) -> String {
    let card = card.to_ascii_lowercase();
    match card.chars().next() {
        Some(letter) if !path.is_empty() => {
            let mut parts = vec![letter.to_string()];
            parts.extend(path.iter().map(|name| name.as_ref().to_ascii_lowercase()));
            parts.push(card);
            parts.join(&HIERARCHY.to_string())
        }
        _ => card,
    }
}

/// Whether `word` is a flat name of [`flat`]: a card's name ([`is_card`]),
/// or its letter, the cards of instances ([`INSTANCE`]) and the card,
/// whose letter it is, joined by [`HIERARCHY`].
pub fn is_flat(word: &str) -> bool {
    let parts: Vec<&str> = word.split(HIERARCHY).collect();
    match parts.as_slice() {
        [card] => is_card(card),
        [letter, path @ .., card] if !path.is_empty() => {
            let mut letters = letter.chars();
            letters.next().is_some_and(|first| {
                letters.next().is_none()
                    && card.starts_with(first)
                    && is_card(card)
                    && path
                        .iter()
                        .all(|name| name.starts_with(INSTANCE) && is_card(name))
            })
        }
        _ => false,
    }
}

/// The voltage source that a deck sweeps, `name`: [`VOLTAGE`] and its name
/// in the fixture, a device's of the top module (`VVIN`), or the flat name
/// of one inside instances ([`flat`]) without its letter, as ngspice names
/// it there (`V.xdut.vvin`), in the case in which the fixture gives it
/// (`V.XDUT.VVIN`).
pub fn swept(name: &str) -> String {
    source(VOLTAGE, name)
}

/// Whether `word` is a source of [`swept`]: [`VOLTAGE`] and a device's name
/// of the top module, or the rest of a voltage source's flat name
/// ([`is_flat`]) in any case of its ASCII letters, as ngspice folds their
/// case and no other's and finds the source in any (`V.XDUT.VVIN`,
/// `V.xDut.vVin`); a name of another letter, as the Kelvin sign `K`, which
/// Unicode folds to `k`, is no name of the circuit's (`circuit_names`, whose
/// classes are ASCII) nor ngspice's.
pub fn is_swept(word: &str) -> bool {
    word.strip_prefix(VOLTAGE).is_some_and(|name| {
        !name.contains('\n')
            && (is_name(name)
                || (name.starts_with(HIERARCHY) && is_flat(&word.to_ascii_lowercase())))
    })
}

/// The voltage source of the top module from which a noise analysis
/// measures noise, `name`: [`VOLTAGE`] and the device's name (`VVIN`); a
/// source inside instances is a deck's in a sweep alone ([`swept`]).
pub fn noise_source(name: &str) -> String {
    source(VOLTAGE, name)
}

/// Whether `word` is a source of [`noise_source`]: [`VOLTAGE`] and a
/// device's name of the top module (`is_name`).
pub fn is_noise_source(word: &str) -> bool {
    word.strip_prefix(VOLTAGE)
        .is_some_and(|name| !name.contains('\n') && is_name(name))
}

/// The vectors of the noise totals of the device of the flat name `device`
/// ([`flat`]) that a noise analysis saves: a MOSFET's,
/// `onoise_total.<device>` and its parts', `.id` and `.1overf`; a
/// resistor's or a diode's, `onoise_total_<device>`; none of another's.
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
        return device.starts_with('m') && is_flat(device);
    }
    word.strip_prefix(TOTAL).is_some_and(|device| {
        (device.starts_with('r') || device.starts_with('d')) && is_flat(device)
    })
}

/// Whether `word` is a vector that a deck saves: a node's voltage
/// ([`voltage`]), a source's current ([`current`]), one of a noise
/// analysis's own ([`NOISE_VECTORS`]), or a device's noise total
/// ([`noise_totals`]).
pub fn is_vector(word: &str) -> bool {
    is_voltage(word) || is_current(word) || NOISE_VECTORS.contains(&word) || is_noise_total(word)
}
