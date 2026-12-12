// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The schematic's pair of a net and its image, `matched_nets(net)`, as
//! routing/assistance.py's `MatchedNets` finds and checks it
//! (proposals/done/procedural_layouts.md, "What a script reads"), in its words:
//! from validated flat symmetry, `circuit::symmetry`'s `pairs` and
//! `mirror`, and a direct parasitic scope over the pair,
//! `circuit::electrical::covers`. Matched groups alone establish no pair. A
//! net that the schematic hasn't is refused first, in the words of every
//! step that finds such a net (`statements::net_problem`;
//! decisions/routing.md, "A net that the schematic hasn't is refused in one
//! wording, ..."), where `MatchedNets` finds it no distinct counterpart.

use std::collections::BTreeSet;

use circuit::electrical::{self, Comparison};
use circuit::modules::Modules;
use circuit::symmetry;
use circuit_rust_proto::ledare::{Module, Package, intent, module};

/// A pair of matched nets: `net` and its image, and whether a mirror
/// parasitics declaration selects their capacitances or their
/// resistances, which says why the pair is eligible, not that its geometry
/// or its parasitics match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Matched {
    pub a: String,
    pub b: String,
    pub capacitance: bool,
    pub resistance: bool,
}

/// The pair of `net` in `module`, the top of `package`, or why there is
/// none: a net that the module hasn't, "blk has no net 'zz'"
/// (`statements::net_problem`); then, in `MatchedNets`' words, a circuit
/// with instances, a mirrored intent, no declared symmetry or one that
/// isn't a symmetry of the circuit, a net of the module's without a
/// distinct image, and no parasitic symmetry over the pair. A symmetry that the package can't give, of a part or a module
/// that it lacks, on which the Python raised no error of its own, fails
/// in the symmetry's words.
pub(crate) fn matched_nets(
    package: &Package,
    module: &Module,
    net: &str,
) -> Result<Matched, String> {
    if let Some(wrong) = statements::net_problem(module, &module.name, net) {
        return Err(wrong);
    }
    let (instances, intents) = match &module.body {
        Some(module::Body::Netlist(netlist)) => (&netlist.instances[..], &netlist.intents[..]),
        _ => (&[][..], &[][..]),
    };
    if !instances.is_empty() {
        let names: BTreeSet<&str> = instances.iter().map(|i| i.name.as_str()).collect();
        let names: Vec<&str> = names.into_iter().collect();
        return Err(format!(
            "{net}: intent assistance does not handle hierarchy ({})",
            names.join(", ")
        ));
    }
    if intents
        .iter()
        .any(|i| matches!(i.kind, Some(intent::Kind::Mirrored(_))))
    {
        return Err(format!(
            "{net}: partial mirrored-device intent is unsupported"
        ));
    }
    let symmetric = |failure: symmetry::Failure| match failure {
        symmetry::Failure::Symmetry(words) => {
            format!("{net}: invalid schematic symmetry: {words}")
        }
        other => format!("{net}: the schematic's symmetry can't be read: {other}"),
    };
    if symmetry::pairs(module).map_err(symmetric)?.is_empty() {
        return Err(format!("{net}: no declared full circuit symmetry"));
    }
    let images = symmetry::mirror(&Modules::of(package), &module.name).map_err(symmetric)?;
    let mate = match images.get(net) {
        Some(mate) if mate != net => mate.clone(),
        _ => return Err(format!("{net}: no distinct schematic counterpart")),
    };
    // A declaration that selects this pair, or the whole module: not one of
    // an unrelated victim that couples to it.
    let scopes: Vec<_> = intents
        .iter()
        .filter_map(|i| match &i.kind {
            Some(intent::Kind::MirrorParasitics(value)) => Some(&**value),
            _ => None,
        })
        .filter(|value| value.nets.is_empty() || value.nets.iter().any(|n| *n == net || *n == mate))
        .collect();
    let resistance = scopes.iter().any(|value| value.resistance);
    let pair_set = |x: &str, y: &str| -> BTreeSet<String> { [x, y].map(str::to_string).into() };
    let capacitance = scopes.iter().any(|value| {
        images.iter().any(|(other, image)| {
            other != net
                && pair_set(net, other) != pair_set(&mate, image)
                && electrical::covers(
                    value,
                    Comparison::Capacitance,
                    [net, other.as_str()],
                    [mate.as_str(), image.as_str()],
                )
        })
    });
    if !(capacitance || resistance) {
        return Err(format!(
            "{}: no parasitic symmetry intent covers pair",
            circuit_references::group([net, mate.as_str()])
        ));
    }
    Ok(Matched {
        a: net.to_string(),
        b: mate,
        capacitance,
        resistance,
    })
}

#[cfg(test)]
#[path = "matched_tests.rs"]
mod tests;
