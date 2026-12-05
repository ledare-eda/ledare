// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The walk that finds a probed net inside a circuit's instances or extracted
//! SPICE text (`probed`; decisions/netlists_and_simulation.md), and what
//! every reader of an extraction's typed result holds it to before it takes
//! its cards or its pins (decisions/netlists_and_simulation.md, "Code that
//! reads an extracted netlist reads its typed result, ..."): its pins, the
//! ports of the module or schematic that it is of (`extraction_ports`); its
//! cards, renamed to its module (`extracted_cards`), those that the grammar
//! parses of the text that the module holds of them (`same_cards`); and the
//! nodes of a module of them (`extraction_nodes`).

use std::collections::{HashMap, HashSet};

use circuit_rust_proto::ledare::{Module, Package, module};
use external_spice::{Spice, Vocabulary};
use extraction_rust_proto::ledare::Extraction;
use pdk_rust_proto::ledare::Pdk;
use simulation_rust_proto::ledare::Simulation;

/// The net that a probe's path names inside an instance of a testbench
/// (`probed`): the instances that hold it, outermost first, its name inside
/// the innermost, and the vector name that ngspice saves for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Probed {
    pub inside: Vec<String>,
    pub net: String,
    pub vector: String,
}

/// Parses `module`'s external SPICE text under `vocabulary` and returns its
/// subcircuit pins and every card's nodes, as the grammar of extracted
/// SPICE text reads them.
pub fn spice_nodes(
    module: &str,
    spice: &str,
    vocabulary: &Vocabulary,
) -> Result<HashSet<String>, String> {
    let parsed = external_spice::parse(module, spice, vocabulary, false)
        .map_err(|error| error.to_string())?;
    Ok(nodes_of(&parsed))
}

/// The subcircuit pins and every card's nodes of `spice`, a parsed module.
pub fn nodes_of(spice: &Spice) -> HashSet<String> {
    let mut nodes: HashSet<String> = spice.pins.iter().cloned().collect();
    for item in &spice.body {
        if let external_spice::Item::Card(card) = item {
            for node in card.nodes() {
                nodes.insert(node.to_string());
            }
        }
    }
    nodes
}

/// That `cards`, an extraction's cards as the card writer gives them, are
/// `parsed`, those that the grammar parses of the text that `module` holds of
/// them: each item's kind, a card or a comment line, and in order, a card's
/// words, its line and its end comment, and the text's frame. The text that
/// a pool's identity binds pins the cards only so: a comment line of a card's
/// words writes the card's line, so that a reader of the cards alone would
/// leave the card out where the text holds it.
pub fn same_cards(module: &str, cards: &Spice, parsed: &Spice) -> Result<(), String> {
    if cards == parsed {
        return Ok(());
    }
    Err(format!(
        "{module}: its extraction's cards aren't the cards that the grammar parses of its text"
    ))
}

/// That `extraction`'s pins are `module`'s ports, the module of an extracted
/// block that its fixture carries the extraction of: its ports, and its
/// `.subckt` card's pins where it gives them, each the module's ports in
/// some order, so that no probe resolves to a node of a pin that the deck,
/// which names the module's ports, hasn't; else why not, naming the module.
pub fn extraction_ports(module: &Module, extraction: &Extraction) -> Result<(), String> {
    let ports: Vec<&str> = module.ports.iter().map(|port| port.name.as_str()).collect();
    let mut own = ports.clone();
    own.sort_unstable();
    let given = |what: &str, names: &[String]| {
        let mut sorted: Vec<&str> = names.iter().map(String::as_str).collect();
        sorted.sort_unstable();
        if sorted == own {
            return Ok(());
        }
        Err(format!(
            "{}: its extraction's {what} {} aren't its ports {}",
            module.name,
            names.join(" "),
            ports.join(" ")
        ))
    };
    given("ports", &extraction.ports)?;
    if let Some(text) = extraction.text.as_option() {
        given(".subckt card's pins", &text.pins)?;
    }
    Ok(())
}

/// The cards of `module`, an external SPICE module of a block extracted from
/// its layout, of the extraction's typed result, `extraction`, refused where
/// its pins aren't the module's ports (`extraction_ports`), before they are
/// renamed: the card writer's netlist of it (`extraction_cards::spice`), its
/// subcircuit the module's, its pins the module's ports in their order, its
/// `.ends` card naming the subcircuit where it names one, and its text ending
/// in a newline, as the block under test renames the extraction's netlist
/// (ledare/layout/extracted.py, `_renamed`). Refused, too, where `module`
/// isn't an external SPICE module, or where the message is no netlist of the
/// grammar.
pub fn extracted_cards(module: &Module, extraction: &Extraction) -> Result<Spice, String> {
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
    Ok(spice)
}

