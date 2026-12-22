// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checks of `interface(...)` ([`Checker::check_interface`]): that its
//! ports are the block's or the cut's, its landmarks, guarantees and
//! requirements, and its forwards through private subcells, whose own
//! interfaces [`SubcellInterfaceInfo`] sums up.

use std::collections::{BTreeMap, BTreeSet};

use formulas::Diagnostic;

use crate::document::Span;
use crate::facts::Facts;
use crate::variant::*;

use super::Checker;

#[cfg(test)]
#[path = "interface_tests.rs"]
mod tests;

/// Summary of one resolved private subcell's explicit `interface(...)` used
/// by enclosing scopes to enforce whole-forward chains and produce rich
/// diagnostics when an enclosing layout tries to reach through a private cut.
#[derive(Clone, Debug, Default)]
pub(crate) struct SubcellInterfaceInfo {
    pub has_interface: bool,
    pub ports: BTreeMap<String, SubcellPortInfo>,
    pub landmarks: Vec<String>,
}

/// How a private subcell's `interface(...)` exposes one crossing net.
#[derive(Clone, Debug)]
pub(crate) enum SubcellPortInfo {
    Explicit {
        site_keys: Vec<String>,
    },
    WholeForward {
        instance: String,
        child_port: String,
    },
}

impl SubcellInterfaceInfo {
    pub(crate) fn from_variant(variant: &Variant) -> Self {
        let Some(iface) = variant.interface.as_ref() else {
            return Self::default();
        };
        let mut ports = BTreeMap::new();
        for port in &iface.ports {
            let info = match &port.body {
                PortBody::Single(_) => SubcellPortInfo::Explicit {
                    site_keys: Vec::new(),
                },
                PortBody::Sites { sites, .. } => SubcellPortInfo::Explicit {
                    site_keys: sites.iter().map(|s| s.key.clone()).collect(),
                },
                PortBody::Forward {
                    instance,
                    child_port,
                    ..
                } => SubcellPortInfo::WholeForward {
                    instance: instance.clone(),
                    child_port: child_port.clone(),
                },
            };
            ports.insert(port.name.clone(), info);
        }
        let landmarks = iface.landmarks.iter().map(|l| l.name.clone()).collect();
        Self {
            has_interface: true,
            ports,
            landmarks,
        }
    }
}

/// Checks that the block's own layout pins or passes through every port of
/// `facts.ports`, so a missing pin fails in the front end before lowering
/// rather than in `Layout.finish` after it. Skipped for a subcell
/// (`facts.cut`, whose cut ports are checked by `parts::check_tree` and
/// `resolve_derived`) and for partial-layout unit fixtures
/// (`!facts.check_ports_pinned`).
pub(crate) fn ports_pinned(variant: &Variant, facts: &Facts, range: Span) -> Vec<Diagnostic> {
    if facts.cut || !facts.check_ports_pinned {
        return Vec::new();
    }
    let exported: BTreeSet<String> = variant.exports().into_iter().collect();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut missing: Vec<&str> = Vec::new();
    // List missing ports in the schematic's declared port order first,
    // then any synthetic port present only in `facts.ports`.
    for port in &facts.module.ports {
        let name = port.name.as_str();
        if facts.ports.contains_key(name) && seen.insert(name) && !exported.contains(name) {
            missing.push(name);
        }
    }
    for name in facts.ports.keys().map(String::as_str) {
        if seen.insert(name) && !exported.contains(name) {
            missing.push(name);
        }
    }
    if missing.is_empty() {
        if variant.interface.is_none() {
            return vec![Diagnostic::new(
                range,
                "the layout has no `interface(...)`: declare `interface = interface(ports = [])` \
                 on `layout(...)`",
            )];
        }
        return Vec::new();
    }
    let quoted: Vec<String> = missing.iter().map(|name| format!("{name:?}")).collect();
    let message = match quoted.as_slice() {
        [one] => format!("the port {one} has no pin: declare it in `interface(ports = [...])`"),
        many => format!(
            "the ports {} have no pin: declare each in `interface(ports = [...])`",
            many.join(", ")
        ),
    };
    vec![Diagnostic::new(range, message)]
}

