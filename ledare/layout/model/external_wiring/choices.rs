// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The choices of components that a net's requirements leave: those that the
//! net itself makes ([`InternalChoice`]) and those that its published port
//! offers ([`PublicChoice`]), how a port's `connect` requirements reduce to
//! them, and whether one family covers the other.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use physical_interface_rust_proto::ledare::{ConnectForm, InterfacePort, Requirement, requirement};

use crate::PlacedChildInput;
use crate::net_graph::CompId;

/// Distinct logical endpoint identity on a net (counted before grouping
/// physical terminal pieces by component).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum LogicalEndpoint {
    ChildPin { instance: String, port: String },
    Terminal(String),
}

impl LogicalEndpoint {
    pub(super) fn display(&self) -> String {
        match self {
            LogicalEndpoint::ChildPin { instance, port } => format!("{instance}.{port}"),
            LogicalEndpoint::Terminal(name) => name.clone(),
        }
    }
}

/// One internal choice on a net (either from a placed checked child pin
/// requirement or from one physical parent `TerminalPiece`).
#[derive(Clone, Debug)]
pub(super) struct InternalChoice {
    pub(super) components: BTreeSet<CompId>,
    /// `(node_id, comp_id, display_label)` of each participating site/piece.
    pub(super) members: Vec<(usize, CompId, String)>,
    /// Distinct logical endpoints represented by this choice.
    pub(super) logical_endpoints: Vec<LogicalEndpoint>,
    pub(super) declaration: String,
    pub(super) occurrence_path: String,
    pub(super) site_key: String,
    /// Owning device/row name and scope when this choice represents a parent
    /// `TerminalPiece` (`occurrence_path` is empty).
    pub(super) terminal_owner: String,
    /// True when `terminal_owner` is a generic native-rows fallback rather than
    /// an explicit user-declared row name (preventing a user row literally named
    /// `"rows"` from being confused with the fallback).
    pub(super) terminal_owner_is_fallback: bool,
    pub(super) terminal_scope: String,
    /// Schematic device names parsed from `TerminalPiece.endpoints` as a
    /// fallback when `terminal_owner` is absent or marked as a generic fallback.
    pub(super) terminal_devices: Vec<String>,
}

/// One public choice on a published parent port.
#[derive(Clone, Debug)]
pub(super) struct PublicChoice {
    pub(super) components: BTreeSet<CompId>,
    /// `(site_key, Option<(comp_id, representative_node_id)>)` for each site in
    /// the choice; `None` marks a site whose export support check failed.
    pub(super) sites: Vec<(String, Option<(CompId, usize)>)>,
    /// True iff this choice is non-empty and every site in it passed export
    /// support validation (only valid choices may cover internal choices).
    pub(super) all_sites_valid: bool,
    pub(super) declaration: String,
    /// Canonical `SourceHandle.handle` for an explicit `connect(...)`
    /// declaration, keeping multiple `connect` calls on one port distinct.
    pub(super) source_handle: Option<String>,
}

/// Returns the smallest component occurring in every choice of `choices`, or
/// `None` if `choices` is empty or the intersection is empty.
pub fn common_component(choices: &[BTreeSet<CompId>]) -> Option<CompId> {
    let first = choices.first()?;
    if first.is_empty() {
        return None;
    }
    for &c in first {
        if choices[1..].iter().all(|ch| ch.contains(&c)) {
            return Some(c);
        }
    }
    None
}

/// Indexed family of public choices supporting fast containment queries
/// `∃ P ∈ public: P ⊆ I` without enumerating hookup combinations.
///
/// Singleton public choices are indexed directly by their sole component;
/// larger choices are indexed under one representative component (their
/// minimum `CompId`). Testing an internal choice `I` checks direct singleton
/// hits and then only candidates indexed under components present in `I`.
#[derive(Clone, Debug)]
pub struct PublicChoiceIndex {
    choices: Vec<BTreeSet<CompId>>,
    singletons: HashMap<CompId, usize>,
    multi_by_rep: HashMap<CompId, Vec<usize>>,
}

impl PublicChoiceIndex {
    /// Builds an index over `choices`. Empty choices are ignored because no
    /// valid port requirement can produce an empty choice.
    pub fn new(choices: Vec<BTreeSet<CompId>>) -> Self {
        let mut singletons: HashMap<CompId, usize> = HashMap::new();
        let mut multi_by_rep: HashMap<CompId, Vec<usize>> = HashMap::new();
        for (idx, ch) in choices.iter().enumerate() {
            match ch.len() {
                0 => {}
                1 => {
                    let c = *ch.iter().next().unwrap();
                    singletons.entry(c).or_insert(idx);
                }
                _ => {
                    let rep = *ch.iter().next().unwrap();
                    multi_by_rep.entry(rep).or_default().push(idx);
                }
            }
        }
        Self {
            choices,
            singletons,
            multi_by_rep,
        }
    }

