// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The walk that finds a probed net inside a circuit's instances or extracted
//! SPICE text (`probed`; decisions/netlists_and_simulation.md), and the nodes
//! of an extracted module of its block's extraction (`extraction_nodes`).

use std::collections::{HashMap, HashSet};

use circuit_rust_proto::ledare::{Module, Package, module};
use external_spice::Vocabulary;
use extraction_rust_proto::ledare::Extraction;
use extraction_rust_proto::ledare::extraction::card;
use pdk_rust_proto::ledare::Pdk;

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
    let mut nodes: HashSet<String> = parsed.pins.into_iter().collect();
    for item in &parsed.body {
        if let external_spice::Item::Card(card) = item {
            for node in card.nodes() {
                nodes.insert(node.to_string());
            }
        }
    }
    Ok(nodes)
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

/// The pins and every card's nodes of `module`, an extracted block's, of its
/// extraction (ledare/circuit/extraction.proto): its ports, which the
/// extraction's are (`extraction_ports`), and the nets of each device and
/// parasitic, the nodes that `spice_nodes` reads of the text that the card
/// writer writes of it, as a device's nets are an X or a D card's words
/// between its name and its cell or model.
pub fn extraction_nodes(
    module: &Module,
    extraction: &Extraction,
) -> Result<HashSet<String>, String> {
    extraction_ports(module, extraction)?;
    let mut nodes: HashSet<String> = module.ports.iter().map(|port| port.name.clone()).collect();
    for found in &extraction.cards {
        let nets = match &found.element {
            Some(card::Element::Device(device)) => &device.nets,
            Some(card::Element::Resistor(parasitic) | card::Element::Capacitor(parasitic)) => {
                &parasitic.nets
            }
            Some(card::Element::Comment(_)) | None => continue,
        };
        nodes.extend(nets.iter().cloned());
    }
    Ok(nodes)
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
/// instances, on `pdk` (for parsing external SPICE modules). decode_test.py
/// and pool_views_test.py hold it to the Python walk's recorded answers.
pub fn probed(package: &Package, probe: &str, pdk: Option<&Pdk>) -> Result<Probed, String> {
    let vocabulary = external_spice::vocabulary(pdk)?;
    probed_with(package, probe, |module, spice| {
        spice_nodes(module, spice, &vocabulary)
    })
}
