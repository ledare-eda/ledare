// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checks of `interface(...)` ([`Checker::check_interface`]): that its
//! ports are the block's or the cut's, its landmarks, guarantees and
//! requirements, and its forwards through private subcells, whose own
//! interfaces [`SubcellInterfaceInfo`] sums up.

use std::collections::{BTreeMap, BTreeSet};

use formulas::Diagnostic;
use reference_kinds::nearest;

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
                "the layout has no `interface(...)`: declare `interface = interface(exports = [])` \
                 on `layout(...)`",
            )];
        }
        return Vec::new();
    }
    let quoted: Vec<String> = missing.iter().map(|name| format!("{name:?}")).collect();
    let message = match quoted.as_slice() {
        [one] => format!("the port {one} has no pin: declare it in `interface(exports = [...])`"),
        many => format!(
            "the ports {} have no pin: declare each in `interface(exports = [...])`",
            many.join(", ")
        ),
    };
    vec![Diagnostic::new(range, message)]
}

/// An interface's ports by their names, the first of a name.
type Declared<'v> = BTreeMap<&'v str, &'v PortDecl>;

/// The guarantees made before the one being checked, each with its place.
#[derive(Default)]
struct Guaranteed<'v> {
    /// The edges of `abut`.
    abut: BTreeMap<Edge, Span>,
    /// The landmarks that a `line_at` places.
    landmarks: BTreeMap<&'v str, Span>,
    /// The sites of `continuable`, each a port and its site's key
    /// ([`Checker::guaranteed_site`]).
    continuable: BTreeMap<(&'v str, Option<&'v str>), Span>,
    /// The sites and edges of `reaches`, with the guarantee in the diagram's
    /// words.
    reaches: BTreeMap<(&'v str, Option<&'v str>, Edge), (Span, String)>,
}

/// A guaranteed site after its port, in a refusal's words: nothing where it
/// has no key.
fn site_words(key: Option<&str>) -> String {
    match key {
        Some("") | None => String::new(),
        Some(k) => format!(" site {k:?}"),
    }
}