    /// Returns the index of a public choice `P` with `P ⊆ internal`, if any.
    pub fn find_covering(&self, internal: &BTreeSet<CompId>) -> Option<usize> {
        // Fast path: singleton mandatory public choices.
        for &c in internal {
            if let Some(&idx) = self.singletons.get(&c) {
                return Some(idx);
            }
        }
        // Multi-component public choices indexed by one representative.
        for &c in internal {
            if let Some(cands) = self.multi_by_rep.get(&c) {
                for &idx in cands {
                    if self.choices[idx].is_subset(internal) {
                        return Some(idx);
                    }
                }
            }
        }
        None
    }
}

/// Checks exported-net policy coverage: for every internal choice `I`, finds a
/// public choice `P` with `P ⊆ I`. Returns `Ok(covering_indices)` on success or
/// `Err(first_uncovered_internal_index)` on failure.
pub fn check_exported_policy_choices(
    internal: &[BTreeSet<CompId>],
    public: &[BTreeSet<CompId>],
) -> Result<Vec<usize>, usize> {
    let index = PublicChoiceIndex::new(public.to_vec());
    let mut witnesses = Vec::with_capacity(internal.len());
    for (i, ch) in internal.iter().enumerate() {
        let Some(p_idx) = index.find_covering(ch) else {
            return Err(i);
        };
        witnesses.push(p_idx);
    }
    Ok(witnesses)
}

/// Whether `choices[idx]` is redundant in a family of distinct nonempty public
/// choices: removing it leaves the set of permitted hookups unchanged iff
/// another choice in `choices` is a proper subset of `choices[idx]`.
pub fn is_public_choice_redundant(choices: &[BTreeSet<CompId>], idx: usize) -> bool {
    let target = &choices[idx];
    choices
        .iter()
        .enumerate()
        .any(|(j, other)| j != idx && other.len() < target.len() && other.is_subset(target))
}

/// Reduces a placed child port's published requirements into `(site_keys, decl)`
/// choices. Optional sites produce no choice.
pub(super) fn reduce_child_port_choices(
    port: &InterfacePort,
    reqs: &[&Requirement],
) -> Vec<(Vec<String>, String)> {
    let mut out: Vec<(Vec<String>, String)> = Vec::new();
    let mut has_explicit = false;
    let active_keys: Vec<String> = port
        .sites
        .iter()
        .filter(|s| !s.optional_site)
        .map(|s| s.key.clone())
        .collect();
    let active_set: HashSet<&str> = active_keys.iter().map(String::as_str).collect();

    for req in reqs {
        match &req.kind {
            Some(requirement::Kind::Connect(c)) => {
                has_explicit = true;
                match c.form.as_known() {
                    Some(ConnectForm::CONNECT_FORM_ALL_OF) => {
                        let decl = format!("requires all_of {:?}", c.site_keys);
                        for k in &c.site_keys {
                            out.push((vec![k.clone()], format!("requires site `{k}` ({decl})")));
                        }
                    }
                    Some(ConnectForm::CONNECT_FORM_ANY_OF) => {
                        out.push((
                            c.site_keys.clone(),
                            format!("requires any_of {:?}", c.site_keys),
                        ));
                    }
                    _ => {}
                }
            }
            Some(requirement::Kind::WholeForward(fwd)) => {
                has_explicit = true;
                let origin_tag = format!("{}.{}", fwd.instance, fwd.child_port);
                if !fwd.resolved_connects.is_empty() {
                    for c in &fwd.resolved_connects {
                        match c.form.as_known() {
                            Some(ConnectForm::CONNECT_FORM_ALL_OF) => {
                                let decl = format!(
                                    "requires all_of {:?} (forwarded from {origin_tag})",
                                    c.site_keys
                                );
                                for k in &c.site_keys {
                                    let desc = if k.is_empty() {
                                        format!("requires forwarded site ({origin_tag})")
                                    } else {
                                        format!("requires forwarded site `{k}` ({decl})")
                                    };
                                    out.push((vec![k.clone()], desc));
                                }
                            }
                            Some(ConnectForm::CONNECT_FORM_ANY_OF) => {
                                out.push((
                                    c.site_keys.clone(),
                                    format!(
                                        "requires any_of {:?} (forwarded from {origin_tag})",
                                        c.site_keys
                                    ),
                                ));
                            }
                            _ => {}
                        }
                    }
                } else {
                    for k in &fwd.site_keys {
                        if active_set.contains(k.as_str()) {
                            let desc = if k.is_empty() {
                                format!("requires forwarded site ({origin_tag})")
                            } else {
                                format!("requires forwarded site `{k}` ({origin_tag})")
                            };
                            out.push((vec![k.clone()], desc));
                        }
                    }
                }
            }
            None => {}
        }
    }

    if !has_explicit {
        for k in &active_keys {
            let desc = if k.is_empty() {
                "requires connection".to_string()
            } else {
                format!("requires site `{k}`")
            };
            out.push((vec![k.clone()], desc));
        }
    }
    out
}

