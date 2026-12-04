// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The cards of a block extracted from its layout, of the extraction's typed
//! result (ledare/circuit/extraction.proto), which its fixture carries beside
//! the block's module (`Annotated.extraction`; proposals/pdk_packages.md,
//! step 3): the card writer's netlist of the message
//! (ledare/circuit/extraction_cards.rs, `spice`), renamed to the module, as
//! the netlister writes them, so that the deck's cards are the message's
//! (decisions/netlists_and_simulation.md, "Code that reads an extracted
//! netlist reads its typed result, ...").
//!
//! The module stays an external SPICE module whose text is the card
//! writer's text of the same netlist, as the block under test writes it
//! (ledare/layout/extracted.py, `of_extraction`): its text is what names the
//! module, as every testbench's name is its circuit's content hash, and what
//! a pool's identity binds, so that a deck of the message has the bytes that
//! a deck of the text had. Where the two differ, the fixture is refused: of
//! other pins than the module's (`extraction_ports`) or of another text
//! (`extracted`), and of cards that aren't those that the grammar parses of
//! the text, a comment line that the text writes as a card's, as the deck
//! compiler's cache refuses them where it parses the text with the PDK's
//! vocabulary (ledare/sim/compile/spice_writer.rs, `SpiceCache`).

use std::sync::Arc;

use circuit_rust_proto::ledare::{Module, module};
use external_spice::Spice;
use extraction_rust_proto::ledare::Extraction;
use sim_compile_probed::extraction_ports;

/// An extracted module's cards, of its block's extraction, and its text, the
/// card writer's of them, which the module holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Extracted {
    pub text: String,
    pub spice: Arc<Spice>,
}

/// The cards of `module`, an external SPICE module of a block extracted from
/// its layout, of the extraction's typed result, `extraction`: the card
/// writer's netlist of it (`extraction_cards::spice`), its subcircuit the
/// module's, its pins the module's ports in their order, its `.ends` card
/// naming the subcircuit where it names one, and its text ending in a
/// newline, as the block under test renames the extraction's netlist
/// (ledare/layout/extracted.py, `_renamed`). Refused where `module` isn't an
/// external SPICE module, where the extraction's pins aren't the module's
/// ports (`extraction_ports`), before they are renamed, where the message is
/// no netlist of the grammar, or where the module's text isn't the text of
/// those cards.
pub fn extracted(module: &Module, extraction: &Extraction) -> Result<Extracted, String> {
    let Some(module::Body::ExternalSpice(external)) = &module.body else {
        return Err(format!(
            "{}: its block carries an extraction, but it isn't an external SPICE module",
            module.name
        ));
    };
    extraction_ports(module, extraction)?;
    let mut spice = extraction_cards::spice(extraction)
        .map_err(|error| format!("{}: its extraction: {error}", module.name))?;
    spice.subckt = external.subckt.clone();
    spice.pins = module.ports.iter().map(|port| port.name.clone()).collect();
    if spice.ends.len() == 2 {
        spice.ends[1] = external.subckt.clone();
    }
    // The block under test writes the text as `"\n".join(text.splitlines())
    // + "\n"`, which ends in one newline, so that its last line, the
    // `.ends` card's or a comment's, is followed by an empty one.
    if spice.tail.last().is_none_or(|line| !line.is_empty()) {
        spice.tail.push(String::new());
    }
    let text = spice.text();
    if text != external.spice {
        return Err(format!(
            "{}: its text isn't the text of its extraction's cards, renamed to it",
            module.name
        ));
    }
    Ok(Extracted {
        text,
        spice: Arc::new(spice),
    })
}
