// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The ports of the returned interface: read from their declarations, checked
//! against the ports of the block, or the nets that cross a private subcell's
//! cut, and against what `connect(...)` asks of the parent, and written into
//! the authored interface.

use std::collections::{BTreeMap, BTreeSet};

use expansion_rust_proto::ledare::stick::{
    AuthoredConnect, AuthoredInterface, AuthoredPort, AuthoredSite, AuthoredSiteKeys,
    authored_connect,
};
use procedural_host::{Diagnostic, Place};
use reference_kinds::Kind;

use super::access::{PortExportTracker, resolve_access_leaf};
use super::declared::{RecordedInterface, ScriptAccessLeaf, ScriptConnectKind, TrackedDeclKind};
use super::forwards::{Forward, forward_of, group_forwards, resolve_whole_forward};
use super::{Scope, bound_u32, line_number};
use crate::host::Inputs;
use crate::recorder::Recorder;
use crate::references::crossing_kind;

/// One port of the returned interface, as a declaration gives it.
pub(super) enum PortEntry {
    Explicit(ExplicitPort),
    Forward(Forward),
}

/// A port of `expose(...)`, with its sites' access expressions.
pub(super) struct ExplicitPort {
    /// What the script names it as ([`crossing_kind`]).
    kind: Kind,
    name: String,
    named_sites: bool,
    sites: Vec<(String, Vec<ScriptAccessLeaf>, Place)>,
    optional_sites: Vec<String>,
    place: Place,
}

impl PortEntry {
    fn name(&self) -> &str {
        match self {
            PortEntry::Explicit(port) => &port.name,
            PortEntry::Forward(forward) => &forward.net,
        }
    }

    fn place(&self) -> &Place {
        match self {
            PortEntry::Explicit(port) => &port.place,
            PortEntry::Forward(forward) => &forward.place,
        }
    }

    fn source_desc(&self) -> String {
        match self {
            PortEntry::Explicit(port) => format!("expose({}, ...)", port.kind.written(&port.name)),
            PortEntry::Forward(forward) => forward.source_desc(),
        }
    }
}

/// The ports that `iface` lists, in its order, a `forward_group(...)`'s
/// members in the group's. A forward that names nothing to forward is an error
/// and gives none.
pub(super) fn port_entries(
    inputs: &Inputs,
    recorder: &Recorder,
    iface: &RecordedInterface,
    errors: &mut Vec<Diagnostic>,
) -> Vec<PortEntry> {
    let mut entries = Vec::new();
    for &decl_id in &iface.ports {
        let decl = &recorder.interface_decls[decl_id];
        match &decl.kind {
            TrackedDeclKind::Port {
                name,
                named_sites,
                sites,
                optional_sites,
            } => entries.push(PortEntry::Explicit(ExplicitPort {
                kind: crossing_kind(inputs),
                name: name.clone(),
                named_sites: *named_sites,
                sites: sites.clone(),
                optional_sites: optional_sites.clone(),
                place: decl.place.clone(),
            })),
            TrackedDeclKind::Forward {
                instance,
                child_port,
            } => match forward_of(inputs, instance, child_port, &decl.place) {
                Ok(forward) => entries.push(PortEntry::Forward(forward)),
                Err(message) => errors.push(Diagnostic::at(&decl.place, message)),
            },
            TrackedDeclKind::ForwardGroup {
                instance,
                group,
                without,
            } => entries.extend(
                group_forwards(inputs, instance, group, without, &decl.place, errors)
                    .into_iter()
                    .map(PortEntry::Forward),
            ),
            _ => {}
        }
    }
    entries
}

/// The declaration that first gave a port.
struct FirstEntry {
    desc: String,
    place: Place,
    is_forward: bool,
}

/// Checks the interface's ports: that each is one of the block's, or of the
/// cut's, and declared once; that none of those is left out, which a cut
/// always checks and a block where its inputs ask for it
/// ([`Inputs::check_ports_pinned`]); and the sites' policies and the parent's
/// requirements of them.
pub(super) fn check_ports(
    inputs: &Inputs,
    recorder: &Recorder,
    iface: &RecordedInterface,
    entries: &[PortEntry],
    errors: &mut Vec<Diagnostic>,
) {
    let is_subcell = inputs.part().is_some();
    let active_ports: BTreeSet<&str> = match inputs.part() {
        Some(part) => part.ports.iter().map(String::as_str).collect(),
        None => inputs
            .module()
            .ports
            .iter()
            .map(|p| p.name.as_str())
            .collect(),
    };
    let first_entries = check_destinations(inputs, &active_ports, entries, errors);
    if inputs.check_ports_pinned() || is_subcell {
        for &p in &active_ports {
            if !first_entries.contains_key(p) {
                errors.push(Diagnostic::at(
                    &iface.place,
                    undeclared_port_message(inputs, p),
                ));
            }
        }
    }

    // Private subcells cannot author `requires_from_parent`.
    if is_subcell {
        for &decl_id in &iface.requires_from_parent {
            let decl = &recorder.interface_decls[decl_id];
            errors.push(Diagnostic::at(
                &decl.place,
                "private subcell `interface` cannot declare `requires_from_parent`: only blocks \
                 author `requires_from_parent`",
            ));
        }
    }

    // Validate `connect(...)` policies (blocks only) and private `optional_sites`.
    let connects_by_port = if is_subcell {
        BTreeMap::new()
    } else {
        connects_by_port(recorder, iface, &first_entries, errors)
    };
    for entry in entries {
        let PortEntry::Explicit(port) = entry else {
            continue;
        };
        if is_subcell {
            check_private_optional_sites(port, errors);
        } else {
            let connects = connects_by_port
                .get(&port.name)
                .map_or(&[][..], Vec::as_slice);
            check_port_policy(inputs, port, connects, errors);
        }
    }
}

