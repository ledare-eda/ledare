// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `extracted.rs`: an extracted module's cards of its block's
//! extraction, renamed to the module as the block under test renames them,
//! held to the module's text; and the fixture's and the cache's of them.

use std::collections::{BTreeMap, BTreeSet};

use buffa::{EnumValue, MessageField};
use circuit_rust_proto::ledare::{
    ExternalSpice, Instance, Module, Netlist, Package, Port, module, port,
};
use compile_rust_proto::ledare::sim as compile;
use external_spice::Vocabulary;
use extraction_cards::Found;
use extraction_rust_proto::ledare::Extraction;

use crate::adapt::extract_fixture;
use crate::extracted::extracted;
use crate::spice_writer::SpiceCache;

/// The cells of the netlist below: a MOSFET's subcircuit and a diode's
/// model.
fn vocabulary() -> Vocabulary {
    let named = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<BTreeSet<_>>();
    Vocabulary {
        subcircuits: BTreeMap::from([("nfet".to_string(), named(&["w", "l", "nrd"]))]),
        models: BTreeMap::from([("dn".to_string(), named(&["area", "pj"]))]),
    }
}

/// A netlist as the extraction names it, before its marks, of `ends`, its
/// `.ends` card: Magic's comment lines, a `.subckt` card of two lines in
/// Magic's order of its pins, a device of each kind, the parasitics, an end
/// comment and a comment line among the cards.
fn named(ends: &str) -> String {
    format!(
        "* NGSPICE file created from top.ext - technology: tech

.subckt top vss b a
+ y
X0 y.t1 a vss vss nfet w=1u l=0.28u nrd=0.158602
D0 vss y dn area=0.44p pj=2.88u
R0 y y.t1 8.6086
* a line of its own
C0 a y 0.0876643f
C1 y.t1 vss 0.352936f ; **FLOATING
{ends}
"
    )
}

/// The schematic's ports, in its order, which the block's module has.
const PORTS: [&str; 4] = ["a", "b", "y", "vss"];

/// The extraction's message of `named(ends)`, as the extraction's program
/// writes it, its ports in the schematic's order.
fn extraction(ends: &str) -> Extraction {
    let spice =
        external_spice::parse("top", &named(ends), &vocabulary(), true).expect("in the grammar");
    let found = Found {
        gds_sha256: "ab12".to_string(),
        naming_problem: None,
        points: vec![("X0".to_string(), 10, -20)],
        estimated_squares: Some((1, 1, 0.5)),
        own_fill: (0, 0),
    };
    let ports: Vec<String> = PORTS.iter().map(|port| port.to_string()).collect();
    extraction_cards::message(&spice, &found, Some(&ports)).expect("a message")
}

/// The text that the block under test writes of the extraction of
/// `named(ends)` into its module, `top_extracted`: the extraction's text,
/// its subcircuit and its `.ends` card's renamed to the module, its pins the
/// schematic's ports in their order on the lines of Magic's card.
fn renamed(ends: &str) -> String {
    format!(
        "* ledare: extracted from the GDS with sha256 ab12
* ledare: device X0 at 10 -20
* ledare: estimated squares 1 of 1, at most 0.5 ohms a terminal
* ledare: own fill 0 squares, 0 stated exclusions
* NGSPICE file created from top.ext - technology: tech

.subckt top_extracted a b y
+ vss
X0 y.t1 a vss vss nfet w=1u l=0.28u nrd=0.158602
D0 vss y dn area=0.44p pj=2.88u
R0 y y.t1 8.6086
* a line of its own
C0 a y 0.0876643f
C1 y.t1 vss 0.352936f ; **FLOATING
{ends}
"
    )
}

