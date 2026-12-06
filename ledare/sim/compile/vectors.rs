// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The names of the vectors of a node's voltage that a deck saves and the
//! framework reads (`probed`, the runner's lookup), each formatter beside
//! its recognizer and both of the same pieces: an instance's card in a path,
//! the path to a node inside instances, and the vector of its voltage. The
//! deck's words (ledare/toolbox/ngspice/words, `deck_words`) give them as
//! their own, and the solver kernel recognizes them by them, so that the
//! framework, the compiler and the kernel name a node alike. Its names are
//! the circuit's (`circuit_names`).

use circuit_names::is_net_name;

/// The separator of a path through instances, of a node's and of a flat
/// device's name.
pub const HIERARCHY: char = '.';

/// The letter of an instance's card as the netlister writes it,
/// `X<instance>` (ledare/toolbox/ngspice/compile/spice_writer.rs), which the
/// nets of a module of cards hold as they are where they name a node inside
/// an instance of its own (the extraction's `XX1.mid`).
pub const INSTANCE_CARD: char = 'X';

/// The same letter in the case of ngspice's own names, which fold the case
/// of every name, by which a path to a node or a device inside instances
/// names an instance: `x<instance>`.
pub const INSTANCE: char = INSTANCE_CARD.to_ascii_lowercase();

/// The vector of a node's voltage, `v(<node>)`, and the close of a vector of
/// one name.
const VOLTAGE_OF: &str = "v(";
pub const CLOSE: char = ')';

/// The name of `instance`'s card in a path through instances,
/// `x<instance>` ([`INSTANCE`]).
pub fn instance(instance: &str) -> String {
    format!("{INSTANCE}{instance}")
}

/// `instance`'s card as the netlister writes it, `X<instance>`
/// ([`INSTANCE_CARD`]), as the nets of a module of cards name a node inside
/// it.
pub fn instance_card(instance: &str) -> String {
    format!("{INSTANCE_CARD}{instance}")
}

/// The node `net` inside the instances `path`, of their cards' names
/// ([`instance`] or [`instance_card`]), outermost first: their names and the
/// net's, joined by [`HIERARCHY`]; the net alone at the top.
pub fn node(path: &[impl AsRef<str>], net: &str) -> String {
    path.iter()
        .map(AsRef::as_ref)
        .chain(std::iter::once(net))
        .collect::<Vec<_>>()
        .join(&HIERARCHY.to_string())
}

/// Whether `node` is a node of [`node`]: a net's name, or the path to a net
/// inside instances, of a net's name's form too (`is_net_name`: a letter or
/// `_`, then letters, digits, `_`, [`HIERARCHY`], `[` and `]`), whole, on one
/// line.
pub fn is_node(node: &str) -> bool {
    !node.contains('\n') && is_net_name(node)
}

/// The vector of `node`'s voltage, `v(<node>)`.
pub fn voltage(node: &str) -> String {
    format!("{VOLTAGE_OF}{node}{CLOSE}")
}

/// Whether `word` is a vector of [`voltage`] of a node ([`is_node`]).
pub fn is_voltage(word: &str) -> bool {
    word.strip_prefix(VOLTAGE_OF)
        .and_then(|rest| rest.strip_suffix(CLOSE))
        .is_some_and(is_node)
}