/// Checks that no two entries give one port and that each gives a port of
/// `active_ports`, and gives each port's first entry.
fn check_destinations(
    inputs: &Inputs,
    active_ports: &BTreeSet<&str>,
    entries: &[PortEntry],
    errors: &mut Vec<Diagnostic>,
) -> BTreeMap<String, FirstEntry> {
    let mut first_entries: BTreeMap<String, FirstEntry> = BTreeMap::new();
    for entry in entries {
        let name = entry.name();
        let desc = entry.source_desc();
        if let Some(first) = first_entries.get(name) {
            errors.push(Diagnostic::at(
                entry.place(),
                format!(
                    "destination port {name:?} is declared twice in `interface`: both {} (line \
                     {}) and {desc} target {name:?}",
                    first.desc,
                    line_number(inputs, &first.place)
                ),
            ));
        } else {
            first_entries.insert(
                name.to_string(),
                FirstEntry {
                    desc: desc.clone(),
                    place: entry.place().clone(),
                    is_forward: matches!(entry, PortEntry::Forward(_)),
                },
            );
        }
        if !active_ports.contains(name) {
            let without_hint = match entry {
                PortEntry::Forward(Forward {
                    child_port,
                    from_group: Some(_),
                    ..
                }) => format!(" (exclude it with `without = [{child_port:?}]`)"),
                _ => String::new(),
            };
            let msg = if inputs.part().is_some() {
                format!(
                    "{desc} targets net {name:?}, which does not cross this private subcell's \
                     cut{without_hint}"
                )
            } else {
                format!(
                    "{desc} targets internal net {name:?}, which is not a port of module \
                     {:?}{without_hint}",
                    inputs.module().name
                )
            };
            errors.push(Diagnostic::at(entry.place(), msg));
        }
    }
    first_entries
}

/// What is said of `port`, a port of the block or the cut, where the interface
/// declares none.
fn undeclared_port_message(inputs: &Inputs, port: &str) -> String {
    if inputs.part().is_some() {
        format!(
            "crossing net {port:?} of this private subcell has no active `expose(...)` or \
             `forward(...)` declaration in the returned `interface`"
        )
    } else {
        format!(
            "port {port:?} of module {:?} has no `expose(...)` or `forward(...)` declaration in the \
             returned `interface`",
            inputs.module().name
        )
    }
}

/// The `connect(...)` requirements of each port, which must be one that a
/// `expose(...)` declares.
fn connects_by_port(
    recorder: &Recorder,
    iface: &RecordedInterface,
    first_entries: &BTreeMap<String, FirstEntry>,
    errors: &mut Vec<Diagnostic>,
) -> BTreeMap<String, Vec<(ScriptConnectKind, Place)>> {
    let mut connects: BTreeMap<String, Vec<(ScriptConnectKind, Place)>> = BTreeMap::new();
    for &decl_id in &iface.requires_from_parent {
        let decl = &recorder.interface_decls[decl_id];
        let TrackedDeclKind::Connect { port, kind } = &decl.kind else {
            continue;
        };
        match first_entries.get(port) {
            None => errors.push(Diagnostic::at(
                &decl.place,
                format!("`connect` names port {port:?}, which is not declared in `interface`"),
            )),
            Some(first) if first.is_forward => errors.push(Diagnostic::at(
                &decl.place,
                format!(
                    "`connect(port({port:?}), ...)` cannot attach a local requirement to forwarded port \
                     {port:?} ({}): whole-pin forwards inherit the child's connection \
                     requirements unchanged",
                    first.desc
                ),
            )),
            Some(_) => connects
                .entry(port.clone())
                .or_default()
                .push((kind.clone(), decl.place.clone())),
        }
    }
    connects
}

/// Checks the optional sites of a private subcell's port, where its sites are
/// named.
fn check_private_optional_sites(port: &ExplicitPort, errors: &mut Vec<Diagnostic>) {
    if !port.named_sites {
        return;
    }
    let site_keys: Vec<String> = port.sites.iter().map(|(k, ..)| k.clone()).collect();
    for (_, msg) in physical_interface::check_private_port_optional_sites(
        &port.name,
        0usize,
        &site_keys,
        &port.optional_sites,
    ) {
        errors.push(Diagnostic::at(&port.place, msg));
    }
}

