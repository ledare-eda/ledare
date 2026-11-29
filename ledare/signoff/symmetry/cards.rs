// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The element cards of an extracted netlist as the symmetry check's
//! readings record them (symmetry_readings.proto's `Netlist`), read as
//! external_spice.py's `Card` reads them: its kind, its nodes and its value
//! (`net_names::Card`).

use symmetry_readings_rust_proto::ledare::symmetry_readings::{Card as Message, Netlist, item};

/// An element card of the readings' netlist.
#[derive(Clone, Copy, Debug)]
pub struct Card<'a> {
    message: &'a Message,
}

/// The element cards of `netlist`, in its body's order, as `Spice.cards`
/// gives them: an item of no card a comment.
pub fn cards(netlist: &Netlist) -> Vec<Card<'_>> {
    netlist
        .body
        .iter()
        .filter_map(|item| match &item.item {
            Some(item::Item::Card(message)) => Some(Card { message }),
            _ => None,
        })
        .collect()
}

/// Its words, read as external_spice.py's `Card` reads them (`net_names::Card`).
impl net_names::Card for Card<'_> {
    fn words(&self) -> &[String] {
        &self.message.words
    }
}