/// The pins and every card's nodes of `module`, an extracted block's whose
/// text is `text`, of its extraction (ledare/circuit/extraction.proto): its
/// cards renamed to it (`extracted_cards`), refused where they aren't those
/// that the grammar parses of the text with `vocabulary` (`same_cards`), so
/// that no probe resolves to a node that the deck, which the deck compiler
/// writes of the same cards, hasn't.
pub fn extraction_nodes(
    module: &Module,
    extraction: &Extraction,
    text: &str,
    vocabulary: &Vocabulary,
) -> Result<HashSet<String>, String> {
    let cards = extracted_cards(module, extraction)?;
    let parsed = external_spice::parse(&module.name, text, vocabulary, false)
        .map_err(|error| error.to_string())?;
    same_cards(&module.name, &cards, &parsed)?;
    Ok(nodes_of(&cards))
}

/// Walks `package` to resolve `probe`, calling `nodes_of(module_name, spice)`
/// to obtain the node set of any external SPICE module encountered.
///
/// The walk, step by step: a module's net of the
/// name comes before an instance of the name, a port inside an instance is
/// refused, and in an external SPICE module (such as an extracted layout) a
/// nested path tries `rest[k..]` prefixed by `X<p>` for `p` in `rest[..k]` in
/// order `k = 0..rest.len()`.
pub fn probed_with<F>(package: &Package, probe: &str, mut nodes_of: F) -> Result<Probed, String>
where
    F: FnMut(&str, &str) -> Result<HashSet<String>, String>,
{
    let modules: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|module| (module.name.as_str(), module))
        .collect();
    let mut module = *modules
        .get(package.top.as_str())
        .ok_or_else(|| format!("the testbench has no top module {:?}", package.top))?;
    let parts: Vec<&str> = probe.split('.').collect();
    let mut path: Vec<String> = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        let rest = &parts[index..];
        let joined = rest.join(".");
        if !path.is_empty() && module.ports.iter().any(|p| p.name == joined) {
            // ngspice names a port's node as the module's parent does.
            return Err(format!(
                "probe {}: {} is a port of {}; probe the net that it is connected to",
                ledare_literals::quoted(probe),
                ledare_literals::quoted(&joined),
                module.name
            ));
        }
        match &module.body {
            Some(module::Body::ExternalSpice(external)) => {
                let nodes = nodes_of(&module.name, &external.spice)?;
                for k in 0..rest.len() {
                    let net = rest[k..].join(".");
                    let mut node_parts: Vec<String> =
                        rest[..k].iter().map(|p| format!("X{p}")).collect();
                    node_parts.push(net.clone());
                    let node = node_parts.join(".");
                    if nodes.contains(&node) {
                        let mut vector_parts = path;
                        vector_parts.push(node);
                        return Ok(Probed {
                            inside: parts[..index + k]
                                .iter()
                                .map(|s| (*s).to_string())
                                .collect(),
                            net,
                            vector: format!("v({})", vector_parts.join(".")),
                        });
                    }
                }
                return Err(format!(
                    "probe {}: {} has no net {}",
                    ledare_literals::quoted(probe),
                    module.name,
                    ledare_literals::quoted(&joined)
                ));
            }
            Some(module::Body::Netlist(netlist)) => {
                if netlist.nets.iter().any(|net| net == &joined) {
                    if path.is_empty() {
                        return Err(format!(
                            "probe {} is not inside an instance; the testbench's own nets are always saved",
                            ledare_literals::quoted(probe)
                        ));
                    }
                    let mut vector_parts = path;
                    vector_parts.push(joined.clone());
                    return Ok(Probed {
                        inside: parts[..index].iter().map(|s| (*s).to_string()).collect(),
                        net: joined,
                        vector: format!("v({})", vector_parts.join(".")),
                    });
                }
                let Some(instance) = netlist.instances.iter().find(|i| i.name == *part) else {
                    return Err(format!(
                        "probe {}: {} has no instance {} or net {}",
                        ledare_literals::quoted(probe),
                        module.name,
                        ledare_literals::quoted(part),
                        ledare_literals::quoted(&joined)
                    ));
                };
                path.push(format!("x{part}"));
                module = *modules.get(instance.module.as_str()).ok_or_else(|| {
                    format!(
                        "probe {}: the testbench has no module {:?}",
                        ledare_literals::quoted(probe),
                        instance.module
                    )
                })?;
            }
            None => {
                return Err(format!(
                    "probe {}: {} has no instance {} or net {}",
                    ledare_literals::quoted(probe),
                    module.name,
                    ledare_literals::quoted(part),
                    ledare_literals::quoted(&joined)
                ));
            }
        }
    }
    Err(format!(
        "probe {} is an instance, not a net",
        ledare_literals::quoted(probe)
    ))
}

/// The net inside an instance of `package` that `probe` names by its path of
/// instances, on `pdk`, a descriptor with its simulator's configuration (for
/// parsing external SPICE modules). decode_test.py and pool_views_test.py
/// hold it to the Python walk's recorded answers.
pub fn probed(
    package: &Package,
    probe: &str,
    pdk: Option<(&Pdk, &Simulation)>,
) -> Result<Probed, String> {
    let vocabulary = external_spice::vocabulary(pdk)?;
    probed_with(package, probe, |module, spice| {
        spice_nodes(module, spice, &vocabulary)
    })
}
