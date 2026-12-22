// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What follows a script's run: each declaration is held to its single use and
//! the returned interface to the block's ports and policies, and the interface
//! is written as `Expanded.authored_interface` and `Expanded.bound_lines`.

use std::collections::{BTreeMap, BTreeSet};

use buffa::MessageField;
use circuit_rust_proto::ledare::module;
use expansion_rust_proto::ledare::stick::{
    AuthoredConnect, AuthoredContinuable, AuthoredInterface, AuthoredLandmark, AuthoredPort,
    AuthoredSite, AuthoredSiteKeys, authored_connect,
};
use procedural_host::{Diagnostic, Place};

use super::access::{PortExportTracker, resolve_access_leaf};
use super::declared::{ScriptAccessLeaf, ScriptConnectKind, ScriptLine, TrackedDeclKind};
use super::forwards::resolve_whole_forward;
use super::guarantees::emit_authored_reaches;
use super::lines::{resolve_line_at, resolve_script_line};
use super::{bound_u32, line_number};
use crate::host::Inputs;
use crate::recorder::Recorder;

/// Validates single-use declaration tracking, static port policies, landmark
/// acyclicity, and emits `recorder.authored_interface`, `recorder.bound_lines`,
/// `recorder.routing.graph.exports`, and `recorder.abut`.
pub(crate) fn finalize(inputs: &Inputs, recorder: &mut Recorder) -> Vec<Diagnostic> {
    let mut errors = Vec::new();

    match recorder.returned_interface {
        None => {
            // No returned `interface(...)` (permitted only in partial unit
            // fixtures with `check_ports_pinned == false`):
            // 1. Any `interface(...)` constructed and discarded is an error.
            for iface in &recorder.interfaces {
                errors.push(Diagnostic::at(
                    &iface.place,
                    "`interface(...)` was constructed but never returned from `layout()`",
                ));
            }
            // 2. Flag any unused interface declarations (including standalone
            //    `abut(...)` outside a returned `interface(guarantees = [...])`).
            let decls = recorder.interface_decls.clone();
            for (id, decl) in decls.iter().enumerate() {
                match &decl.kind {
                    TrackedDeclKind::Abut { .. } => {
                        if decl.consumers.is_empty() {
                            errors.push(Diagnostic::at(
                                &decl.place,
                                "unused `abut` declaration: pass it into a returned \
                                 `interface(guarantees = [...])` or remove it",
                            ));
                        }
                    }
                    TrackedDeclKind::Port { .. }
                    | TrackedDeclKind::Forward { .. }
                    | TrackedDeclKind::ForwardGroup { .. }
                    | TrackedDeclKind::Connect { .. }
                    | TrackedDeclKind::Continuable { .. }
                    | TrackedDeclKind::Reaches { .. }
                    | TrackedDeclKind::ReachesGroup { .. } => {
                        if decl.consumers.is_empty() {
                            errors.push(Diagnostic::at(
                                &decl.place,
                                format!(
                                    "unused `{}` declaration: pass it into a returned \
                                     `interface(...)` or remove it",
                                    decl.word()
                                ),
                            ));
                        }
                    }
                    TrackedDeclKind::LineAt { .. } => {
                        if decl.consumers.is_empty() {
                            errors.push(Diagnostic::at(
                                &decl.place,
                                "unused `line_at` declaration: pass it to `statement(...)` or \
                                 a returned `interface(guarantees = [...])`",
                            ));
                        } else if decl.consumers.len() > 1 {
                            let first = line_number(inputs, &decl.consumers[0]);
                            let second = line_number(inputs, &decl.consumers[1]);
                            errors.push(Diagnostic::at(
                                &decl.consumers[1],
                                format!(
                                    "duplicate use of `line_at` declaration (constructed at line \
                                     {}, already consumed at line {first}, used again at line \
                                     {second})",
                                    line_number(inputs, &decl.place)
                                ),
                            ));
                        }
                        let _ = id;
                    }
                }
            }
            if !errors.is_empty() {
                return errors;
            }
            // Emit standalone `statement(line_at(...))` checks if any were stated.
            if !recorder.local_line_statements.is_empty() {
                let run_members = crate::landings::straight_run_members(inputs, recorder);
                let mut authored = AuthoredInterface {
                    explicit_interface: false,
                    ..Default::default()
                };
                let mut bound_lines = Vec::new();
                let local_stmts = recorder.local_line_statements.clone();
                for (decl_id, _) in local_stmts {
                    let decl = recorder.interface_decls[decl_id].clone();
                    if let TrackedDeclKind::LineAt {
                        line,
                        coord,
                        value: Some(at_nm),
                    } = decl.kind
                        && let Some((la, bl)) = resolve_line_at(
                            inputs,
                            recorder,
                            &run_members,
                            &[],
                            &line,
                            coord,
                            at_nm,
                            false,
                            String::new(),
                            &decl.place,
                            &mut errors,
                        )
                    {
                        authored.line_positions.push(la);
                        if let Some(b) = bl {
                            bound_lines.push(b);
                        }
                    }
                }
                if !authored.line_positions.is_empty() {
                    recorder.authored_interface = Some(authored);
                    recorder.bound_lines.extend(bound_lines);
                }
            }
            errors
        }
        Some(returned_id) => {
            // Returned `interface(...)` execution!
            let iface = recorder.interfaces[returned_id].clone();

            // 1. Reject any other constructed `interface(...)` that wasn't returned.
            for (id, other) in recorder.interfaces.iter().enumerate() {
                if id != returned_id {
                    errors.push(Diagnostic::at(
                        &other.place,
                        "unused `interface(...)` declaration: only one interface may be returned \
                         from `layout()`",
                    ));
                }
            }

            // 3. Enforce exact single-use on EVERY evaluated declaration.
            for decl in &recorder.interface_decls {
                if decl.consumers.is_empty() {
                    let hint = match &decl.kind {
                        TrackedDeclKind::Abut { .. } => {
                            "include it in the returned `interface(guarantees = [...])` instead of \
                             calling it as a standalone statement"
                        }
                        TrackedDeclKind::LineAt { .. } => {
                            "pass it to `statement(...)` or `interface(guarantees = [...])`"
                        }
                        _ => "include it in the returned `interface(...)`",
                    };
                    errors.push(Diagnostic::at(
                        &decl.place,
                        format!(
                            "unused `{}` declaration (constructed at line {}): {hint}",
                            decl.word(),
                            line_number(inputs, &decl.place)
                        ),
                    ));
                } else if decl.consumers.len() > 1 {
                    let first = line_number(inputs, &decl.consumers[0]);
                    let second = line_number(inputs, &decl.consumers[1]);
                    errors.push(Diagnostic::at(
                        &decl.consumers[1],
                        format!(
                            "duplicate use of `{}` declaration (constructed at line {}, first \
                             consumed at line {first}, consumed again at line {second}): each \
                             declaration must be consumed exactly once",
                            decl.word(),
                            line_number(inputs, &decl.place)
                        ),
                    ));
                }
            }

            if !errors.is_empty() {
                return errors;
            }

            // 4. Validate ports (including `forward` / `forward_group`) against
            //    module/subcell ports, static policies, private subcell rules,
            //    landmarks (unknown/cycles), guarantees, and local `line_at`.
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
            type PortSiteDecl = (String, Vec<ScriptAccessLeaf>, Place);
            enum ResolvedPortEntry {
                Explicit {
                    name: String,
                    named_sites: bool,
                    sites: Vec<PortSiteDecl>,
                    optional_sites: Vec<String>,
                    place: Place,
                },
                Forward {
                    name: String,
                    instance: String,
                    child_port: String,
                    from_group: Option<String>,
                    place: Place,
                },
            }
            impl ResolvedPortEntry {
                fn name(&self) -> &str {
                    match self {
                        ResolvedPortEntry::Explicit { name, .. }
                        | ResolvedPortEntry::Forward { name, .. } => name,
                    }
                }
                fn place(&self) -> &Place {
                    match self {
                        ResolvedPortEntry::Explicit { place, .. }
                        | ResolvedPortEntry::Forward { place, .. } => place,
                    }
                }
                fn source_desc(&self) -> String {
                    match self {
                        ResolvedPortEntry::Explicit { name, .. } => format!("port({name:?}, ...)"),
                        ResolvedPortEntry::Forward {
                            instance,
                            child_port,
                            from_group: None,
                            ..
                        } => format!("forward(\"{instance}.{child_port}\")"),
                        ResolvedPortEntry::Forward {
                            instance,
                            child_port,
                            from_group: Some(group),
                            ..
                        } => format!(
                            "`{instance}.{child_port}` from forward_group({instance:?}, {group:?})"
                        ),
                    }
                }
            }
            let direct_instances = match &inputs.module().body {
                Some(module::Body::Netlist(netlist)) => netlist.instances.as_slice(),
                _ => &[],
            };
            let mut port_entries: Vec<ResolvedPortEntry> = Vec::new();
            for &decl_id in &iface.ports {
                let decl = &recorder.interface_decls[decl_id];
                match &decl.kind {
                    TrackedDeclKind::Port {
                        name,
                        named_sites,
                        sites,
                        optional_sites,
                    } => {
                        port_entries.push(ResolvedPortEntry::Explicit {
                            name: name.clone(),
                            named_sites: *named_sites,
                            sites: sites.clone(),
                            optional_sites: optional_sites.clone(),
                            place: decl.place.clone(),
                        });
                    }
                    TrackedDeclKind::Forward {
                        instance,
                        child_port,
                    } => {
                        let Some(inst) = direct_instances.iter().find(|i| i.name == *instance)
                        else {
                            errors.push(Diagnostic::at(
                                &decl.place,
                                format!(
                                    "`forward(\"{instance}.{child_port}\")` names unknown direct \
                                     schematic instance {instance:?} of module {:?}",
                                    inputs.module().name
                                ),
                            ));
                            continue;
                        };
                        let Some(conn) = inst.connections.iter().find(|c| c.port == *child_port)
                        else {
                            errors.push(Diagnostic::at(
                                &decl.place,
                                format!(
                                    "`forward(\"{instance}.{child_port}\")` names unknown or \
                                     unconnected port {child_port:?} on instance {instance:?}"
                                ),
                            ));
                            continue;
                        };
                        if conn.net.is_empty() {
                            errors.push(Diagnostic::at(
                                &decl.place,
                                format!(
                                    "`forward(\"{instance}.{child_port}\")`: `{instance}.{child_port}` \
                                     is unconnected"
                                ),
                            ));
                            continue;
                        }
                        port_entries.push(ResolvedPortEntry::Forward {
                            name: conn.net.clone(),
                            instance: instance.clone(),
                            child_port: child_port.clone(),
                            from_group: None,
                            place: decl.place.clone(),
                        });
                    }
                    TrackedDeclKind::ForwardGroup {
                        instance,
                        group,
                        without,
                    } => match circuit::port_groups::instance_port_group(
                        inputs.package(),
                        inputs.module(),
                        instance,
                        group,
                    ) {
                        Err(err) => {
                            errors.push(Diagnostic::at(
                                &decl.place,
                                format!("`forward_group({instance:?}, {group:?})`: {err}"),
                            ));
                        }
                        Ok(members) => {
                            let member_names: BTreeSet<&str> =
                                members.iter().map(|m| m.port.name.as_str()).collect();
                            let mut without_ok = true;
                            for excluded in without {
                                if !member_names.contains(excluded.as_str()) {
                                    let avail: Vec<String> = members
                                        .iter()
                                        .map(|m| format!("{:?}", m.port.name))
                                        .collect();
                                    errors.push(Diagnostic::at(
                                        &decl.place,
                                        format!(
                                            "`forward_group({instance:?}, {group:?})` `without` \
                                             names unknown port {excluded:?} (group {group:?} \
                                             ports: {})",
                                            avail.join(", ")
                                        ),
                                    ));
                                    without_ok = false;
                                }
                            }
                            if !without_ok {
                                continue;
                            }
                            let without_set: BTreeSet<&str> =
                                without.iter().map(String::as_str).collect();
                            for member in members {
                                let port_name = member.port.name.as_str();
                                if without_set.contains(port_name) {
                                    continue;
                                }
                                let Some(net) = member.net else {
                                    errors.push(Diagnostic::at(
                                        &decl.place,
                                        format!(
                                            "`forward_group({instance:?}, {group:?})` member \
                                             `{instance}.{port_name}` is open/unconnected; exclude \
                                             it with `without = [{port_name:?}]`"
                                        ),
                                    ));
                                    continue;
                                };
                                port_entries.push(ResolvedPortEntry::Forward {
                                    name: net.to_string(),
                                    instance: instance.clone(),
                                    child_port: port_name.to_string(),
                                    from_group: Some(group.clone()),
                                    place: decl.place.clone(),
                                });
                            }
                        }
                    },
                    _ => {}
                }
            }

            let mut seen_ports: BTreeMap<String, (String, Place, bool)> = BTreeMap::new();
            for entry in &port_entries {
                let name = entry.name();
                let desc = entry.source_desc();
                let is_forward = matches!(entry, ResolvedPortEntry::Forward { .. });
                if let Some((first_desc, first_place, _)) = seen_ports.get(name) {
                    errors.push(Diagnostic::at(
                        entry.place(),
                        format!(
                            "destination port {name:?} is declared twice in `interface`: both \
                             {first_desc} (line {}) and {desc} target {name:?}",
                            line_number(inputs, first_place)
                        ),
                    ));
                } else {
                    seen_ports.insert(
                        name.to_string(),
                        (desc.clone(), entry.place().clone(), is_forward),
                    );
                }
                if !active_ports.contains(name) {
                    let without_hint = match entry {
                        ResolvedPortEntry::Forward {
                            child_port,
                            from_group: Some(_),
                            ..
                        } => format!(" (exclude it with `without = [{child_port:?}]`)"),
                        _ => String::new(),
                    };
                    let msg = if is_subcell {
                        format!(
                            "{desc} targets net {name:?}, which does not cross this private \
                             subcell's cut{without_hint}"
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
            if inputs.check_ports_pinned() || is_subcell {
                for &p in &active_ports {
                    if !seen_ports.contains_key(p) {
                        let msg = if is_subcell {
                            format!(
                                "crossing net {p:?} of this private subcell has no active \
                                 `port(...)` or `forward(...)` declaration in the returned \
                                 `interface`"
                            )
                        } else {
                            format!(
                                "port {p:?} of module {:?} has no `port(...)` or `forward(...)` \
                                 declaration in the returned `interface`",
                                inputs.module().name
                            )
                        };
                        errors.push(Diagnostic::at(&iface.place, msg));
                    }
                }
            }

            // Private subcells cannot author `requires_from_parent`.
            if is_subcell {
                for &decl_id in &iface.requires_from_parent {
                    let decl = &recorder.interface_decls[decl_id];
                    errors.push(Diagnostic::at(
                        &decl.place,
                        "private subcell `interface` cannot declare `requires_from_parent`: only \
                         blocks author `requires_from_parent`",
                    ));
                }
            }

            // Validate `connect(...)` policies (blocks only) and private `optional_sites`.
            let mut connects_by_port: BTreeMap<String, Vec<(ScriptConnectKind, Place)>> =
                BTreeMap::new();
            if !is_subcell {
                for &decl_id in &iface.requires_from_parent {
                    let decl = &recorder.interface_decls[decl_id];
                    let TrackedDeclKind::Connect { port, kind } = &decl.kind else {
                        continue;
                    };
                    match seen_ports.get(port) {
                        None => {
                            errors.push(Diagnostic::at(
                                &decl.place,
                                format!(
                                    "`connect` names port {port:?}, which is not declared in \
                                     `interface`"
                                ),
                            ));
                            continue;
                        }
                        Some((src_desc, _, true)) => {
                            errors.push(Diagnostic::at(
                                &decl.place,
                                format!(
                                    "`connect({port:?}, ...)` cannot attach a local requirement \
                                     to forwarded port {port:?} ({src_desc}): whole-pin forwards \
                                     inherit the child's connection requirements unchanged"
                                ),
                            ));
                            continue;
                        }
                        Some((_, _, false)) => {}
                    }
                    connects_by_port
                        .entry(port.clone())
                        .or_default()
                        .push((kind.clone(), decl.place.clone()));
                }
            }
            for entry in &port_entries {
                let ResolvedPortEntry::Explicit {
                    name: port_name,
                    named_sites,
                    sites,
                    optional_sites,
                    place: port_place,
                } = entry
                else {
                    continue;
                };
                let site_keys: Vec<String> = sites.iter().map(|(k, ..)| k.clone()).collect();
                if is_subcell {
                    if *named_sites {
                        for (_, msg) in physical_interface::check_private_port_optional_sites(
                            port_name,
                            0usize,
                            &site_keys,
                            optional_sites,
                        ) {
                            errors.push(Diagnostic::at(port_place, msg));
                        }
                    }
                    continue;
                }
                let connects_raw = connects_by_port.get(port_name).cloned().unwrap_or_default();
                let connects: Vec<physical_interface::AuthoredConnect<usize>> = connects_raw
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
                            ScriptConnectKind::AllSites => {
                                physical_interface::AuthoredConnectKind::AllSites
                            }
                        },
                        display: k.display_call(port_name),
                        location: format!("line {}", line_number(inputs, pl)),
                        source: idx + 1,
                    })
                    .collect();
                let input = physical_interface::AuthoredPortPolicyInput {
                    port: port_name,
                    port_source: 0usize,
                    named_sites: if *named_sites {
                        Some((site_keys.as_slice(), optional_sites.as_slice()))
                    } else {
                        None
                    },
                    connects: &connects,
                };
                for (src_idx, msg) in physical_interface::check_authored_port_policy(&input) {
                    let place = if src_idx == 0 {
                        port_place
                    } else {
                        &connects_raw[src_idx - 1].1
                    };
                    errors.push(Diagnostic::at(place, msg));
                }
            }

            // Validate landmark cycles.
            let lm_map: BTreeMap<&str, (&ScriptLine, &Place)> = iface
                .landmarks
                .iter()
                .map(|(n, l, p)| (n.as_str(), (l, p)))
                .collect();
            let mut visited: BTreeSet<&str> = BTreeSet::new();
            for (name, _, place) in &iface.landmarks {
                if visited.contains(name.as_str()) {
                    continue;
                }
                let mut chain: Vec<&str> = Vec::new();
                let mut cur = name.as_str();
                loop {
                    if let Some(pos) = chain.iter().position(|&c| c == cur) {
                        let mut cyc = chain[pos..].to_vec();
                        cyc.push(cur);
                        errors.push(Diagnostic::at(
                            place,
                            format!("cyclic landmark definition: {}", cyc.join(" -> ")),
                        ));
                        break;
                    }
                    if visited.contains(cur) {
                        break;
                    }
                    chain.push(cur);
                    if let Some((ScriptLine::Landmark { name: next, .. }, _)) = lm_map.get(cur) {
                        cur = next.as_str();
                        continue;
                    }
                    break;
                }
                for n in chain {
                    visited.insert(n);
                }
            }

            if !errors.is_empty() {
                return errors;
            }

            // 5. Build `AuthoredInterface`, `Expanded.bound_lines`, and `Graph.exports`.
            let run_members = crate::landings::straight_run_members(inputs, recorder);
            let mut authored = AuthoredInterface {
                explicit_interface: true,
                start: bound_u32(iface.place.call.start),
                end: bound_u32(iface.place.call.end),
                ..Default::default()
            };

            for entry in &port_entries {
                match entry {
                    ResolvedPortEntry::Explicit {
                        name: port_name,
                        named_sites,
                        sites,
                        optional_sites,
                        place: port_place,
                    } => {
                        let opt_set: BTreeSet<&str> =
                            optional_sites.iter().map(String::as_str).collect();
                        let mut tracker = PortExportTracker::default();
                        let mut authored_sites = Vec::with_capacity(sites.len());
                        for (key, leaves, site_place) in sites {
                            let mut proto_leaves = Vec::with_capacity(leaves.len());
                            for leaf in leaves {
                                if let Some(pl) = resolve_access_leaf(
                                    inputs,
                                    port_name,
                                    leaf,
                                    recorder,
                                    &run_members,
                                    &mut tracker,
                                    &mut errors,
                                ) {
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
                        recorder
                            .exports
                            .push((port_name.clone(), port_place.clone()));
                        authored.ports.push(AuthoredPort {
                            name: port_name.clone(),
                            named_sites: *named_sites,
                            sites: authored_sites,
                            start: bound_u32(port_place.call.start),
                            end: bound_u32(port_place.call.end),
                            ..Default::default()
                        });
                    }
                    ResolvedPortEntry::Forward {
                        name: port_name,
                        instance,
                        child_port,
                        from_group,
                        place: port_place,
                    } => {
                        if let Some(ap) = resolve_whole_forward(
                            inputs,
                            recorder,
                            port_name,
                            instance,
                            child_port,
                            from_group.as_deref(),
                            &entry.source_desc(),
                            port_place,
                            &mut errors,
                        ) {
                            recorder
                                .exports
                                .push((port_name.clone(), port_place.clone()));
                            authored.ports.push(ap);
                        }
                    }
                }
            }

            for (name, line, place) in &iface.landmarks {
                if let Some((al, _)) = resolve_script_line(
                    inputs,
                    recorder,
                    &run_members,
                    &iface.landmarks,
                    line,
                    false,
                    &mut errors,
                ) {
                    authored.landmarks.push(AuthoredLandmark {
                        name: name.clone(),
                        line: MessageField::some(al),
                        start: bound_u32(place.call.start),
                        end: bound_u32(place.call.end),
                        ..Default::default()
                    });
                }
            }

            let mut bound_lines = Vec::new();
            let mut guaranteed_landmarks: BTreeMap<String, Place> = BTreeMap::new();
            let mut seen_abut: BTreeMap<String, Place> = BTreeMap::new();
            let mut seen_continuables: BTreeMap<(String, String), Place> = BTreeMap::new();
            let mut seen_reaches: BTreeMap<(String, String, String), (Place, String)> =
                BTreeMap::new();
            for &decl_id in &iface.guarantees {
                let decl = recorder.interface_decls[decl_id].clone();
                match decl.kind {
                    TrackedDeclKind::Abut { edges } => {
                        for edge in edges {
                            if let Some(first) = seen_abut.get(&edge) {
                                errors.push(Diagnostic::at(
                                    &decl.place,
                                    format!(
                                        "`abut` names edge {edge:?} more than once in `guarantees` \
                                         (first at line {})",
                                        line_number(inputs, first)
                                    ),
                                ));
                            } else {
                                seen_abut.insert(edge.clone(), decl.place.clone());
                                authored.abut_edges.push(edge.clone());
                                if !recorder.abut.contains(&edge) {
                                    recorder.abut.push(edge);
                                }
                            }
                        }
                    }
                    TrackedDeclKind::LineAt {
                        line,
                        coord,
                        value: Some(at_nm),
                    } => {
                        let lm_name = match line.as_ref() {
                            ScriptLine::Landmark { name, .. } => name.clone(),
                            _ => String::new(),
                        };
                        if let Some(first) = guaranteed_landmarks.get(&lm_name) {
                            errors.push(Diagnostic::at(
                                &decl.place,
                                format!(
                                    "`guarantees` sets `line_at` on landmark {lm_name:?} more than \
                                     once (first at line {})",
                                    line_number(inputs, first)
                                ),
                            ));
                            continue;
                        }
                        guaranteed_landmarks.insert(lm_name.clone(), decl.place.clone());
                        if let Some((la, bl)) = resolve_line_at(
                            inputs,
                            recorder,
                            &run_members,
                            &iface.landmarks,
                            &line,
                            coord,
                            at_nm,
                            true,
                            lm_name,
                            &decl.place,
                            &mut errors,
                        ) {
                            authored.line_positions.push(la);
                            if let Some(b) = bl {
                                bound_lines.push(b);
                            }
                        }
                    }
                    TrackedDeclKind::LineAt { value: None, .. } => {}
                    TrackedDeclKind::Continuable {
                        port,
                        site,
                        along,
                        to,
                    } => {
                        let Some(ap) = authored.ports.iter().find(|p| p.name == port) else {
                            errors.push(Diagnostic::at(
                                &decl.place,
                                format!(
                                    "`continuable` references unknown or inactive port {port:?}"
                                ),
                            ));
                            continue;
                        };
                        let resolved_site = match &site {
                            Some(req) => {
                                if !ap.named_sites {
                                    errors.push(Diagnostic::at(
                                        &decl.place,
                                        format!(
                                            "`continuable` on port {port:?} specifies `site = \
                                             {req:?}`, but port {port:?} has a single unnamed \
                                             site: omit `site`"
                                        ),
                                    ));
                                    continue;
                                }
                                if !ap.sites.iter().any(|s| s.key == *req) {
                                    let keys: Vec<String> =
                                        ap.sites.iter().map(|s| format!("{:?}", s.key)).collect();
                                    errors.push(Diagnostic::at(
                                        &decl.place,
                                        format!(
                                            "`continuable` on port {port:?} references unknown \
                                             site {req:?} (available sites: {})",
                                            keys.join(", ")
                                        ),
                                    ));
                                    continue;
                                }
                                req.clone()
                            }
                            None => {
                                if ap.sites.len() == 1 {
                                    ap.sites[0].key.clone()
                                } else if ap.sites.is_empty() {
                                    errors.push(Diagnostic::at(
                                        &decl.place,
                                        format!(
                                            "`continuable` on port {port:?} has no active site \
                                             to bind"
                                        ),
                                    ));
                                    continue;
                                } else {
                                    let keys: Vec<String> =
                                        ap.sites.iter().map(|s| format!("{:?}", s.key)).collect();
                                    errors.push(Diagnostic::at(
                                        &decl.place,
                                        format!(
                                            "`continuable` on multi-site port {port:?} requires \
                                             `site = ...` (available sites: {})",
                                            keys.join(", ")
                                        ),
                                    ));
                                    continue;
                                }
                            }
                        };
                        if let Some(first) =
                            seen_continuables.get(&(port.clone(), resolved_site.clone()))
                        {
                            let site_desc = if resolved_site.is_empty() {
                                String::new()
                            } else {
                                format!(" site {resolved_site:?}")
                            };
                            errors.push(Diagnostic::at(
                                &decl.place,
                                format!(
                                    "duplicate active `continuable` guarantee on port \
                                     {port:?}{site_desc} (first at line {}): one site offers at \
                                     most one continuable conductor",
                                    line_number(inputs, first)
                                ),
                            ));
                            continue;
                        }
                        seen_continuables
                            .insert((port.clone(), resolved_site.clone()), decl.place.clone());
                        let along_leaf = if let Some(leaf) = along {
                            let mut noop = PortExportTracker {
                                suppress_exports: true,
                                ..Default::default()
                            };
                            let Some(resolved) = resolve_access_leaf(
                                inputs,
                                &port,
                                &leaf,
                                recorder,
                                &run_members,
                                &mut noop,
                                &mut errors,
                            ) else {
                                continue;
                            };
                            MessageField::some(resolved)
                        } else {
                            MessageField::none()
                        };
                        let label = if resolved_site.is_empty() {
                            format!("continuable({port:?})")
                        } else {
                            format!("continuable({port:?}, site = {resolved_site:?})")
                        };
                        authored.continuables.push(AuthoredContinuable {
                            port,
                            site_key: resolved_site,
                            site_explicit: site.is_some(),
                            to_edge: to.unwrap_or_default(),
                            along: along_leaf,
                            label,
                            start: bound_u32(decl.place.call.start),
                            end: bound_u32(decl.place.call.end),
                            ..Default::default()
                        });
                    }
                    TrackedDeclKind::Reaches {
                        port,
                        to,
                        site,
                        along,
                    } => {
                        emit_authored_reaches(
                            inputs,
                            recorder,
                            &run_members,
                            &mut authored,
                            &mut seen_reaches,
                            port,
                            to,
                            site,
                            along,
                            None,
                            &decl.place,
                            &mut errors,
                        );
                    }
                    TrackedDeclKind::ReachesGroup { group, to } => {
                        if is_subcell {
                            errors.push(Diagnostic::at(
                                &decl.place,
                                format!(
                                    "`reaches_group({group:?})` cannot be used in a private \
                                     subcell: private subcells have no local schematic port \
                                     groups; declare `reaches(...)` individually instead"
                                ),
                            ));
                            continue;
                        }
                        let members =
                            match circuit::port_groups::lookup(&inputs.module().ports, &group) {
                                Ok(members) => members,
                                Err(err) => {
                                    errors.push(Diagnostic::at(
                                        &decl.place,
                                        format!("`reaches_group({group:?})`: {err}"),
                                    ));
                                    continue;
                                }
                            };
                        for member in members {
                            emit_authored_reaches(
                                inputs,
                                recorder,
                                &run_members,
                                &mut authored,
                                &mut seen_reaches,
                                member.name.clone(),
                                to.clone(),
                                None,
                                None,
                                Some(group.clone()),
                                &decl.place,
                                &mut errors,
                            );
                        }
                    }
                    _ => {}
                }
            }

            let local_stmts = recorder.local_line_statements.clone();
            for (decl_id, _) in local_stmts {
                let decl = recorder.interface_decls[decl_id].clone();
                if let TrackedDeclKind::LineAt {
                    line,
                    coord,
                    value: Some(at_nm),
                } = decl.kind
                    && let Some((la, bl)) = resolve_line_at(
                        inputs,
                        recorder,
                        &run_members,
                        &iface.landmarks,
                        &line,
                        coord,
                        at_nm,
                        false,
                        String::new(),
                        &decl.place,
                        &mut errors,
                    )
                {
                    authored.line_positions.push(la);
                    if let Some(b) = bl {
                        bound_lines.push(b);
                    }
                }
            }

            for &decl_id in &iface.requires_from_parent {
                let decl = &recorder.interface_decls[decl_id];
                if let TrackedDeclKind::Connect { port, kind } = &decl.kind {
                    let proto_kind = match kind {
                        ScriptConnectKind::AllOf(keys) => {
                            authored_connect::Kind::AllOf(Box::new(AuthoredSiteKeys {
                                keys: keys.clone(),
                                ..Default::default()
                            }))
                        }
                        ScriptConnectKind::AnyOf(keys) => {
                            authored_connect::Kind::AnyOf(Box::new(AuthoredSiteKeys {
                                keys: keys.clone(),
                                ..Default::default()
                            }))
                        }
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

            recorder.authored_interface = Some(authored);
            recorder.bound_lines.extend(bound_lines);
            errors
        }
    }
}

#[cfg(test)]
#[path = "finalize_tests.rs"]
mod tests;