/// `connect`, as the crate `physical_interface` checks a port's policy.
fn authored_connect(connect: &ConnectDecl) -> physical_interface::AuthoredConnect<Span> {
    use physical_interface::AuthoredConnectKind;
    physical_interface::AuthoredConnect {
        kind: match &connect.kind {
            ConnectKind::AllOf(s) => AuthoredConnectKind::AllOf(s.clone()),
            ConnectKind::AnyOf(s) => AuthoredConnectKind::AnyOf(s.clone()),
            ConnectKind::AllSites => AuthoredConnectKind::AllSites,
        },
        display: connect.display_call(),
        location: format!("byte {}", connect.range.start),
        source: connect.range,
    }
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
        let declared = self.declared_ports(iface);
        self.landmarks(iface);
        self.guarantees(iface, &declared);
        if self.facts.cut {
            self.cut_requirements(iface);
        } else {
            self.parent_requirements(iface, &declared);
        }
    }

    /// Checks declared ports against the active boundary (schematic ports
    /// at block scope, crossing nets `part.ports` at private cut scope): each
    /// on it, declared once and with an access that holds, and each of its
    /// ports declared. The ports by their names, the first of a name.
    fn declared_ports(&mut self, iface: &'a Interface) -> Declared<'a> {
        let mut declared: Declared = BTreeMap::new();
        for port in &iface.ports {
            if let Some(&first) = declared.get(port.name.as_str()) {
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
                declared.insert(port.name.as_str(), port);
            }
            let port_allowed = self.facts.ports.contains_key(&port.name)
                || (!self.facts.cut
                    && !self.facts.check_ports_pinned
                    && self.facts.net_problem(&port.name).is_none());
            if port_allowed {
                self.port_body(port);
            } else {
                self.port_off_boundary(port);
            }
        }
        if self.facts.cut || self.facts.check_ports_pinned {
            for name in self.facts.ports.keys() {
                if !declared.contains_key(name.as_str()) {
                    if self.facts.cut {
                        self.fail(
                            iface.range,
                            format!(
                                "crossing net {name:?} of this private subcell has no active \
                                 `expose(...)` or `forward(...)` declaration in `interface`"
                            ),
                        );
                    } else {
                        self.fail(
                            iface.range,
                            format!(
                                "schematic port {name:?} has no active `expose(...)` or \
                                 `forward(...)` declaration in `interface`"
                            ),
                        );
                    }
                }
            }
        }
        declared
    }

    /// Why `name`, which a promise or a requirement names, is no port with
    /// access: nothing of the boundary's, or what no entry of `exports`
    /// supplies.
    fn unsupplied(&self, name: &str) -> String {
        if self.facts.ports.contains_key(name) || !(self.facts.cut || self.facts.check_ports_pinned)
        {
            return "which has no active `expose(...)` or `forward(...)` declaration in \
                    `interface`"
                .to_string();
        }
        let near = self.nearest_port(name);
        if self.facts.cut {
            format!("which does not cross this private subcell's cut{near}")
        } else {
            format!(
                "which is not a port of the schematic module {:?}{near}",
                self.facts.module.name
            )
        }
    }

    /// The boundary's port that `name`, which is none, may have been meant
    /// for, as a message ends.
    fn nearest_port(&self, name: &str) -> String {
        nearest(name, self.facts.ports.keys().map(String::as_str))
            .map_or_else(String::new, |port| {
                format!(": did you mean `{}`?", self.facts.crossing().written(port))
            })
    }

    /// Refuses `port`, which isn't one of the block's or doesn't cross the
    /// subcell's cut.
    fn port_off_boundary(&mut self, port: &PortDecl) {
        let PortBody::Forward {
            instance,
            child_port,
            from_group,
        } = &port.body
        else {
            if self.facts.cut {
                self.fail(
                    port.range,
                    format!(
                        "net {:?} in `interface` does not cross this private \
                         subcell's cut{}",
                        port.name,
                        self.nearest_port(&port.name)
                    ),
                );
            } else {
                self.fail(
                    port.range,
                    format!(
                        "port {:?} in `interface` is not a port of the schematic \
                         module {:?}{}",
                        port.name,
                        self.facts.module.name,
                        self.nearest_port(&port.name)
                    ),
                );
            }
            return;
        };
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

    /// Checks `port`'s access, or its sites', or the placement of the pin
    /// that it forwards.
    fn port_body(&mut self, port: &PortDecl) {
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

    /// Checks landmarks: validates referenced lines and detects cycles.
    fn landmarks(&mut self, iface: &Interface) {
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
    }

    /// Checks guarantees (`abut`, `line_at`, `continuable`, and `reaches`),
    /// each made once.
    fn guarantees(&mut self, iface: &'a Interface, declared: &Declared<'a>) {
        let mut made = Guaranteed::default();
        for g in &iface.guarantees {
            match &g.kind {
                GuaranteeKind::Abut { edges } => {
                    for &edge in edges {
                        if let Some(&first) = made.abut.get(&edge) {
                            self.fail(
                                g.range,
                                format!(
                                    "`abut` names edge {edge:?} more than once in `guarantees` \
                                     (first at byte {})",
                                    first.start
                                ),
                            );
                        } else {
                            made.abut.insert(edge, g.range);
                        }
                    }
                }
                GuaranteeKind::LineAt(spec) => {
                    self.check_line_at(spec);
                    if let LineExpr::Landmark { name, .. } = &spec.line {
                        if let Some(&first) = made.landmarks.get(name.as_str()) {
                            self.fail(
                                spec.range,
                                format!(
                                    "`guarantees` sets `line_at` on landmark {name:?} more than \
                                     once (first at byte {})",
                                    first.start
                                ),
                            );
                        } else {
                            made.landmarks.insert(name.as_str(), spec.range);
                        }
                    }
                }
                GuaranteeKind::Continuable { .. } => self.continuable(g, declared, &mut made),
                GuaranteeKind::Reaches { .. } => self.reaches(g, declared, &mut made),
            }
        }
    }

    /// `continuable(port, key = ..., along = ...)`: of a declared port, of
    /// one of its sites, which `made` holds no `continuable` of.
    fn continuable(
        &mut self,
        g: &'a GuaranteeDecl,
        declared: &Declared<'a>,
        made: &mut Guaranteed<'a>,
    ) {
        let GuaranteeKind::Continuable {
            of,
            port,
            site,
            along,
            to: _,
        } = &g.kind
        else {
            return;
        };
        let named = of.written(port);
        if let Some(key) = site.as_deref()
            && key.is_empty()
        {
            self.fail(
                g.range,
                format!(
                    "`continuable({named})` passed an empty `key`; omit `key` to select the \
                     sole site"
                ),
            );
            return;
        }
        let Some(&port_decl) = declared.get(port.as_str()) else {
            self.fail(
                g.range,
                format!(
                    "`continuable({named})` references {} {port:?}, {}",
                    of.kind().word(),
                    self.unsupplied(port)
                ),
            );
            return;
        };
        let label = match site.as_deref() {
            Some(key) => format!("`continuable({named}, key = {key:?})`"),
            None => format!("`continuable({named})`"),
        };
        let resolved_site = self.guaranteed_site(g.range, &label, port_decl, site.as_deref(), None);
        if let Some(resolved_key) = resolved_site {
            if let Some(&first) = made.continuable.get(&(port.as_str(), resolved_key)) {
                let site_desc = site_words(resolved_key);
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
                made.continuable
                    .insert((port.as_str(), resolved_key), g.range);
            }
        }
        if let Some(access) = along {
            self.guaranteed_along("continuable", port, access);
        }
    }

    /// `reaches(port, to = [...], key = ..., along = ...)`, or one of
    /// a port group's: of a declared port, of one of its sites, to edges
    /// along one axis, which `made` holds no offer of.
    fn reaches(
        &mut self,
        g: &'a GuaranteeDecl,
        declared: &Declared<'a>,
        made: &mut Guaranteed<'a>,
    ) {
        let GuaranteeKind::Reaches {
            of,
            port,
            to,
            site,
            along,
            from_group,
        } = &g.kind
        else {
            return;
        };
        let decl_label = match (from_group.as_deref(), site.as_deref()) {
            (Some(group), _) => {
                format!("`reaches(port_group({group:?}))` (member {port:?})")
            }
            (None, Some(k)) => format!("`reaches({}, key = {k:?})`", of.written(port)),
            (None, None) => format!("`reaches({})`", of.written(port)),
        };
        if let Some(key) = site.as_deref()
            && key.is_empty()
        {
            self.fail(
                g.range,
                format!("{decl_label} passed an empty `key`; omit `key` to select the sole site"),
            );
            return;
        }
        let has_h = to.iter().any(|e| matches!(e, Edge::Left | Edge::Right));
        let has_v = to.iter().any(|e| matches!(e, Edge::Top | Edge::Bottom));
        if has_h && has_v {
            let listed: Vec<String> = to.iter().map(|e| format!("{:?}", e.as_str())).collect();
            self.fail(
                g.range,
                format!(
                    "{decl_label}: `to = [{}]` mixes horizontal and vertical outline \
                     edges: one site's designated strip can only run normal to \
                     opposite sides along a single axis",
                    listed.join(", ")
                ),
            );
            return;
        }
        let Some(&port_decl) = declared.get(port.as_str()) else {
            self.fail(
                g.range,
                format!(
                    "{decl_label} references port {port:?}, {}",
                    self.unsupplied(port)
                ),
            );
            return;
        };
        let resolved_site = self.guaranteed_site(
            g.range,
            &decl_label,
            port_decl,
            site.as_deref(),
            from_group.as_deref(),
        );
        if let Some(resolved_key) = resolved_site {
            for &edge in to {
                if let Some((first_span, first_label)) =
                    made.reaches.get(&(port.as_str(), resolved_key, edge))
                {
                    let site_desc = site_words(resolved_key);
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
                    made.reaches.insert(
                        (port.as_str(), resolved_key, edge),
                        (g.range, decl_label.clone()),
                    );
                }
            }
        }
        if let Some(access) = along {
            self.guaranteed_along("reaches", port, access);
        }
    }

    /// The site of `port` that a guarantee is of, which `label` is in the
    /// diagram's words: `site`, or the port's sole one where it names none,
    /// "" for a port of a single unnamed site; `Some(None)` where a
    /// forwarded port's isn't named. `None` where the port has no such site,
    /// or several and none named, which is refused, in a port group's
    /// words where `group` made the guarantee.
    fn guaranteed_site(
        &mut self,
        range: Span,
        label: &str,
        port: &'a PortDecl,
        site: Option<&'a str>,
        group: Option<&str>,
    ) -> Option<Option<&'a str>> {
        let name = &port.name;
        let sites = match &port.body {
            PortBody::Single(_) => {
                if site.is_some() {
                    self.fail(
                        range,
                        format!(
                            "{label}: port {name:?} has a single unnamed site; \
                             omit `site`"
                        ),
                    );
                    return None;
                }
                return Some(Some(""));
            }
            // Forwarded port site keys (and a port group's single-site
            // requirement) are resolved against placed child interfaces during
            // expansion.
            PortBody::Forward { .. } => return Some(site),
            PortBody::Sites { sites, .. } => sites,
        };
        let available = || -> String {
            let keys: Vec<String> = sites.iter().map(|s| format!("{:?}", s.key)).collect();
            keys.join(", ")
        };
        if let Some(key) = site {
            if sites.iter().any(|s| s.key == key) {
                return Some(Some(key));
            }
            self.fail(
                range,
                format!(
                    "{label} names unknown site {key:?} (available sites: {})",
                    available()
                ),
            );
            return None;
        }
        if let [sole] = &sites[..] {
            return Some(Some(sole.key.as_str()));
        }
        if let Some(group) = group {
            self.fail(
                range,
                format!(
                    "`reaches(port_group({group:?}))` member {name:?} declares \
                     {} sites ({}): `reaches` requires exactly one \
                     site on each member port; declare individual \
                     `reaches(port({name:?}), key = ..., to = ...)` guarantees \
                     instead",
                    sites.len(),
                    available()
                ),
            );
        } else {
            self.fail(
                range,
                format!(
                    "{label} omits `key`, which is ambiguous because \
                     port {name:?} declares {} sites ({})",
                    sites.len(),
                    available()
                ),
            );
        }
        None
    }

    /// Checks `along`, what designates the strip of `port` that the
    /// guarantee `word` is of: one straight run, piece or placed site.
    fn guaranteed_along(&mut self, word: &str, port: &str, along: &AccessExpr) {
        if matches!(along, AccessExpr::Union { .. }) {
            self.fail(
                along.range(),
                format!(
                    "`{word}`'s `along` must name a single straight run, piece, \
                     or placed site, not `union(...)`"
                ),
            );
        } else {
            self.check_access_expr(port, along);
        }
    }

    /// Private subcells cannot author `requires_from_parent`, and check
    /// explicit `optional_sites` rules directly.
    fn cut_requirements(&mut self, iface: &Interface) {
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
    }

    /// Block scope: checks `requires_from_parent` (`connect` policies),
    /// rejecting local `connect(...)` attached to whole-forwarded ports.
    fn parent_requirements(&mut self, iface: &Interface, declared: &Declared) {
        let mut connects_by_port: BTreeMap<&str, Vec<&ConnectDecl>> = BTreeMap::new();
        for req in &iface.requires_from_parent {
            let Some(&port_decl) = declared.get(req.port.as_str()) else {
                self.fail(
                    req.range,
                    format!(
                        "`connect` names port {:?}, {}",
                        req.port,
                        self.unsupplied(&req.port)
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
            let named_sites: Option<(Vec<String>, &[String])> = match &port.body {
                PortBody::Forward { .. } => continue,
                PortBody::Single(_) => None,
                PortBody::Sites {
                    sites,
                    optional_sites,
                    ..
                } => Some((
                    sites.iter().map(|s| s.key.clone()).collect(),
                    optional_sites,
                )),
            };
            let connects: Vec<physical_interface::AuthoredConnect<Span>> = connects_by_port
                .get(port.name.as_str())
                .into_iter()
                .flatten()
                .map(|c| authored_connect(c))
                .collect();
            let input = physical_interface::AuthoredPortPolicyInput {
                port: &port.name,
                port_source: port.range,
                named_sites: named_sites.as_ref().map(|(s, o)| (s.as_slice(), *o)),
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
                let dest = self.facts.crossing().written(dest_net);
                let suggest = if let Some(group) = from_group {
                    format!(
                        "exclude rewritten member `{instance}.{child_port}` with \
                         `forward_group(part({instance:?}), {group:?}, without = [{child_port:?}])` and \
                         declare `expose({dest}, contact_set({row_name}, net({dest_net:?}), ...))`"
                    )
                } else {
                    format!(
                        "use `expose({dest}, contact_set({row_name}, net({dest_net:?}), ...))` \
                         instead"
                    )
                };
                self.fail(
                    range,
                    format!(
                        "{source_desc} cannot whole-forward `{instance}.{child_port}` through \
                         private subcell `{sub}` placed in {row_name}: `{sub}` declares an \
                         explicit `expose(net({dest_net:?}), ...)` (site keys: {keys_desc}), which \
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
