// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A net's one name, as an author writes it
//! (proposals/done/names_and_terminals.md, "A dotted net name is a pin's" and
//! "A net has one name"; decisions/schematics.md, "A net's name is an
//! identifier or the pin that names it, ..."): a net's name of a dot is a pin's
//! form, a part, `.` and a pin of it that is on the net and is the first of the
//! net's pins in alphabetical order, and where a net is asked for, another pin
//! on it is refused with the name to write. Each is asked once the module's
//! pins are on their nets, so that nothing is asked before it is known. A
//! drawing (ledare/schematic/geometry/check.rs) and a script's host
//! (ledare/schematic/procedural/checks.rs) hold their wires' and their net
//! arguments' names to the first, and their intents' nets to the second.
//! A pin's form is read and written by the references' crate
//! (`circuit_references`).

use circuit_references::{Leaf, TERMINAL, pin};

/// Why `net`, a net's name as a drawing's wire or a script's net argument
/// states it, breaks the rule of a dotted name, `pins` each pin on the net,
/// a part and its pin: a name of a dot that is no pin's form (two dots,
/// `a.b.c`, or a part of no name, `bus[0].tap`), a pin's form whose pin
/// isn't on the net, or one whose pin is on it but isn't the first of its
/// pins in alphabetical order. None for a name of no dot, which the net's
/// form holds (`Net::new`), and for the first pin's own.
pub fn dotted_net_problem<'a>(
    net: &str,
    pins: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Option<String> {
    if !net.contains(TERMINAL) {
        return None;
    }
    let Ok(Leaf::Pin(_)) = Leaf::parse(net) else {
        return Some(format!(
            "net `{net}` has a dot, which a net's name has only as a pin's: a part, `.` and \
             a pin of it that is on the net and is the first of the net's pins in \
             alphabetical order, `M1.d`"
        ));
    };
    let pins: Vec<String> = pins
        .into_iter()
        .map(|(part, name)| pin(part, name))
        .collect();
    let on = pins.iter().any(|named| named == net);
    match pins.iter().min() {
        Some(first) if first == net => None,
        Some(first) if !on => Some(format!(
            "net `{net}` uses pin-name form, but that pin is not on the net (its \
             alphabetically first pin is `{first}`)"
        )),
        Some(first) => Some(format!(
            "net `{net}` uses pin-name form, but its alphabetically first pin is `{first}`"
        )),
        None => Some(format!(
            "net `{net}` uses pin-name form, but that pin is not on the net"
        )),
    }
}

/// The net that `written` names as a pin's form (`M3.s`), where it is no
/// net's name of the module: the net of that part's pin among `pins`, each
/// a part, its pin and its net. None where `written` is of no pin's form or
/// names no pin of the module.
pub fn pin_on_net<'a>(
    written: &str,
    pins: impl IntoIterator<Item = (&'a str, &'a str, &'a str)>,
) -> Option<&'a str> {
    let Ok(Leaf::Pin(named)) = Leaf::parse(written) else {
        return None;
    };
    pins.into_iter()
        .find(|(part, name, _)| *part == named.part && *name == named.pin)
        .map(|(_, _, net)| net)
}

/// Why a pin on `net` that isn't its name is refused where a net is asked
/// for, the end of a refusal of it, "`M3.s` is on the net `M1.d`; write
/// `M1.d`": "is on the net `M1.d`; write `M1.d`".
pub fn on_the_net(net: &str) -> String {
    format!("is on the net `{net}`; write `{net}`")
}

#[cfg(test)]
#[path = "nets_tests.rs"]
mod tests;