/// The block's module, `top_extracted`, of external SPICE whose text is
/// `text`.
fn module_of(text: &str) -> Module {
    Module {
        name: "top_extracted".to_string(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: (PORTS.iter())
            .map(|name| Port {
                name: name.to_string(),
                direction: EnumValue::from(port::Direction::INOUT),
                role: EnumValue::from(port::Role::SIGNAL),
                ..Default::default()
            })
            .collect(),
        body: Some(module::Body::ExternalSpice(Box::new(ExternalSpice {
            subckt: "top_extracted".to_string(),
            spice: text.to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

#[test]
fn an_extracted_modules_cards_are_its_extractions_renamed_to_it() {
    for (ends, written) in [(".ends", ".ends"), (".ends top", ".ends top_extracted")] {
        let text = renamed(written);
        let found = extracted(&module_of(&text), &extraction(ends)).expect("its cards");
        assert_eq!(found.text, text);
        // The cards that the grammar parses of the module's text, as the
        // netlister parsed them before, line numbers, comments and all.
        let parsed = external_spice::parse("top_extracted", &text, &vocabulary(), false)
            .expect("in the grammar");
        assert_eq!(*found.spice, parsed);
        assert_eq!(found.spice.subckt, "top_extracted");
        assert_eq!(found.spice.pins, PORTS);
    }
}

#[test]
fn a_module_whose_text_isnt_its_extractions_is_refused() {
    let text = renamed(".ends").replace("8.6086", "8.6087");
    let refused = extracted(&module_of(&text), &extraction(".ends")).unwrap_err();
    assert_eq!(
        refused,
        "top_extracted: its text isn't the text of its extraction's cards, renamed to it"
    );
}

#[test]
fn a_netlist_module_with_an_extraction_is_refused() {
    let module = Module {
        body: Some(module::Body::Netlist(Box::default())),
        ..module_of("")
    };
    let refused = extracted(&module, &extraction(".ends")).unwrap_err();
    assert_eq!(
        refused,
        "top_extracted: its block carries an extraction, but it isn't an external SPICE module"
    );
}

#[test]
fn a_message_without_its_texts_frame_is_refused_naming_the_module() {
    let mut message = extraction(".ends");
    message.text = MessageField::none();
    let refused = extracted(&module_of(&renamed(".ends")), &message).unwrap_err();
    assert!(
        refused.starts_with("top_extracted: its extraction: the extraction gives no text's frame"),
        "{refused}"
    );
}

/// A fixture whose testbench places the block's module, which carries its
/// extraction, with the module's text `text`.
fn fixture(text: &str) -> compile::Fixture {
    let bench = Module {
        name: "bench".to_string(),
        kind: EnumValue::from(module::Kind::TESTBENCH),
        ports: vec![Port {
            name: "gnd".to_string(),
            direction: EnumValue::from(port::Direction::INOUT),
            role: EnumValue::from(port::Role::GROUND),
            ..Default::default()
        }],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["gnd".to_string()],
            instances: vec![Instance {
                name: "dut".to_string(),
                module: "top_extracted".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    compile::Fixture {
        testbench: MessageField::some(Package {
            modules: vec![bench, module_of(text)],
            top: "bench".to_string(),
            ..Default::default()
        }),
        annotated: vec![compile::Annotated {
            module: "top_extracted".to_string(),
            extraction: MessageField::some(extraction(".ends")),
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn a_fixture_whose_modules_text_isnt_its_extractions_is_refused() {
    let text = renamed(".ends").replace("C1 ", "C2 ");
    let refused = extract_fixture(&fixture(&text)).unwrap_err();
    assert_eq!(
        refused,
        "top_extracted: its text isn't the text of its extraction's cards, renamed to it"
    );
}

#[test]
fn an_extractions_nodes_are_those_of_its_modules_text() {
    let text = renamed(".ends");
    assert_eq!(
        crate::probed::extraction_nodes(
            &module_of(&text),
            &extraction(".ends"),
            &text,
            &vocabulary()
        ),
        crate::probed::spice_nodes("top_extracted", &text, &vocabulary())
    );
}

/// The extraction of a block of two pins and passives alone, which the
/// grammar parses of its text without a PDK's cells; with `commented`, its
/// capacitor a comment line of the capacitor's words, which the text writes
/// as the same line (the review of 3.3's case).
fn passives(commented: bool) -> Extraction {
    let spice = external_spice::parse(
        "top",
        ".subckt top b a\nR0 a b 100\nC0 a b 0.786142f\n.ends\n",
        &Vocabulary::default(),
        true,
    )
    .expect("in the grammar");
    let found = Found {
        gds_sha256: "ab12".to_string(),
        naming_problem: None,
        points: Vec::new(),
        estimated_squares: None,
        own_fill: (0, 0),
    };
    let ports = vec!["a".to_string(), "b".to_string()];
    let mut message = extraction_cards::message(&spice, &found, Some(&ports)).expect("a message");
    if commented {
        message.cards[1] = extraction_rust_proto::ledare::extraction::Card {
            element: Some(
                extraction_rust_proto::ledare::extraction::card::Element::Comment(
                    "C0 a b 0.786142f".to_string(),
                ),
            ),
            ..Default::default()
        };
    }
    message
}

/// The text that the block under test writes of `passives`, either way.
const PASSIVES: &str = "* ledare: extracted from the GDS with sha256 ab12
* ledare: own fill 0 squares, 0 stated exclusions
.subckt top_extracted a b
R0 a b 100
C0 a b 0.786142f
.ends
";

/// A fixture of `passives(commented)`'s block, its module of `PASSIVES`.
fn passives_fixture(commented: bool) -> compile::Fixture {
    let mut found = fixture(PASSIVES);
    let package = found.testbench.as_option_mut().expect("its package");
    let block = &mut package.modules[1];
    block.ports.truncate(2);
    found.annotated[0].extraction = MessageField::some(passives(commented));
    found
}

#[test]
fn an_extractions_cards_are_given_where_they_are_its_texts() {
    let found = extract_fixture(&passives_fixture(false)).expect("a fixture");
    let mut cache = SpiceCache::new();
    cache.extracted(&found.extracted);
    let given = cache
        .get_or_parse("top_extracted", PASSIVES, None)
        .expect("the extraction's cards");
    assert_eq!(
        *given,
        external_spice::parse("top_extracted", PASSIVES, &Vocabulary::default(), false)
            .expect("in the grammar")
    );
    assert!(std::sync::Arc::ptr_eq(
        &given,
        &found.extracted["top_extracted"].spice
    ));
}

/// The review of 3.3's case: a card that the text writes as the same line
/// as a comment line of its words is refused, as the deck would leave out
/// the capacitor that the text, which names the pool, holds.
#[test]
fn an_extractions_cards_that_its_text_doesnt_mean_are_refused() {
    let found = extract_fixture(&passives_fixture(true)).expect("its text is the same");
    let mut cache = SpiceCache::new();
    cache.extracted(&found.extracted);
    assert_eq!(
        cache.get_or_parse("top_extracted", PASSIVES, None),
        Err(
            "top_extracted: its extraction's cards aren't the cards that the grammar parses of \
             its text"
                .to_string()
        )
    );
}

/// The review of 3.3's case: an extraction whose ports and `.subckt` pins
/// name a pin that the module hasn't is refused before it is renamed, as a
/// probe of the pin would find a node that the deck hasn't.
#[test]
fn an_extraction_of_other_pins_than_its_modules_is_refused() {
    let mut message = extraction(".ends");
    for pin in message.ports.iter_mut().chain(
        message
            .text
            .as_option_mut()
            .expect("its frame")
            .pins
            .iter_mut(),
    ) {
        if pin == "vss" {
            *pin = "ghost_review_probe".to_string();
        }
    }
    let refused = extracted(&module_of(&renamed(".ends")), &message).unwrap_err();
    assert_eq!(
        refused,
        "top_extracted: its extraction's ports a b y ghost_review_probe aren't its ports a b y vss"
    );
}