/// Reduces a published parent port's requirements into `(site_keys, decl,
/// source_handle)` public choices. A `WholeForward` inherits the exact
/// requirements of the forwarded direct child port.
pub(super) fn reduce_parent_port_choices(
    port: &InterfacePort,
    reqs: &[&Requirement],
    children_by_inst: &BTreeMap<&str, PlacedChildInput<'_>>,
) -> Vec<(Vec<String>, String, Option<String>)> {
    let mut out: Vec<(Vec<String>, String, Option<String>)> = Vec::new();
    let mut has_explicit = false;
    let active_keys: Vec<String> = port
        .sites
        .iter()
        .filter(|s| !s.optional_site)
        .map(|s| s.key.clone())
        .collect();

    for req in reqs {
        match &req.kind {
            Some(requirement::Kind::Connect(c)) => {
                has_explicit = true;
                match c.form.as_known() {
                    Some(ConnectForm::CONNECT_FORM_ALL_OF) => {
                        let decl = format!("connect({:?}, all_of = {:?})", port.name, c.site_keys);
                        let handle = physical_interface::connect_source_handle(
                            &port.name,
                            ConnectForm::CONNECT_FORM_ALL_OF,
                            &c.site_keys,
                        );
                        for k in &c.site_keys {
                            out.push((vec![k.clone()], decl.clone(), Some(handle.clone())));
                        }
                    }
                    Some(ConnectForm::CONNECT_FORM_ANY_OF) => {
                        let decl = format!("connect({:?}, any_of = {:?})", port.name, c.site_keys);
                        let handle = physical_interface::connect_source_handle(
                            &port.name,
                            ConnectForm::CONNECT_FORM_ANY_OF,
                            &c.site_keys,
                        );
                        out.push((c.site_keys.clone(), decl, Some(handle)));
                    }
                    _ => {}
                }
            }
            Some(requirement::Kind::WholeForward(fwd)) => {
                has_explicit = true;
                let fwd_decl = format!("forward(\"{}.{}\")", fwd.instance, fwd.child_port);
                if let Some(child) = children_by_inst.get(fwd.instance.as_str())
                    && let Some(cport) = child
                        .interface
                        .ports
                        .iter()
                        .find(|p| p.name == fwd.child_port)
                {
                    let creqs: Vec<&Requirement> = child
                        .interface
                        .requirements
                        .iter()
                        .filter(|r| r.port == cport.name)
                        .collect();
                    for (keys, child_desc) in reduce_child_port_choices(cport, &creqs) {
                        out.push((keys, format!("{fwd_decl} ({child_desc})"), None));
                    }
                } else if !fwd.resolved_connects.is_empty() {
                    for c in &fwd.resolved_connects {
                        match c.form.as_known() {
                            Some(ConnectForm::CONNECT_FORM_ALL_OF) => {
                                for k in &c.site_keys {
                                    out.push((vec![k.clone()], fwd_decl.clone(), None));
                                }
                            }
                            Some(ConnectForm::CONNECT_FORM_ANY_OF) => {
                                out.push((c.site_keys.clone(), fwd_decl.clone(), None));
                            }
                            _ => {}
                        }
                    }
                } else {
                    let active_set: HashSet<&str> =
                        active_keys.iter().map(String::as_str).collect();
                    for k in &fwd.site_keys {
                        if active_set.contains(k.as_str()) {
                            out.push((vec![k.clone()], fwd_decl.clone(), None));
                        }
                    }
                }
            }
            None => {}
        }
    }

    if !has_explicit {
        for k in &active_keys {
            out.push((vec![k.clone()], format!("port({:?})", port.name), None));
        }
    }
    out
}

#[cfg(test)]
#[path = "choices_tests.rs"]
mod tests;
