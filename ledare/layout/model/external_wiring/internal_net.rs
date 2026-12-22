// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the check says of a net inside the parent: its main component, and a
//! path that shows each choice in it.

use std::collections::{BTreeMap, BTreeSet};

use physical_interface_rust_proto::ledare::ComponentPath;

use crate::choices::{InternalChoice, LogicalEndpoint};
use crate::net_graph::{CompId, NetGraph};

/// Selects the main connected component holding a genuine multi-endpoint group
/// on a failing internal net, returning `None` when no component joins multiple
/// endpoints (or multiple parent pieces when no child pin is present).
pub(super) fn select_main_internal_component(
    internal_choices: &[InternalChoice],
    has_connected_child_pin: bool,
) -> Option<CompId> {
    let mut comp_stats: BTreeMap<CompId, (BTreeSet<&LogicalEndpoint>, usize)> = BTreeMap::new();
    for ic in internal_choices {
        for &comp in &ic.components {
            let entry = comp_stats.entry(comp).or_default();
            for ep in &ic.logical_endpoints {
                entry.0.insert(ep);
            }
            entry.1 += 1;
        }
    }
    comp_stats
        .into_iter()
        .filter(|(_, (eps, choices))| {
            if has_connected_child_pin {
                eps.len() >= 2
            } else {
                eps.len() >= 2 || *choices >= 2
            }
        })
        .max_by_key(|&(comp, (ref eps, choices))| (eps.len(), choices, std::cmp::Reverse(comp)))
        .map(|(comp, _)| comp)
}

/// Reconstructs a deterministic witness path within `comp` for internal choice
/// `ic_idx`, preferring a partner choice belonging to a distinct logical
/// endpoint before falling back to any other distinct graph node in `comp`.
pub(super) fn witness_paths_for_internal_choice(
    ic_idx: usize,
    comp: CompId,
    internal_choices: &[InternalChoice],
    net_graph: &NetGraph,
) -> Vec<ComponentPath> {
    let ic = &internal_choices[ic_idx];
    let Some(my_node) = ic
        .members
        .iter()
        .find(|&&(_, m_comp, _)| m_comp == comp)
        .map(|&(nid, _, _)| nid)
    else {
        return Vec::new();
    };
    let partner_node = internal_choices
        .iter()
        .enumerate()
        .filter(|&(j, other)| {
            j != ic_idx
                && other
                    .logical_endpoints
                    .iter()
                    .all(|ep| !ic.logical_endpoints.contains(ep))
        })
        .find_map(|(_, other)| {
            other
                .members
                .iter()
                .find(|&&(nid, m_comp, _)| m_comp == comp && nid != my_node)
                .map(|&(nid, _, _)| nid)
        })
        .or_else(|| {
            internal_choices
                .iter()
                .enumerate()
                .filter(|&(j, _)| j != ic_idx)
                .find_map(|(_, other)| {
                    other
                        .members
                        .iter()
                        .find(|&&(nid, m_comp, _)| m_comp == comp && nid != my_node)
                        .map(|&(nid, _, _)| nid)
                })
        })
        .unwrap_or(my_node);
    net_graph
        .shortest_path(my_node, partner_node)
        .into_iter()
        .collect()
}

#[cfg(test)]
#[path = "internal_net_tests.rs"]
mod tests;
