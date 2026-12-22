// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the check says of a net inside the parent, which has to join all of
//! its own choices: on one component, with two distinct endpoints.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use buffa::MessageField;
use physical_interface_rust_proto::ledare::{
    ComponentPath, Counterexample, InterfaceCheckEntry, InterfaceCheckStatus, SourceLocation,
};

use crate::choices::{InternalChoice, InternalChoices, LogicalEndpoint};
use crate::entries::diagnostic;
use crate::locations::LocationLookup;
use crate::net_graph::{CompId, NetGraph};
use crate::{ExternalWiringResult, NetCheck};

impl NetCheck<'_> {
    /// Checks the net as an internal net (not exported as a port of the
    /// parent).
    pub(super) fn check_internal(&self, result: &mut ExternalWiringResult) {
        let internal = self.internal;
        if internal.choices.is_empty() {
            return;
        }
        match internal.common_component() {
            None => {
                result.passed = false;
                self.report_disconnected(result);
            }
            // Require another distinct logical endpoint whenever a connected
            // child pin sits on this internal net.
            Some(_) if internal.has_connected_child_pin && internal.endpoints.len() < 2 => {
                result.passed = false;
                self.report_sole_endpoint(result);
            }
            Some(common_comp) => self.report_connected(common_comp, result),
        }
    }

    /// Reports a net whose choices share no component: what its main component
    /// reaches, and each branch that it does not.
    fn report_disconnected(&self, result: &mut ExternalWiringResult) {
        let internal_choices = &self.internal.choices;
        let main = MainGroup::of(self.internal, &self.context.locations);
        let mut net_unfed: BTreeSet<String> = BTreeSet::new();
        let mut unsatisfied_branch_list: Vec<String> = Vec::new();
        let mut per_choice_entries: Vec<InterfaceCheckEntry> =
            Vec::with_capacity(internal_choices.len());
        for (ic_idx, ic) in internal_choices.iter().enumerate() {
            if let Some(mc) = main.comp
                && ic.components.contains(&mc)
            {
                per_choice_entries.push(self.satisfied_choice(ic_idx, mc));
            } else {
                let choice_unfed = main.unfed_branches(ic);
                net_unfed.extend(choice_unfed.iter().cloned());
                let comps: Vec<String> = ic.components.iter().map(|c| format!("#{c}")).collect();
                unsatisfied_branch_list.push(format!(
                    "{} (components [{}])",
                    ic.declaration,
                    comps.join(", ")
                ));
                per_choice_entries.push(self.unfed_choice(ic_idx, choice_unfed, &main));
            }
        }
        let unfed: Vec<String> = net_unfed.into_iter().collect();
        result
            .entries
            .push(self.disconnected_net(main, unfed, &unsatisfied_branch_list));
        result.entries.extend(per_choice_entries);
    }

    /// The entry of a choice that the net's main component does not reach.
    fn unfed_choice(
        &self,
        ic_idx: usize,
        choice_unfed: Vec<String>,
        main: &MainGroup,
    ) -> InterfaceCheckEntry {
        let net = self.net;
        let locations = &self.context.locations;
        let ic = &self.internal.choices[ic_idx];
        let using_loc = locations
            .choice_use(ic)
            .or_else(|| locations.interface_loc());
        let declaring_loc = locations
            .choice_decl(ic)
            .or_else(|| main.anchor_loc.clone())
            .or_else(|| locations.interface_loc())
            .or_else(|| using_loc.clone());
        let desc = if !main.connected_sites.is_empty() {
            format!(
                "internal net `{net}`: {} is not reached by main connected \
                 component [{}]; disconnected branch(es): [{}]",
                ic.declaration,
                main.connected_sites.join(", "),
                choice_unfed.join(", "),
            )
        } else {
            format!(
                "internal net `{net}`: {} has no external connection to \
                 another endpoint; disconnected branch(es): [{}]",
                ic.declaration,
                choice_unfed.join(", "),
            )
        };
        InterfaceCheckEntry {
            counterexample: MessageField::some(Counterexample {
                description: desc.clone(),
                connected_sites: main.connected_sites.clone(),
                unfed_branches: choice_unfed,
                ..Default::default()
            }),
            diagnostics: vec![diagnostic(
                desc,
                "internal_net_connectivity",
                declaring_loc,
                using_loc,
            )],
            ..self.internal_choice_entry(
                ic_idx,
                InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED,
            )
        }
    }

    /// The summary of a disconnected net, pointing to its first unreached
    /// choice and, where they differ, to its main component's first choice.
    fn disconnected_net(
        &self,
        main: MainGroup,
        unfed: Vec<String>,
        unsatisfied_branch_list: &[String],
    ) -> InterfaceCheckEntry {
        let net = self.net;
        let locations = &self.context.locations;
        let internal_choices = &self.internal.choices;
        let connected_sites = main.connected_sites;
        let first_loc = internal_choices
            .iter()
            .filter(|ic| main.comp.is_none_or(|mc| !ic.components.contains(&mc)))
            .find_map(|ic| locations.choice_use(ic))
            .or_else(|| {
                internal_choices
                    .iter()
                    .find_map(|ic| locations.choice_use(ic))
            })
            .or_else(|| locations.interface_loc());
        let second_loc = main
            .anchor_loc
            .filter(|loc| first_loc.as_ref() != Some(loc))
            .or_else(|| {
                internal_choices.iter().find_map(|ic| {
                    let loc = locations.choice_use(ic)?;
                    (first_loc.as_ref() != Some(&loc)).then_some(loc)
                })
            })
            .or_else(|| locations.interface_loc())
            .or_else(|| first_loc.clone());
        let summary_msg = if !connected_sites.is_empty() {
            format!(
                "internal net `{net}` has no single external wiring component \
                 reaching all required choices (connected group [{}]; unfed \
                 branch(es) [{}]): {}",
                connected_sites.join(", "),
                unfed.join(", "),
                unsatisfied_branch_list.join("; ")
            )
        } else {
            format!(
                "internal net `{net}` has no single external wiring component \
                 reaching all required choices: {}",
                unsatisfied_branch_list.join("; ")
            )
        };
        InterfaceCheckEntry {
            counterexample: MessageField::some(Counterexample {
                description: summary_msg.clone(),
                connected_sites,
                unfed_branches: unfed,
                ..Default::default()
            }),
            diagnostics: vec![diagnostic(
                summary_msg,
                "internal_net_connectivity",
                first_loc,
                second_loc,
            )],
            ..self.internal_net_entry(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
        }
    }

    /// Reports a net that joins the sites of a single child pin and nothing
    /// else.
    fn report_sole_endpoint(&self, result: &mut ExternalWiringResult) {
        let net = self.net;
        let locations = &self.context.locations;
        let internal_choices = &self.internal.choices;
        let sole = self
            .internal
            .endpoints
            .iter()
            .next()
            .map(LogicalEndpoint::display)
            .unwrap_or_else(|| net.to_string());
        let using_loc = internal_choices
            .iter()
            .find_map(|ic| locations.choice_use(ic))
            .or_else(|| locations.interface_loc());
        let declaring_loc = internal_choices
            .iter()
            .find(|ic| !ic.occurrence_path.is_empty())
            .and_then(|ic| locations.child_target_decl(&ic.occurrence_path))
            .or_else(|| locations.interface_loc())
            .or_else(|| using_loc.clone());
        let msg = format!(
            "internal net `{net}` has only one logical endpoint (`{sole}`); \
             joining sites of a single child pin without another distinct \
             endpoint does not satisfy its connection requirement"
        );
        result.entries.push(InterfaceCheckEntry {
            diagnostics: vec![diagnostic(
                msg.clone(),
                "distinct_endpoint",
                declaring_loc.clone(),
                using_loc.clone(),
            )],
            ..self.internal_net_entry(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
        });
        for (ic_idx, ic) in internal_choices.iter().enumerate() {
            let choice_use = locations.choice_use(ic).or_else(|| using_loc.clone());
            let choice_decl = locations.choice_decl(ic).or_else(|| declaring_loc.clone());
            result.entries.push(InterfaceCheckEntry {
                diagnostics: vec![diagnostic(
                    msg.clone(),
                    "distinct_endpoint",
                    choice_decl,
                    choice_use,
                )],
                ..self.internal_choice_entry(
                    ic_idx,
                    InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED,
                )
            });
        }
    }

    /// Reconstructs shortest paths from the first member in `common_comp` to
    /// every subsequent choice's member in `common_comp`, and records
    /// independent per-choice `SATISFIED_LOCALLY` witness entries.
    fn report_connected(&self, common_comp: CompId, result: &mut ExternalWiringResult) {
        let internal_choices = &self.internal.choices;
        let mut seen_nodes: HashSet<usize> = HashSet::new();
        let chosen_nodes: Vec<usize> = internal_choices
            .iter()
            .filter_map(|ic| ic.node_in(common_comp))
            .filter(|&nid| seen_nodes.insert(nid))
            .collect();
        let mut paths = Vec::new();
        if let Some(&anchor) = chosen_nodes.first() {
            for &other in &chosen_nodes[1..] {
                if let Some(p) = self.graph.shortest_path(anchor, other) {
                    paths.push(p);
                }
            }
        }
        result.entries.push(InterfaceCheckEntry {
            component_paths: paths,
            ..self
                .internal_net_entry(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY)
        });
        for ic_idx in 0..internal_choices.len() {
            result
                .entries
                .push(self.satisfied_choice(ic_idx, common_comp));
        }
    }

    /// The entry of a choice that component `comp` reaches, with its witness.
    fn satisfied_choice(&self, ic_idx: usize, comp: CompId) -> InterfaceCheckEntry {
        InterfaceCheckEntry {
            component_paths: witness_paths_for_internal_choice(
                ic_idx,
                comp,
                &self.internal.choices,
                self.graph,
            ),
            ..self.internal_choice_entry(
                ic_idx,
                InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY,
            )
        }
    }

    fn internal_net_entry(&self, status: InterfaceCheckStatus) -> InterfaceCheckEntry {
        self.net_entry(format!("external_wiring:internal:{}", self.net), status)
    }

    fn internal_choice_entry(
        &self,
        ic_idx: usize,
        status: InterfaceCheckStatus,
    ) -> InterfaceCheckEntry {
        self.choice_entry(
            format!("external_wiring:internal_choice:{}:{ic_idx}", self.net),
            &self.internal.choices[ic_idx],
            status,
        )
    }
}

/// The main connected component of a failing internal net, as its diagnostics
/// describe it.
struct MainGroup {
    comp: Option<CompId>,
    /// Labels of the sites and pieces in `comp`, sorted.
    connected_sites: Vec<String>,
    /// Where the first choice that `comp` reaches is used.
    anchor_loc: Option<SourceLocation>,
}

impl MainGroup {
    fn of(internal: &InternalChoices, locations: &LocationLookup<'_>) -> Self {
        let main_comp =
            select_main_internal_component(&internal.choices, internal.has_connected_child_pin);
        let reached = || {
            internal
                .choices
                .iter()
                .filter(|ic| main_comp.is_some_and(|mc| ic.components.contains(&mc)))
        };
        let connected_set: BTreeSet<String> = reached()
            .flat_map(|ic| &ic.members)
            .filter(|&&(_, c, _)| Some(c) == main_comp)
            .map(|(_, _, lbl)| lbl.clone())
            .collect();
        Self {
            comp: main_comp,
            connected_sites: connected_set.into_iter().collect(),
            anchor_loc: reached().find_map(|ic| locations.choice_use(ic)),
        }
    }

    /// Labels of the members of `ic` outside the main component, sorted.
    fn unfed_branches(&self, ic: &InternalChoice) -> Vec<String> {
        let choice_unfed_set: BTreeSet<String> = ic
            .members
            .iter()
            .filter(|&&(_, c, _)| Some(c) != self.comp)
            .map(|(_, _, lbl)| lbl.clone())
            .collect();
        choice_unfed_set.into_iter().collect()
    }
}

/// Selects the main connected component holding a genuine multi-endpoint group
/// on a failing internal net, returning `None` when no component joins multiple
/// endpoints (or multiple parent pieces when no child pin is present).
fn select_main_internal_component(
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
fn witness_paths_for_internal_choice(
    ic_idx: usize,
    comp: CompId,
    internal_choices: &[InternalChoice],
    net_graph: &NetGraph,
) -> Vec<ComponentPath> {
    let ic = &internal_choices[ic_idx];
    let Some(my_node) = ic.node_in(comp) else {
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
