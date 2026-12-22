// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the check says of a net that the parent publishes as a port: whether
//! the port can be left open, what backs its sites, and whether each of the
//! net's own choices is covered by one that the port offers.

use std::collections::{BTreeSet, HashMap, HashSet};

use buffa::MessageField;
use physical_interface_rust_proto::ledare::{
    ComponentPath, Counterexample, InterfaceCheckEntry, InterfaceCheckEntryKind,
    InterfaceCheckStatus, InterfacePort, MeasuredWitness,
};

use crate::choices::{
    InternalChoice, InternalChoices, LogicalEndpoint, PublicChoice, PublicChoiceIndex,
    reduce_parent_port_choices,
};
use crate::entries::{diagnostic, entry};
use crate::net_graph::CompId;
use crate::public_sites::resolve_public_site_support;
use crate::{ExternalWiringResult, NetCheck};

/// The component that supports each valid public site, with a node of it that
/// represents the site, by site key.
type PublicSupport = HashMap<String, (CompId, usize)>;

impl NetCheck<'_> {
    /// Checks the net as the parent's published port `pub_port`.
    pub(super) fn check_exported(
        &self,
        pub_port: &InterfacePort,
        result: &mut ExternalWiringResult,
    ) {
        self.record_can_leave_open(pub_port, result);
        let (support, all_public_sites_ok) = self.support_public_sites(pub_port, result);
        let public_choices = self.public_choices(pub_port, &support);
        if self.internal.choices.is_empty() {
            if all_public_sites_ok {
                result.entries.push(self.net_entry(
                    format!("external_wiring:net:{}", self.net),
                    InterfaceCheckStatus::INTERFACE_CHECK_STATUS_PASSED,
                ));
            }
            return;
        }
        self.check_coverage(pub_port, &public_choices, result);
    }

    /// Derives `can_leave_open` from internal endpoints & choices alone (no
    /// help from public choices; omits distinct-endpoint test).
    fn record_can_leave_open(&self, pub_port: &InterfacePort, result: &mut ExternalWiringResult) {
        let (can_open, open_reason) =
            derive_can_leave_open(self.internal, &self.context.child_can_leave_open);
        result
            .derived_can_leave_open
            .insert(pub_port.name.clone(), can_open);
        result.entries.push(InterfaceCheckEntry {
            port: pub_port.name.clone(),
            witnesses: vec![MeasuredWitness {
                label: "can_leave_open".to_string(),
                unit: "bool".to_string(),
                actual: i64::from(can_open),
                requested: 0,
                detail: open_reason,
                ..Default::default()
            }],
            ..entry(
                format!("external_wiring:can_leave_open:{}", pub_port.name),
                InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                InterfaceCheckStatus::INTERFACE_CHECK_STATUS_PASSED,
            )
        });
    }

    /// Associates every public site of `pub_port` with one supporting external
    /// component (rejecting unions without a genuine external join and
    /// rejecting gaps on the site's declared layer). Also returns whether every
    /// site has one.
    fn support_public_sites(
        &self,
        pub_port: &InterfacePort,
        result: &mut ExternalWiringResult,
    ) -> (PublicSupport, bool) {
        let mut public_site_support = PublicSupport::new();
        let mut all_public_sites_ok = true;
        for site in &pub_port.sites {
            match resolve_public_site_support(
                pub_port,
                site,
                self.graph,
                &self.context.input.drawing_bindings.forwarded_copies,
                &self.context.locations,
            ) {
                Ok((comp, rep_node)) => {
                    public_site_support.insert(site.key.clone(), (comp, rep_node));
                }
                Err(violation_entry) => {
                    result.passed = false;
                    all_public_sites_ok = false;
                    result.entries.push(*violation_entry);
                }
            }
        }
        (public_site_support, all_public_sites_ok)
    }

    /// Reduces published requirements on `pub_port` into public choices.
    /// Invalid exports remain excluded from supplying valid coverage, while all
    /// remaining valid choices still run coverage and emit their witnesses.
    fn public_choices(
        &self,
        pub_port: &InterfacePort,
        public_site_support: &PublicSupport,
    ) -> Vec<PublicChoice> {
        let raw_public = reduce_parent_port_choices(
            pub_port,
            self.context.requirements_on(&pub_port.name),
            &self.context.children_by_inst,
        );
        let mut public_choices: Vec<PublicChoice> = Vec::with_capacity(raw_public.len());
        for (keys, decl, source_handle) in raw_public {
            let mut components = BTreeSet::new();
            let mut sites = Vec::with_capacity(keys.len());
            let mut all_sites_valid = !keys.is_empty();
            for sk in keys {
                if let Some(&(comp, rep_node)) = public_site_support.get(&sk) {
                    components.insert(comp);
                    sites.push((sk, Some((comp, rep_node))));
                } else {
                    all_sites_valid = false;
                    sites.push((sk, None));
                }
            }
            public_choices.push(PublicChoice {
                components,
                sites,
                all_sites_valid,
                declaration: decl,
                source_handle,
            });
        }
        public_choices
    }

    /// Policy coverage gate: for every internal choice `I`, requires some valid
    /// public choice `P` with `P.components ⊆ I.components`.
    fn check_coverage(
        &self,
        pub_port: &InterfacePort,
        public_choices: &[PublicChoice],
        result: &mut ExternalWiringResult,
    ) {
        let pub_sets: Vec<BTreeSet<CompId>> = public_choices
            .iter()
            .map(|p| {
                if p.all_sites_valid {
                    p.components.clone()
                } else {
                    BTreeSet::new()
                }
            })
            .collect();
        let index = PublicChoiceIndex::new(pub_sets);

        let mut net_covered = true;
        let mut covering_decls: Vec<String> = Vec::new();
        let mut witness_paths: Vec<ComponentPath> = Vec::new();
        let mut per_choice_entries: Vec<InterfaceCheckEntry> =
            Vec::with_capacity(self.internal.choices.len());
        for (ic_idx, ic) in self.internal.choices.iter().enumerate() {
            let key = format!("external_wiring:coverage:{}:{ic_idx}", self.net);
            if let Some(p_idx) = index.find_covering(&ic.components) {
                let pc = &public_choices[p_idx];
                if !covering_decls.contains(&pc.declaration) {
                    covering_decls.push(pc.declaration.clone());
                }
                let choice_paths = self.covering_paths(pc, ic);
                witness_paths.extend(choice_paths.iter().cloned());
                per_choice_entries.push(InterfaceCheckEntry {
                    component_paths: choice_paths,
                    covering_requirements: vec![pc.declaration.clone()],
                    ..self.choice_entry(
                        key,
                        ic,
                        InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT,
                    )
                });
            } else {
                net_covered = false;
                per_choice_entries.push(self.uncovered_entry(key, pub_port, ic, public_choices));
            }
        }

        if net_covered {
            result.entries.push(InterfaceCheckEntry {
                component_paths: witness_paths,
                covering_requirements: covering_decls,
                ..self.net_entry(
                    format!("external_wiring:net:{}", self.net),
                    InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT,
                )
            });
        } else {
            result.passed = false;
        }
        result.entries.extend(per_choice_entries);
    }

    /// Reconstructs deterministic shortest paths from each covered public site
    /// to a matching internal member in the same component.
    fn covering_paths(&self, pc: &PublicChoice, ic: &InternalChoice) -> Vec<ComponentPath> {
        let mut choice_paths: Vec<ComponentPath> = Vec::new();
        for (_, sup) in &pc.sites {
            if let Some((p_comp, p_node)) = *sup
                && let Some(i_node) = ic.node_in(p_comp)
                && let Some(path) = self.graph.shortest_path(p_node, i_node)
            {
                choice_paths.push(path);
            }
        }
        choice_paths
    }

    fn uncovered_entry(
        &self,
        key: String,
        pub_port: &InterfacePort,
        ic: &InternalChoice,
        public_choices: &[PublicChoice],
    ) -> InterfaceCheckEntry {
        let locations = &self.context.locations;
        let ce = build_counterexample(pub_port, ic, public_choices);
        let declaring_loc = locations.connect_decl_for(&pub_port.name, ic, public_choices);
        let using_loc = locations.choice_use(ic).or_else(|| declaring_loc.clone());
        InterfaceCheckEntry {
            diagnostics: vec![diagnostic(
                ce.description.clone(),
                "connect_coverage",
                declaring_loc,
                using_loc,
            )],
            counterexample: MessageField::some(ce),
            ..self.choice_entry(
                key,
                ic,
                InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED,
            )
        }
    }
}

/// Derives `can_leave_open` for a published port using only its internal
/// endpoints and internal choices (with no help from public choices and
/// omitting the distinct-endpoint test).
fn derive_can_leave_open(
    internal: &InternalChoices,
    child_can_leave_open: &HashMap<(String, String), bool>,
) -> (bool, String) {
    let endpoints = &internal.endpoints;
    if endpoints.is_empty() {
        return (true, "port has no internal endpoints".to_string());
    }
    if let Some(comp) = internal.common_component() {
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
fn build_counterexample(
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
