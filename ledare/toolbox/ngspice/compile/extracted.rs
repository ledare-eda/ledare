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
//! vocabulary (ledare/toolbox/ngspice/compile/spice_writer.rs, `SpiceCache`; probed.rs's
//! `same_cards`, which the runner's probe walk and the symmetry check hold
//! the cards to alike).

use std::sync::Arc;

use circuit_rust_proto::ledare::{Module, module};
use external_spice::Spice;
use extraction_rust_proto::ledare::Extraction;
use sim_compile_probed::extracted_cards;

/// An extracted module's cards, of its block's extraction, and its text, the
/// card writer's of them, which the module holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Extracted {
    pub text: String,
    pub spice: Arc<Spice>,
}

/// The cards of `module`, an external SPICE module of a block extracted from
/// its layout, of the extraction's typed result, `extraction`, renamed to the
/// module (`extracted_cards`), and its text, refused where the module's text
/// isn't the text of those cards. The deck compiler's cache holds the cards,
/// too, to those that the grammar parses of the text (`same_cards`).
pub fn extracted(module: &Module, extraction: &Extraction) -> Result<Extracted, String> {
    let spice = extracted_cards(module, extraction)?;
    let Some(module::Body::ExternalSpice(external)) = &module.body else {
        unreachable!("extracted_cards refuses a module of another body");
    };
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
