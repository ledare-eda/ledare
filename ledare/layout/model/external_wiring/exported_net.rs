// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the check says of a net that the parent publishes as a port: whether
//! the port can be left open, and a hookup that misses one of its choices.

use std::collections::{BTreeSet, HashMap, HashSet};

use physical_interface_rust_proto::ledare::{Counterexample, InterfacePort};

use crate::choices::{InternalChoice, LogicalEndpoint, PublicChoice, common_component};
use crate::net_graph::CompId;

/// Derives `can_leave_open` for a published port using only its internal
/// endpoints and internal choices (with no help from public choices and
/// omitting the distinct-endpoint test).
pub(super) fn derive_can_leave_open(
    endpoints: &BTreeSet<LogicalEndpoint>,
    internal_choices: &[InternalChoice],
    child_can_leave_open: &HashMap<(String, String), bool>,
) -> (bool, String) {
    if endpoints.is_empty() {
        return (true, "port has no internal endpoints".to_string());
    }
    let choice_sets: Vec<BTreeSet<CompId>> = internal_choices
        .iter()
        .map(|ic| ic.components.clone())
        .collect();
    if let Some(comp) = common_component(&choice_sets) {
        return (
            true,
            format!("all internal choices share external component #{comp}"),
        );
    }
    if endpoints.len() == 1
        && let Some(LogicalEndpoint::ChildPin { instance, port }) = endpoints.iter().next()
    {
        let inherited = child_can_leave_open
            .get(&(instance.clone(), port.clone()))
            .copied()
            .unwrap_or(false);
        return (
            inherited,
            format!(
                "sole internal endpoint is `{instance}.{port}` (inherited can_leave_open={inherited})"
            ),
        );
    }
    (
        false,
        "internal endpoints span disconnected components and require an external parent connection"
            .to_string(),
    )
}

/// Constructs a concrete counterexample hookup permitted by the parent's
/// published requirements that misses uncovered internal choice `ic`.
pub(super) fn build_counterexample(
    port: &InterfacePort,
    ic: &InternalChoice,
    public_choices: &[PublicChoice],
) -> Counterexample {
    let mut connected_sites: Vec<String> = Vec::new();
    let mut seen_sites: HashSet<String> = HashSet::new();
    let mut pub_decls: Vec<String> = Vec::new();

    for pc in public_choices {
        if !pub_decls.contains(&pc.declaration) {
            pub_decls.push(pc.declaration.clone());
        }
        // Because `pc` does not cover `ic`, either `pc` contains an invalid
        // site (unable to guarantee reaching `ic`) or a valid site whose
        // component is outside `ic.components`.
        if let Some((sk, _)) = pc
            .sites
            .iter()
            .find(|(_, sup)| sup.is_none_or(|(comp, _)| !ic.components.contains(&comp)))
        {
            let formatted = if sk.is_empty() {
                port.name.clone()
            } else {
                format!("{}:{sk}", port.name)
            };
            if seen_sites.insert(formatted.clone()) {
                connected_sites.push(formatted);
            }
        }
    }

    let unfed_branches: Vec<String> = ic.members.iter().map(|(_, _, lbl)| lbl.clone()).collect();

    let description = format!(
        "{}. Parent port `{}` permits connecting [{}] under [{}], leaving branch(es) [{}] unfed. \
         Join the branches on external parent wiring or strengthen the parent port's connect \
         requirements.",
        ic.declaration,
        port.name,
        connected_sites.join(", "),
        pub_decls.join("; "),
        unfed_branches.join(", "),
    );

    Counterexample {
        description,
        connected_sites,
        unfed_branches,
        ..Default::default()
    }
}

#[cfg(test)]
#[path = "exported_net_tests.rs"]
mod tests;