/// Checks a block's port, its sites and the `connects` that ask something of
/// them.
fn check_port_policy(
    inputs: &Inputs,
    port: &ExplicitPort,
    connects: &[(ScriptConnectKind, Place)],
    errors: &mut Vec<Diagnostic>,
) {
    let site_keys: Vec<String> = port.sites.iter().map(|(k, ..)| k.clone()).collect();
    let authored: Vec<physical_interface::AuthoredConnect<usize>> = connects
        .iter()
        .enumerate()
        .map(|(idx, (k, pl))| physical_interface::AuthoredConnect {
            kind: match k {
                ScriptConnectKind::AllOf(s) => {
                    physical_interface::AuthoredConnectKind::AllOf(s.clone())
                }
                ScriptConnectKind::AnyOf(s) => {
                    physical_interface::AuthoredConnectKind::AnyOf(s.clone())
                }
                ScriptConnectKind::AllSites => physical_interface::AuthoredConnectKind::AllSites,
            },
            display: k.display_call(&port.name),
            location: format!("line {}", line_number(inputs, pl)),
            source: idx + 1,
        })
        .collect();
    let input = physical_interface::AuthoredPortPolicyInput {
        port: &port.name,
        port_source: 0usize,
        named_sites: if port.named_sites {
            Some((site_keys.as_slice(), port.optional_sites.as_slice()))
        } else {
            None
        },
        connects: &authored,
    };
    for (src_idx, msg) in physical_interface::check_authored_port_policy(&input) {
        let place = if src_idx == 0 {
            &port.place
        } else {
            &connects[src_idx - 1].1
        };
        errors.push(Diagnostic::at(place, msg));
    }
}

/// Resolves each port and writes it, with its exports, in the order of
/// `entries`.
pub(super) fn author_ports(
    scope: Scope<'_>,
    recorder: &mut Recorder,
    entries: &[PortEntry],
    authored: &mut AuthoredInterface,
    errors: &mut Vec<Diagnostic>,
) {
    for entry in entries {
        let port = match entry {
            PortEntry::Explicit(port) => author_explicit_port(scope, recorder, port, errors),
            PortEntry::Forward(forward) => {
                match resolve_whole_forward(scope.inputs, recorder, forward) {
                    Ok(port) => port,
                    Err(message) => {
                        errors.push(Diagnostic::at(&forward.place, message));
                        continue;
                    }
                }
            }
        };
        recorder
            .exports
            .push((entry.name().to_string(), entry.place().clone()));
        authored.ports.push(port);
    }
}

/// Resolves the sites of an `expose(...)`. A leaf that doesn't resolve is an
/// error and is left out.
fn author_explicit_port(
    scope: Scope<'_>,
    recorder: &mut Recorder,
    port: &ExplicitPort,
    errors: &mut Vec<Diagnostic>,
) -> AuthoredPort {
    let opt_set: BTreeSet<&str> = port.optional_sites.iter().map(String::as_str).collect();
    let mut tracker = PortExportTracker::new(&port.name);
    let mut authored_sites = Vec::with_capacity(port.sites.len());
    for (key, leaves, site_place) in &port.sites {
        let mut proto_leaves = Vec::with_capacity(leaves.len());
        for leaf in leaves {
            if let Some(pl) = resolve_access_leaf(scope, recorder, leaf, &mut tracker, errors) {
                proto_leaves.push(pl);
            }
        }
        authored_sites.push(AuthoredSite {
            key: key.clone(),
            optional_site: opt_set.contains(key.as_str()),
            leaves: proto_leaves,
            start: bound_u32(site_place.call.start),
            end: bound_u32(site_place.call.end),
            ..Default::default()
        });
    }
    AuthoredPort {
        name: port.name.clone(),
        named_sites: port.named_sites,
        sites: authored_sites,
        start: bound_u32(port.place.call.start),
        end: bound_u32(port.place.call.end),
        ..Default::default()
    }
}

/// Writes the `connect(...)` requirements of the parent, in their order.
pub(super) fn author_connects(
    recorder: &Recorder,
    iface: &RecordedInterface,
    authored: &mut AuthoredInterface,
) {
    for &decl_id in &iface.requires_from_parent {
        let decl = &recorder.interface_decls[decl_id];
        if let TrackedDeclKind::Connect { port, kind } = &decl.kind {
            let site_keys = |keys: &[String]| {
                Box::new(AuthoredSiteKeys {
                    keys: keys.to_vec(),
                    ..Default::default()
                })
            };
            let proto_kind = match kind {
                ScriptConnectKind::AllOf(keys) => authored_connect::Kind::AllOf(site_keys(keys)),
                ScriptConnectKind::AnyOf(keys) => authored_connect::Kind::AnyOf(site_keys(keys)),
                ScriptConnectKind::AllSites => authored_connect::Kind::AllSites(true),
            };
            authored.connects.push(AuthoredConnect {
                port: port.clone(),
                kind: Some(proto_kind),
                start: bound_u32(decl.place.call.start),
                end: bound_u32(decl.place.call.end),
                ..Default::default()
            });
        }
    }
}
