// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The walk that finds a probed net inside a circuit's instances or a
//! module of cards (`probed`; decisions/netlists_and_simulation.md), which
//! reads a module of cards' nodes from its cards' nets (ledare/circuit/cards.rs's
//! `nodes`) and no PDK's vocabulary: the deck compiler checks the cards
//! against it where it writes them (ledare/toolbox/ngspice/compile/body.rs),
//! so that a body that it refuses fails the compile, not the runner's
//! planning.

use std::collections::{HashMap, HashSet};

use circuit_rust_proto::ledare::{Module, Package, module};

/// What joins a probe's path's parts, `DUT/X1/mid`: no net's name holds it
/// (ledare/circuit/names.rs), where a net's name may hold a dot (`R1.b`).
pub const PATH: char = '/';

/// The net that a probe's path names inside an instance of a testbench
/// (`probed`), `DUT/X1/mid`: the instances that hold it, outermost first, its
/// name inside the innermost, and the vector name that ngspice saves for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Probed {
    pub inside: Vec<String>,
    pub net: String,
    pub vector: String,
}

/// Walks `package` to resolve `probe`, calling `nodes_of(module)` to obtain
/// the node set of any module of cards encountered.
///
/// The walk, step by step: a probe's path is its parts joined by a slash,
/// `DUT/X1/mid`, its last the net, whose name may hold a dot and never a
/// slash, and the parts before it instances; a port inside an instance is
/// refused, and in a module of cards (such as an extracted layout) the rest
/// of the path names the node of its net inside the cards of its instances,
/// `X<p>` for each, joined by dots (`XX1.mid`).
pub fn probed_with<F>(package: &Package, probe: &str, mut nodes_of: F) -> Result<Probed, String>
where
    F: FnMut(&Module) -> Result<HashSet<String>, String>,
{
    let modules: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|module| (module.name.as_str(), module))
        .collect();
    let mut module = *modules
        .get(package.top.as_str())
        .ok_or_else(|| format!("the testbench has no top module {:?}", package.top))?;
    let parts: Vec<&str> = probe.split(PATH).collect();
    let mut path: Vec<String> = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        let rest = &parts[index..];
        let joined = rest.join(&PATH.to_string());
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
            Some(module::Body::Cards(_)) => {
                let nodes = nodes_of(module)?;
                // The node inside instances of the module's own, of their
                // cards as the netlister writes them (`XX1.mid`).
                let (net, instances) = rest.split_last().expect("a part at least");
                let cards: Vec<String> = instances
                    .iter()
                    .map(|p| sim_vectors::instance_card(p))
                    .collect();
                let node = sim_vectors::node(&cards, net);
                if nodes.contains(&node) {
                    let vector = sim_vectors::voltage(&sim_vectors::node(&path, &node));
                    return Ok(Probed {
                        inside: parts[..parts.len() - 1]
                            .iter()
                            .map(|s| (*s).to_string())
                            .collect(),
                        net: (*net).to_string(),
                        vector,
                    });
                }
                return Err(format!(
                    "probe {}: {} has no net {}",
                    ledare_literals::quoted(probe),
                    module.name,
                    ledare_literals::quoted(&joined)
                ));
            }
            Some(module::Body::Netlist(netlist)) => {
                if rest.len() == 1 && netlist.nets.iter().any(|net| net == part) {
                    if path.is_empty() {
                        return Err(format!(
                            "probe {} is not inside an instance; the testbench's own nets are always saved",
                            ledare_literals::quoted(probe)
                        ));
                    }
                    let vector = sim_vectors::voltage(&sim_vectors::node(&path, part));
                    return Ok(Probed {
                        inside: parts[..index].iter().map(|s| (*s).to_string()).collect(),
                        net: (*part).to_string(),
                        vector,
                    });
                }
                let Some(instance) = netlist.instances.iter().find(|i| i.name == *part) else {
                    return Err(missing(probe, &module.name, rest));
                };
                path.push(sim_vectors::instance(part));
                module = *modules.get(instance.module.as_str()).ok_or_else(|| {
                    format!(
                        "probe {}: the testbench has no module {:?}",
                        ledare_literals::quoted(probe),
                        instance.module
                    )
                })?;
            }
            None => {
                return Err(missing(probe, &module.name, rest));
            }
        }
    }
    Err(format!(
        "probe {} is an instance, not a net",
        ledare_literals::quoted(probe)
    ))
}

/// The net inside an instance of `package` that `probe` names by its path of
/// instances, of a module of cards among its nodes, its ports and its cards'
/// nets (ledare/circuit/cards.rs's `nodes`). decode_test.py and
/// pool_views_test.py hold it to the Python walk's recorded answers.
pub fn probed(package: &Package, probe: &str) -> Result<Probed, String> {
    probed_with(package, probe, |module| {
        Ok(circuit_cards::body(module)
            .map(|cards| circuit_cards::nodes(module, cards))
            .unwrap_or_default())
    })
}

/// The refusal of `probe` where `module` has nothing that the rest of its
/// path, `rest`, names: of its last part, neither an instance nor a net, and
/// of a part before it, no instance.
fn missing(probe: &str, module: &str, rest: &[&str]) -> String {
    match rest {
        [net] => format!(
            "probe {}: {} has no instance {} or net {}",
            ledare_literals::quoted(probe),
            module,
            ledare_literals::quoted(net),
            ledare_literals::quoted(net)
        ),
        [instance, ..] => format!(
            "probe {}: {} has no instance {}",
            ledare_literals::quoted(probe),
            module,
            ledare_literals::quoted(instance)
        ),
        [] => format!("probe {} is empty", ledare_literals::quoted(probe)),
    }
}