impl<'a> Checker<'a> {
    /// Find active `Cells` rows placing schematic instance `inst`, returning
    /// `(row_id, frame_index)` pairs.
    pub(super) fn placed_cell_instance_rows(&self, inst: &str) -> Vec<(Id, usize)> {
        let mut found = Vec::new();
        for (i, thing) in self.v.things.iter().enumerate() {
            if let Def::Cells(cells) = &thing.def
                && cells.subcell.is_none()
                && cells.pattern.half(None).iter().any(|name| *name == inst)
                && let Some(frame) = thing.frame
            {
                found.push((Id(i as u32), frame));
            }
        }
        found
    }

    /// If schematic instance `inst` is owned by an active private subcell row
    /// in this scope, return `(row_id, subcell_name)`.
    pub(super) fn intervening_subcell_for_instance(&self, inst: &str) -> Option<(Id, &str)> {
        for (i, thing) in self.v.things.iter().enumerate() {
            if let Def::Cells(cells) = &thing.def
                && let Some(sub) = cells.subcell.as_deref()
                && self
                    .v
                    .callees
                    .iter()
                    .any(|p| p.name == sub && p.instances.iter().any(|x| x == inst))
            {
                return Some((Id(i as u32), sub));
            }
        }
        None
    }

    /// Formatted list of explicit site keys declared by private subcell `sub`
    /// on crossing net `net`, when known from whole-file resolution.
    pub(super) fn subcell_site_keys_hint(&self, sub: &str, net: &str) -> Option<String> {
        let info = self.subcell_interfaces.get(sub)?;
        if !info.has_interface {
            return None;
        }
        match info.ports.get(net)? {
            SubcellPortInfo::Explicit { site_keys } if site_keys.is_empty() => {
                Some("<single unnamed site>".to_string())
            }
            SubcellPortInfo::Explicit { site_keys } => Some(
                site_keys
                    .iter()
                    .map(|k| format!("{k:?}"))
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            SubcellPortInfo::WholeForward {
                instance,
                child_port,
            } => Some(format!("whole-forwarded from `{instance}.{child_port}`")),
        }
    }

    /// Formatted list of landmarks declared by private subcell `sub`, when
    /// known from whole-file resolution.
    pub(super) fn subcell_landmarks_hint(&self, sub: &str) -> Option<String> {
        let info = self.subcell_interfaces.get(sub)?;
        if !info.has_interface {
            return None;
        }
        if info.landmarks.is_empty() {
            Some("none".to_string())
        } else {
            Some(
                info.landmarks
                    .iter()
                    .map(|l| format!("{l:?}"))
                    .collect::<Vec<_>>()
                    .join(", "),
            )
        }
    }

    /// Check an explicit `interface = interface(...)` declaration: active port
    /// coverage, whole-pin/group forwards, access expressions, landmark
    /// acyclicity, guarantees, optional_sites, and multi-site connection
    /// policies.
    pub(super) fn check_interface(&mut self) {
        let Some(iface) = self.v.interface.as_ref() else {
            return;
        };

        // 1. Check declared ports against the active boundary (schematic ports
        //    at block scope, crossing nets `part.ports` at private cut scope).
        let mut seen_ports: BTreeMap<&str, &PortDecl> = BTreeMap::new();
        for port in &iface.ports {
            if let Some(&first) = seen_ports.get(port.name.as_str()) {
                self.fail(
                    port.range,
                    format!(
                        "port {:?} is declared more than once in `interface`: {} collides with \
                         earlier {} (at byte {})",
                        port.name,
                        port.source_desc(),
                        first.source_desc(),
                        first.range.start
                    ),
                );
            } else {
                seen_ports.insert(port.name.as_str(), port);
            }
            let port_allowed = self.facts.ports.contains_key(&port.name)
                || (!self.facts.cut
                    && !self.facts.check_ports_pinned
                    && self.facts.net_problem(&port.name).is_none());
            if !port_allowed {
                match &port.body {
                    PortBody::Forward {
                        instance,
                        child_port,
                        from_group,
                    } => {
                        let without_hint = if from_group.is_some() {
                            format!(": exclude it with `without = [{child_port:?}]`")
                        } else {
                            String::new()
                        };
                        if self.facts.cut {
                            self.fail(
                                port.range,
                                format!(
                                    "{} forwards `{instance}.{child_port}` to internal net {:?}, \
                                     which does not cross this private subcell's cut{without_hint}",
                                    port.source_desc(),
                                    port.name
                                ),
                            );
                        } else {
                            self.fail(
                                port.range,
                                format!(
                                    "{} forwards `{instance}.{child_port}` to internal net {:?}, \
                                     which is not a port of schematic module {:?}{without_hint}",
                                    port.source_desc(),
                                    port.name,
                                    self.facts.module.name
                                ),
                            );
                        }
                    }
                    _ => {
                        if self.facts.cut {
                            self.fail(
                                port.range,
                                format!(
                                    "port {:?} in `interface` does not cross this private \
                                     subcell's cut",
                                    port.name
                                ),
                            );
                        } else {
                            self.fail(
                                port.range,
                                format!(
                                    "port {:?} in `interface` is not a port of the schematic \
                                     module {:?}",
                                    port.name, self.facts.module.name
                                ),
                            );
                        }
                    }
                }
                continue;
            }
            match &port.body {
                PortBody::Single(access) => {
                    self.check_access_expr(&port.name, access);
                }
                PortBody::Sites { sites, .. } => {
                    for site in sites {
                        self.check_access_expr(&port.name, &site.access);
                    }
                }
                PortBody::Forward {
                    instance,
                    child_port,
                    from_group,
                } => {
                    self.check_forward_placement(
                        &port.name,
                        &port.source_desc(),
                        instance,
                        child_port,
                        from_group.as_deref(),
                        port.range,
                    );
                }
            }
        }
        if self.facts.cut || self.facts.check_ports_pinned {
            for name in self.facts.ports.keys() {
                if !seen_ports.contains_key(name.as_str()) {
                    if self.facts.cut {
                        self.fail(
                            iface.range,
                            format!(
                                "crossing net {name:?} of this private subcell has no active \
                                 `port(...)` or `forward(...)` declaration in `interface`"
                            ),
                        );
                    } else {
                        self.fail(
                            iface.range,
                            format!(
                                "schematic port {name:?} has no active `port(...)` or \
                                 `forward(...)` declaration in `interface`"
                            ),
                        );
                    }
                }
            }
        }

        // 2. Check landmarks: validate referenced lines and detect cycles.
        let landmark_map: BTreeMap<&str, &LandmarkDecl> = iface
            .landmarks
            .iter()
            .map(|l| (l.name.as_str(), l))
            .collect();
        for lm in &iface.landmarks {
            self.check_line_expr(&lm.line);
        }
        let mut visited: BTreeSet<&str> = BTreeSet::new();
        for lm in &iface.landmarks {
            if visited.contains(lm.name.as_str()) {
                continue;
            }
            let mut chain: Vec<&str> = Vec::new();
            let mut cur_name = lm.name.as_str();
            loop {
                if let Some(pos) = chain.iter().position(|&n| n == cur_name) {
                    let mut cycle: Vec<&str> = chain[pos..].to_vec();
                    cycle.push(cur_name);
                    self.fail(
                        lm.name_range,
                        format!("cyclic landmark definition: {}", cycle.join(" -> ")),
                    );
                    break;
                }
                if visited.contains(cur_name) {
                    break;
                }
                chain.push(cur_name);
                if let Some(decl) = landmark_map.get(cur_name)
                    && let LineExpr::Landmark { name: next, .. } = &decl.line
                {
                    cur_name = next.as_str();
                    continue;
                }
                break;
            }
            for name in chain {
                visited.insert(name);
            }
        }

        // 3. Check guarantees (`abut`, `line_at`, `continuable`, and `reaches`).
        let mut abut_edges: BTreeMap<Edge, Span> = BTreeMap::new();
        let mut guaranteed_landmarks: BTreeMap<&str, Span> = BTreeMap::new();
        let mut continuable_sites: BTreeMap<(&str, Option<&str>), Span> = BTreeMap::new();
        let mut reaches_offers: BTreeMap<(&str, Option<&str>, Edge), (Span, String)> =
            BTreeMap::new();
        for g in &iface.guarantees {
            match &g.kind {
                GuaranteeKind::Abut { edges } => {
                    for &edge in edges {
                        if let Some(&first) = abut_edges.get(&edge) {
                            self.fail(
                                g.range,
                                format!(
                                    "`abut` names edge {edge:?} more than once in `guarantees` \
                                     (first at byte {})",
                                    first.start
                                ),
                            );
                        } else {
                            abut_edges.insert(edge, g.range);
                        }
                    }
                }
                GuaranteeKind::LineAt(spec) => {
                    self.check_line_at(spec);
                    if let LineExpr::Landmark { name, .. } = &spec.line {
                        if let Some(&first) = guaranteed_landmarks.get(name.as_str()) {
                            self.fail(
                                spec.range,
                                format!(
                                    "`guarantees` sets `line_at` on landmark {name:?} more than \
                                     once (first at byte {})",
                                    first.start
                                ),
                            );
                        } else {
                            guaranteed_landmarks.insert(name.as_str(), spec.range);
                        }
                    }
                }
                GuaranteeKind::Continuable {
                    port,
                    site,
                    along,
                    to: _,
                } => {
                    if let Some(key) = site.as_deref()
                        && key.is_empty()
                    {
                        self.fail(
                            g.range,
                            format!(
                                "`continuable({port:?})` passed an empty `site` key; omit `site` \
                                 to select a port's sole site"
                            ),
                        );
                        continue;
                    }
                    let Some(&port_decl) = seen_ports.get(port.as_str()) else {
                        self.fail(
                            g.range,
                            format!(
                                "`continuable({port:?})` references port {port:?}, which has no \
                                 active `port(...)` or `forward(...)` declaration in `interface`"
                            ),
                        );
                        continue;
                    };
                    let resolved_site: Option<Option<&str>> = match &port_decl.body {
                        PortBody::Single(_) => {
                            if let Some(key) = site.as_deref() {
                                self.fail(
                                    g.range,
                                    format!(
                                        "`continuable({port:?}, site = {key:?})`: port {port:?} \
                                         has a single unnamed site; omit `site`"
                                    ),
                                );
                                None
                            } else {
                                Some(Some(""))
                            }
                        }
                        PortBody::Sites { sites, .. } => {
                            if let Some(key) = site.as_deref() {
                                if sites.iter().any(|s| s.key == key) {
                                    Some(Some(key))
                                } else {
                                    let available: Vec<String> =
                                        sites.iter().map(|s| format!("{:?}", s.key)).collect();
                                    self.fail(
                                        g.range,
                                        format!(
                                            "`continuable({port:?}, site = {key:?})` names unknown \
                                             site {key:?} (available sites: {})",
                                            available.join(", ")
                                        ),
                                    );
                                    None
                                }
                            } else if sites.len() == 1 {
                                Some(Some(sites[0].key.as_str()))
                            } else {
                                let available: Vec<String> =
                                    sites.iter().map(|s| format!("{:?}", s.key)).collect();
                                self.fail(
                                    g.range,
                                    format!(
                                        "`continuable({port:?})` omits `site`, which is ambiguous \
                                         because port {port:?} declares {} sites ({})",
                                        sites.len(),
                                        available.join(", ")
                                    ),
                                );
                                None
                            }
                        }
                        PortBody::Forward { .. } => {
                            // Forwarded port site keys are resolved against placed child
                            // interfaces during expansion.
                            Some(site.as_deref())
                        }
                    };
                    if let Some(resolved_key) = resolved_site {
                        if let Some(&first) = continuable_sites.get(&(port.as_str(), resolved_key))
                        {
                            let site_desc = match resolved_key {
                                Some("") | None => String::new(),
                                Some(k) => format!(" site {k:?}"),
                            };
                            self.fail(
                                g.range,
                                format!(
                                    "`guarantees` declares a second active `continuable` on port \
                                     {port:?}{site_desc} (first at byte {}): each site accepts at \
                                     most one active `continuable` guarantee",
                                    first.start
                                ),
                            );
                        } else {
                            continuable_sites.insert((port.as_str(), resolved_key), g.range);
                        }
                    }
                    if let Some(access) = along {
                        if matches!(access.as_ref(), AccessExpr::Union { .. }) {
                            self.fail(
                                access.range(),
                                "`continuable`'s `along` must name a single straight run, piece, \
                                 or placed site, not `union(...)`",
                            );
                        } else {
                            self.check_access_expr(port, access);
                        }
                    }
                }
                GuaranteeKind::Reaches {
                    port,
                    to,
                    site,
                    along,
                    from_group,
                } => {
                    let decl_label = match (from_group.as_deref(), site.as_deref()) {
                        (Some(group), _) => {
                            format!("`reaches_group({group:?})` (member {port:?})")
                        }
                        (None, Some(k)) => format!("`reaches({port:?}, site = {k:?})`"),
                        (None, None) => format!("`reaches({port:?})`"),
                    };
                    if let Some(key) = site.as_deref()
                        && key.is_empty()
                    {
                        self.fail(
                            g.range,
                            format!(
                                "{decl_label} passed an empty `site` key; omit `site` to select a \
                                 port's sole site"
                            ),
                        );
                        continue;
                    }
                    let has_h = to.iter().any(|e| matches!(e, Edge::Left | Edge::Right));
                    let has_v = to.iter().any(|e| matches!(e, Edge::Top | Edge::Bottom));
                    if has_h && has_v {
                        let listed: Vec<String> =
                            to.iter().map(|e| format!("{:?}", e.as_str())).collect();
                        self.fail(
                            g.range,
                            format!(
                                "{decl_label}: `to = [{}]` mixes horizontal and vertical outline \
                                 edges: one site's designated strip can only run normal to \
                                 opposite sides along a single axis",
                                listed.join(", ")
                            ),
                        );
                        continue;
                    }
                    let Some(&port_decl) = seen_ports.get(port.as_str()) else {
                        self.fail(
                            g.range,
                            format!(
                                "{decl_label} references port {port:?}, which has no active \
                                 `port(...)` or `forward(...)` declaration in `interface`"
                            ),
                        );
                        continue;
                    };
                    let resolved_site: Option<Option<&str>> = match &port_decl.body {
                        PortBody::Single(_) => {
                            if site.is_some() {
                                self.fail(
                                    g.range,
                                    format!(
                                        "{decl_label}: port {port:?} has a single unnamed site; \
                                         omit `site`"
                                    ),
                                );
                                None
                            } else {
                                Some(Some(""))
                            }
                        }
                        PortBody::Sites { sites, .. } => {
                            if let Some(key) = site.as_deref() {
                                if sites.iter().any(|s| s.key == key) {
                                    Some(Some(key))
                                } else {
                                    let available: Vec<String> =
                                        sites.iter().map(|s| format!("{:?}", s.key)).collect();
                                    self.fail(
                                        g.range,
                                        format!(
                                            "{decl_label} names unknown site {key:?} (available \
                                             sites: {})",
                                            available.join(", ")
                                        ),
                                    );
                                    None
                                }
                            } else if sites.len() == 1 {
                                Some(Some(sites[0].key.as_str()))
                            } else {
                                let available: Vec<String> =
                                    sites.iter().map(|s| format!("{:?}", s.key)).collect();
                                if let Some(group) = from_group.as_deref() {
                                    self.fail(
                                        g.range,
                                        format!(
                                            "`reaches_group({group:?})` member {port:?} declares \
                                             {} sites ({}): `reaches_group` requires exactly one \
                                             site on each member port; declare individual \
                                             `reaches({port:?}, site = ..., to = ...)` guarantees \
                                             instead",
                                            sites.len(),
                                            available.join(", ")
                                        ),
                                    );
                                } else {
                                    self.fail(
                                        g.range,
                                        format!(
                                            "{decl_label} omits `site`, which is ambiguous because \
                                             port {port:?} declares {} sites ({})",
                                            sites.len(),
                                            available.join(", ")
                                        ),
                                    );
                                }
                                None
                            }
                        }
                        PortBody::Forward { .. } => {
                            // Forwarded port site keys (and `reaches_group` single-site
                            // requirement) are resolved against placed child interfaces during
                            // expansion.
                            Some(site.as_deref())
                        }
                    };
                    if let Some(resolved_key) = resolved_site {
                        for &edge in to {
                            if let Some((first_span, first_label)) =
                                reaches_offers.get(&(port.as_str(), resolved_key, edge))
                            {
                                let site_desc = match resolved_key {
                                    Some("") | None => String::new(),
                                    Some(k) => format!(" site {k:?}"),
                                };
                                self.fail(
                                    g.range,
                                    format!(
                                        "duplicate explicit mating offer on port {port:?}{site_desc} \
                                         side {:?}: {decl_label} conflicts with earlier \
                                         {first_label} (at byte {})",
                                        edge.as_str(),
                                        first_span.start
                                    ),
                                );
                            } else {
                                reaches_offers.insert(
                                    (port.as_str(), resolved_key, edge),
                                    (g.range, decl_label.clone()),
                                );
                            }
                        }
                    }
                    if let Some(access) = along {
                        if matches!(access.as_ref(), AccessExpr::Union { .. }) {
                            self.fail(
                                access.range(),
                                "`reaches`'s `along` must name a single straight run, piece, or \
                                 placed site, not `union(...)`",
                            );
                        } else {
                            self.check_access_expr(port, access);
                        }
                    }
                }
            }
        }

        // 4. Private subcells cannot author `requires_from_parent`, and check
        //    explicit `optional_sites` rules directly.
        if self.facts.cut {
            for req in &iface.requires_from_parent {
                self.fail(
                    req.range,
                    "private subcell `interface` cannot declare `requires_from_parent`: only \
                     blocks author parent wiring requirements",
                );
            }
            for port in &iface.ports {
                if let PortBody::Sites {
                    sites,
                    optional_sites,
                    range,
                } = &port.body
                {
                    let site_keys: Vec<String> = sites.iter().map(|s| s.key.clone()).collect();
                    for (span, msg) in physical_interface::check_private_port_optional_sites(
                        &port.name,
                        *range,
                        &site_keys,
                        optional_sites,
                    ) {
                        self.fail(span, msg);
                    }
                }
            }
            return;
        }

        // 5. Block scope: check `requires_from_parent` (`connect` policies),
        //    rejecting local `connect(...)` attached to whole-forwarded ports.
        let mut connects_by_port: BTreeMap<&str, Vec<&ConnectDecl>> = BTreeMap::new();
        for req in &iface.requires_from_parent {
            let Some(&port_decl) = seen_ports.get(req.port.as_str()) else {
                self.fail(
                    req.range,
                    format!(
                        "`connect` names port {:?}, which has no active `port(...)` declaration \
                         in `interface`",
                        req.port
                    ),
                );
                continue;
            };
            if matches!(port_decl.body, PortBody::Forward { .. }) {
                self.fail(
                    req.range,
                    format!(
                        "cannot attach local `connect(...)` requirement to whole-forwarded port \
                         {:?} (from {}): whole-forwarded ports inherit child requirements \
                         unchanged",
                        req.port,
                        port_decl.source_desc()
                    ),
                );
                continue;
            }
            connects_by_port
                .entry(req.port.as_str())
                .or_default()
                .push(req);
        }
        for port in &iface.ports {
            if matches!(port.body, PortBody::Forward { .. }) {
                continue;
            }
            let named_sites_owned: Option<(Vec<String>, Vec<String>)> = match &port.body {
                PortBody::Single(_) | PortBody::Forward { .. } => None,
                PortBody::Sites {
                    sites,
                    optional_sites,
                    ..
                } => Some((
                    sites.iter().map(|s| s.key.clone()).collect(),
                    optional_sites.clone(),
                )),
            };
            let connects: Vec<physical_interface::AuthoredConnect<Span>> = connects_by_port
                .get(port.name.as_str())
                .map(|list| {
                    list.iter()
                        .map(|c| physical_interface::AuthoredConnect {
                            kind: match &c.kind {
                                ConnectKind::AllOf(s) => {
                                    physical_interface::AuthoredConnectKind::AllOf(s.clone())
                                }
                                ConnectKind::AnyOf(s) => {
                                    physical_interface::AuthoredConnectKind::AnyOf(s.clone())
                                }
                                ConnectKind::AllSites => {
                                    physical_interface::AuthoredConnectKind::AllSites
                                }
                            },
                            display: c.display_call(),
                            location: format!("byte {}", c.range.start),
                            source: c.range,
                        })
                        .collect()
                })
                .unwrap_or_default();
            let input = physical_interface::AuthoredPortPolicyInput {
                port: &port.name,
                port_source: port.range,
                named_sites: named_sites_owned
                    .as_ref()
                    .map(|(s, o)| (s.as_slice(), o.as_slice())),
                connects: &connects,
            };
            for (span, msg) in physical_interface::check_authored_port_policy(&input) {
                self.fail(span, msg);
            }
        }
    }

    /// Validates that a whole-pin forward (`forward` or `forward_group` member)
    /// finds its schematic instance either in an immediate `cells` row or
    /// through an unbroken chain of whole forwards across every intervening
    /// private subcell cut.
    fn check_forward_placement(
        &mut self,
        dest_net: &str,
        source_desc: &str,
        instance: &str,
        child_port: &str,
        from_group: Option<&str>,
        range: Span,
    ) {
        let rows = self.placed_cell_instance_rows(instance);
        if rows.len() == 1 {
            return;
        }
        if rows.len() > 1 {
            self.fail(
                range,
                format!(
                    "{source_desc} names instance {instance:?}, which appears in more than one \
                     active row of cells"
                ),
            );
            return;
        }
        let Some((row_id, sub)) = self.intervening_subcell_for_instance(instance) else {
            self.fail(
                range,
                format!(
                    "{source_desc} names instance {instance:?}, which is not placed in any active \
                     row of cells or private subcell in this scope"
                ),
            );
            return;
        };
        let row_name = self.name(row_id);
        let Some(info) = self.subcell_interfaces.get(sub) else {
            // Derived source mode: full chain verification runs during expansion
            // against the placed subcell's `PhysicalInterface`.
            return;
        };
        if !info.has_interface {
            self.fail(
                range,
                format!(
                    "{source_desc} cannot whole-forward `{instance}.{child_port}` through private \
                     subcell `{sub}` placed in {row_name}: `{sub}` does not declare an explicit \
                     `interface(...)` that whole-forwards `{instance}.{child_port}`"
                ),
            );
            return;
        }
        match info.ports.get(dest_net) {
            Some(SubcellPortInfo::WholeForward {
                instance: wf_inst,
                child_port: wf_port,
            }) if wf_inst == instance && wf_port == child_port => {}
            Some(SubcellPortInfo::Explicit { site_keys }) => {
                let keys_desc = if site_keys.is_empty() {
                    "<single unnamed site>".to_string()
                } else {
                    site_keys
                        .iter()
                        .map(|k| format!("{k:?}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                let suggest = if let Some(group) = from_group {
                    format!(
                        "exclude rewritten member `{instance}.{child_port}` with \
                         `forward_group({instance:?}, {group:?}, without = [{child_port:?}])` and \
                         declare `port({dest_net:?}, contact_set({row_name}, {dest_net:?}, ...))`"
                    )
                } else {
                    format!(
                        "use `port({dest_net:?}, contact_set({row_name}, {dest_net:?}, ...))` \
                         instead"
                    )
                };
                self.fail(
                    range,
                    format!(
                        "{source_desc} cannot whole-forward `{instance}.{child_port}` through \
                         private subcell `{sub}` placed in {row_name}: `{sub}` declares an \
                         explicit `port({dest_net:?}, ...)` (site keys: {keys_desc}), which \
                         breaks the whole-forward chain; {suggest}"
                    ),
                );
            }
            Some(SubcellPortInfo::WholeForward {
                instance: wf_inst,
                child_port: wf_port,
            }) => {
                self.fail(
                    range,
                    format!(
                        "{source_desc} cannot whole-forward `{instance}.{child_port}` through \
                         private subcell `{sub}` placed in {row_name}: `{sub}` whole-forwards \
                         {dest_net:?} from `{wf_inst}.{wf_port}`, not `{instance}.{child_port}`"
                    ),
                );
            }
            None => {
                self.fail(
                    range,
                    format!(
                        "{source_desc} cannot whole-forward `{instance}.{child_port}` through \
                         private subcell `{sub}` placed in {row_name}: `{sub}` does not expose \
                         crossing net {dest_net:?}"
                    ),
                );
            }
        }
    }
}
