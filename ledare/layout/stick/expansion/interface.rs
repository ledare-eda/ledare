// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Expansion of explicit `interface(...)` declarations and `line_at(...)`
//! statements into `Expanded.authored_interface`, `Expanded.bound_lines`, and
//! `Graph.exports`.

use std::collections::{BTreeMap, BTreeSet};

use buffa::{EnumValue, MessageField};
use expansion_rust_proto::ledare::stick::{
    AuthoredAccessLeaf, AuthoredChildLandmark, AuthoredChildSite, AuthoredConnect,
    AuthoredContinuable, AuthoredInterface, AuthoredLandmark, AuthoredLine, AuthoredLineAt,
    AuthoredLineMidpoint, AuthoredLineSource, AuthoredPort, AuthoredRail, AuthoredReaches,
    AuthoredSegments, AuthoredSite, AuthoredSiteKeys, AuthoredWholeForward, PassedPin,
    authored_access_leaf, authored_connect, authored_line, authored_line_source,
};
use graph_rust_proto::ledare::routing::{node, segment};
use lowering_rust_proto::ledare::lowering::{
    BoundLine, LineAxis, LineMidpoint, LineTerm, MirrorAxis, MirrorSource, PassiveRowPair,
    PlacedLine, bound_line, line_term, mirror_source,
};
use physical_interface_rust_proto::ledare::Axis;
use placed_rust_proto::ledare::rows::{
    Contact, PlacedInstance, Row, Rows, contact::Kind as ContactKind,
};
use stick_frontend::variant::{
    AccessExpr, ConnectDecl, ConnectKind, Def, Edge, GuaranteeKind, Id, Item, JoinEndpoint,
    LandmarkDecl, LandmarkTarget, LineAtSpec, LineCoord, LineExpr, MidlineSource, PinEntry,
    PortBody, PortDecl, StatementKind, StrapJoin, SymmetryKind,
};
use stick_frontend::{Facts, Span};

use super::{Expander, StrapExpanded};

fn coord_to_proto_axis(coord: LineCoord) -> Axis {
    match coord {
        LineCoord::X => Axis::AXIS_VERTICAL,
        LineCoord::Y => Axis::AXIS_HORIZONTAL,
    }
}

fn coord_to_line_axis(coord: LineCoord) -> LineAxis {
    match coord {
        LineCoord::X => LineAxis::X,
        LineCoord::Y => LineAxis::Y,
    }
}

/// Tracks physical sources already exported for one port so repeated or
/// overlapping `union(...)` operands and sites are rejected instead of
/// emitting duplicate `Graph.exports` polygons.
#[derive(Default)]
struct PortExportTracker {
    segments: BTreeMap<String, String>,
    rails: BTreeMap<String, String>,
    pin_nodes: BTreeMap<String, String>,
    child_sites: BTreeMap<String, String>,
    /// When true, expand access references without claiming uniqueness or
    /// emitting `Graph.exports` / synthetic rail pins (used for `continuable`
    /// `along` references).
    suppress_exports: bool,
}

impl PortExportTracker {
    fn claim_segments(
        &mut self,
        port_name: &str,
        desc: &str,
        segs: &[String],
    ) -> Result<(), String> {
        if self.suppress_exports {
            return Ok(());
        }
        for seg in segs {
            if let Some(first) = self.segments.get(seg) {
                return Err(format!(
                    "port {port_name:?} exports segment `{seg}` more than once ({desc} overlaps \
                     earlier {first})"
                ));
            }
        }
        for seg in segs {
            self.segments.insert(seg.clone(), desc.to_string());
        }
        Ok(())
    }
}

impl<'a> Expander<'a> {
    /// Map each segment name in `self.graph` to the ordered list of segments in
    /// its straight run, combining precomputed conductor runs and graph chaining,
    /// while recording every traced continuing segment in `self.continued_segments`.
    fn authored_straight_run_members(&mut self, rows: &Rows) -> BTreeMap<String, Vec<String>> {
        let mut members: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut add_run = |names: Vec<String>| {
            if names.is_empty() {
                return;
            }
            for name in &names {
                let entry = members.entry(name.clone()).or_default();
                for other in &names {
                    if !entry.contains(other) {
                        entry.push(other.clone());
                    }
                }
            }
        };
        for made in self.wires_made.values() {
            for r in &made.runs {
                add_run(r.iter().map(|&k| made.pieces[k].0.clone()).collect());
            }
        }
        for col in self.columns_made.values() {
            for r in &col.runs {
                add_run(r.iter().map(|&k| col.pieces[k].0.clone()).collect());
            }
        }
        for strap in self.labelled_straps.values() {
            if let StrapExpanded::Beside { made, .. } = strap {
                for r in &made.runs {
                    add_run(r.iter().map(|&k| made.pieces[k].0.clone()).collect());
                }
            }
        }
        for rail in self.rails_made.values() {
            for pieces in rail.beyond_pieces.values() {
                add_run(pieces.iter().map(|(p, _)| p.clone()).collect());
            }
        }
        let alias = straight_runs::node_aliases(&self.graph.nodes);
        let mut nodes_by_name: BTreeMap<&str, &graph_rust_proto::ledare::routing::Node> =
            BTreeMap::new();
        for n in &self.graph.nodes {
            if let Some(name) = straight_runs::node_name(n) {
                nodes_by_name.insert(name, n);
            }
        }
        let mut explicit_offers: BTreeMap<&str, (&str, i64, bool)> = BTreeMap::new();
        let mut legacy_rails: BTreeMap<&str, (&str, i64, bool)> = BTreeMap::new();
        let mut source_layer: BTreeMap<&str, &str> = BTreeMap::new();
        let mut source_net: BTreeMap<&str, &str> = BTreeMap::new();
        for p in &rows.pins {
            if let Some(shape) = p.shape.as_option() {
                source_layer.insert(p.name.as_str(), shape.layer.as_str());
                if !shape.net.is_empty() {
                    source_net.insert(p.name.as_str(), shape.net.as_str());
                }
            }
        }
        for row in &rows.rows {
            for c in row.contacts.iter().chain(row.rail.as_option()) {
                let Some(shape) = c.shape.as_option() else {
                    continue;
                };
                source_layer.insert(c.name.as_str(), shape.layer.as_str());
                if !shape.net.is_empty() {
                    source_net.insert(c.name.as_str(), shape.net.as_str());
                }
                if c.checked_site {
                    if c.site_mating_ends.iter().any(|e| e.continuable)
                        && let Some(rect) = c.site_designated_rect.as_option()
                    {
                        let upright = match c.site_designated_orientation.as_known() {
                            Some(Axis::AXIS_VERTICAL) => true,
                            Some(Axis::AXIS_HORIZONTAL) => false,
                            _ => continue,
                        };
                        let across = if upright {
                            rect.x1 - rect.x0
                        } else {
                            rect.y1 - rect.y0
                        };
                        if across > 0 {
                            explicit_offers
                                .insert(c.name.as_str(), (shape.layer.as_str(), across, upright));
                        }
                    }
                } else {
                    let is_row_rail = row.rail.as_option().is_some_and(|r| r.name == c.name);
                    if is_row_rail || c.kind.as_known() == Some(ContactKind::RAIL) {
                        let upright = !is_row_rail && c.upright;
                        if let Some(rect) = shape.rect.as_option() {
                            let across = if upright {
                                rect.x1 - rect.x0
                            } else {
                                rect.y1 - rect.y0
                            };
                            if across > 0 {
                                let info = (shape.layer.as_str(), across, upright);
                                explicit_offers.insert(c.name.as_str(), info);
                                legacy_rails.insert(c.name.as_str(), info);
                            }
                        }
                    }
                }
            }
        }
        let mut pin_layers: BTreeMap<&str, &str> = BTreeMap::new();
        let mut node_nets: BTreeMap<String, String> = BTreeMap::new();
        for n in &self.graph.nodes {
            if let Some(node::Kind::Pin(p)) = &n.kind {
                if let Some(&layer) = source_layer.get(p.source.as_str()) {
                    pin_layers.insert(p.name.as_str(), layer);
                }
                if let Some(&net) = source_net.get(p.source.as_str()) {
                    node_nets.insert(p.name.clone(), net.to_string());
                }
            }
        }
        // Propagate nets across aliased nodes and graph segments so
        // `min_width` statements size segments identically to lowering.
        let mut net_changed = true;
        while net_changed {
            net_changed = false;
            for (name, point) in &alias {
                if let Some(net) = node_nets.get(name).cloned() {
                    if !node_nets.contains_key(point) {
                        node_nets.insert(point.clone(), net);
                        net_changed = true;
                    }
                } else if let Some(net) = node_nets.get(point).cloned() {
                    node_nets.insert(name.clone(), net);
                    net_changed = true;
                }
            }
            for seg in &self.graph.segments {
                let s_net = node_nets.get(&seg.start).cloned();
                let e_net = node_nets.get(&seg.end).cloned();
                match (s_net, e_net) {
                    (Some(net), None) => {
                        node_nets.insert(seg.end.clone(), net);
                        net_changed = true;
                    }
                    (None, Some(net)) => {
                        node_nets.insert(seg.start.clone(), net);
                        net_changed = true;
                    }
                    _ => {}
                }
            }
        }
        let mut continued_width: BTreeMap<String, i64> = BTreeMap::new();
        for n in &self.graph.nodes {
            let Some(node::Kind::Pin(pin)) = &n.kind else {
                continue;
            };
            if !pin.continues {
                continue;
            }
            let Some(&(offer_layer, across, upright)) = explicit_offers.get(pin.source.as_str())
            else {
                continue;
            };
            let pin_root = straight_runs::alias_of(&alias, &pin.name);
            let incident: Vec<(
                &graph_rust_proto::ledare::routing::Segment,
                segment::Direction,
            )> = self
                .graph
                .segments
                .iter()
                .filter(|s| s.layer == offer_layer)
                .filter_map(|s| {
                    straight_runs::depart_from(s, pin_root, |name| {
                        straight_runs::alias_of(&alias, name)
                    })
                    .map(|(dir, _)| (s, dir))
                })
                .collect();
            let [(first_seg, out_dir)] = incident.as_slice() else {
                continue;
            };
            let seg_upright = matches!(out_dir, segment::Direction::UP | segment::Direction::DOWN);
            if seg_upright != upright {
                continue;
            }
            if let Ok(trace) = straight_runs::trace_collinear_continuation(
                &self.graph.segments,
                first_seg,
                *out_dir,
                pin_root,
                offer_layer,
                |name| nodes_by_name.get(name).copied(),
                |name| straight_runs::alias_of(&alias, name),
                |name| pin_layers.get(name).copied() == Some(offer_layer),
            ) {
                for seg_name in trace.segments {
                    continued_width.entry(seg_name).or_insert(across);
                }
            }
        }
        let mut legacy_ends: BTreeMap<&str, (segment::Direction, &str, i64)> = BTreeMap::new();
        let mut legacy_done: BTreeSet<&str> = BTreeSet::new();
        for s in self.graph.segments.iter().filter(|s| s.continues) {
            let Some(node::Kind::Pin(pin)) = nodes_by_name
                .get(s.start.as_str())
                .and_then(|n| n.kind.as_ref())
            else {
                continue;
            };
            let Some(&(rail_layer, across, upright)) = legacy_rails.get(pin.source.as_str()) else {
                continue;
            };
            let Some(dir) = s.direction.as_known() else {
                continue;
            };
            let seg_upright = matches!(dir, segment::Direction::UP | segment::Direction::DOWN);
            if s.layer != rail_layer || seg_upright != upright {
                continue;
            }
            continued_width.entry(s.name.clone()).or_insert(across);
            legacy_done.insert(s.name.as_str());
            legacy_ends.insert(
                straight_runs::alias_of(&alias, &s.end),
                (dir, rail_layer, across),
            );
        }
        let mut changed = true;
        while changed {
            changed = false;
            for s in self.graph.segments.iter().filter(|s| s.continues) {
                if legacy_done.contains(s.name.as_str()) {
                    continue;
                }
                let start_root = straight_runs::alias_of(&alias, &s.start);
                let Some(&(dir, layer, across)) = legacy_ends.get(start_root) else {
                    continue;
                };
                if s.layer != layer || s.direction.as_known() != Some(dir) {
                    continue;
                }
                continued_width.entry(s.name.clone()).or_insert(across);
                legacy_done.insert(s.name.as_str());
                legacy_ends.insert(
                    straight_runs::alias_of(&alias, &s.end),
                    (dir, layer, across),
                );
                changed = true;
            }
        }
        let sized_segments: Vec<graph_rust_proto::ledare::routing::Segment> = self
            .graph
            .segments
            .iter()
            .map(|seg| {
                let base_width = if seg.width == 0 {
                    continued_width.get(&seg.name).copied().unwrap_or(0)
                } else {
                    seg.width
                };
                let stated = node_nets
                    .get(&seg.start)
                    .or_else(|| node_nets.get(&seg.end))
                    .and_then(|net| self.stated_width(net, &seg.layer));
                let width = stated.unwrap_or(base_width);
                if width != seg.width {
                    graph_rust_proto::ledare::routing::Segment {
                        width,
                        ..seg.clone()
                    }
                } else {
                    seg.clone()
                }
            })
            .collect();
        if let Ok(runs) =
            straight_runs::chained(&sized_segments, |name| alias.get(name).map(String::as_str))
        {
            let mut add_if_new = |names: Vec<String>| {
                if names.iter().all(|n| !members.contains_key(n)) {
                    for name in &names {
                        members.insert(name.clone(), names.clone());
                    }
                }
            };
            for run in runs {
                add_if_new(run.iter().map(|s| s.name.clone()).collect());
            }
        }
        self.continued_segments
            .extend(continued_width.keys().cloned());
        members
    }

    /// Expands `variant.interface` (when authored) and any local `line_at(...)`
    /// statements into `self.authored_interface`, `self.bound_lines`,
    /// `self.graph.exports`, and `written_abut`.
    pub(super) fn expand_authored_interface(
        &mut self,
        rows: &Rows,
        written_abut: &mut Vec<String>,
    ) {
        let variant = self.variant;
        let local_line_ats: Vec<&LineAtSpec> = variant
            .statements
            .iter()
            .filter_map(|s| match &s.kind {
                StatementKind::LineAt(spec) => Some(spec),
                _ => None,
            })
            .collect();

        let iface = variant.interface.as_ref();
        if iface.is_none() && local_line_ats.is_empty() {
            return;
        }

        let mut authored = AuthoredInterface {
            explicit_interface: iface.is_some(),
            start: iface.map_or(0, |i| i.range.start),
            end: iface.map_or(0, |i| i.range.end),
            ..Default::default()
        };

        let run_members = self.authored_straight_run_members(rows);
        if let Some(iface) = iface {
            for port in &iface.ports {
                if let Some(ap) = self.expand_authored_port(port, &run_members) {
                    authored.ports.push(ap);
                }
            }
            for lm in &iface.landmarks {
                if let Some(al) = self.expand_authored_landmark(rows, lm, &run_members) {
                    authored.landmarks.push(al);
                }
            }
            let mut seen_continuables: BTreeSet<(String, String)> = BTreeSet::new();
            let mut seen_reaches: BTreeMap<(String, String, Edge), (Span, String)> =
                BTreeMap::new();
            for g in &iface.guarantees {
                match &g.kind {
                    GuaranteeKind::Abut { edges } => {
                        for &edge in edges {
                            let word = edge.as_str().to_string();
                            if !authored.abut_edges.contains(&word) {
                                authored.abut_edges.push(word.clone());
                            }
                            if !written_abut.contains(&word) {
                                written_abut.push(word);
                            }
                        }
                    }
                    GuaranteeKind::LineAt(spec) => {
                        let landmark_name = match &spec.line {
                            LineExpr::Landmark { name, .. } => name.clone(),
                            _ => String::new(),
                        };
                        if let Some(la) =
                            self.expand_line_at(rows, spec, true, landmark_name, &run_members)
                        {
                            authored.line_positions.push(la);
                        }
                    }
                    GuaranteeKind::Continuable {
                        port,
                        site,
                        along,
                        to,
                    } => {
                        let Some(ap) = authored.ports.iter().find(|p| p.name == *port) else {
                            self.fail(
                                g.range,
                                format!(
                                    "`continuable` references unknown or inactive port {port:?}"
                                ),
                            );
                            continue;
                        };
                        let resolved_site = match site {
                            Some(req) => {
                                if !ap.named_sites {
                                    self.fail(
                                        g.range,
                                        format!(
                                            "`continuable` on port {port:?} specifies `site = \
                                             {req:?}`, but port {port:?} has a single unnamed \
                                             site: omit `site`"
                                        ),
                                    );
                                    continue;
                                }
                                if !ap.sites.iter().any(|s| s.key == *req) {
                                    let keys: Vec<String> =
                                        ap.sites.iter().map(|s| format!("{:?}", s.key)).collect();
                                    self.fail(
                                        g.range,
                                        format!(
                                            "`continuable` on port {port:?} references unknown \
                                             site {req:?} (available sites: {})",
                                            keys.join(", ")
                                        ),
                                    );
                                    continue;
                                }
                                req.clone()
                            }
                            None => {
                                if ap.sites.len() == 1 {
                                    ap.sites[0].key.clone()
                                } else if ap.sites.is_empty() {
                                    self.fail(
                                        g.range,
                                        format!(
                                            "`continuable` on port {port:?} has no active site \
                                             to bind"
                                        ),
                                    );
                                    continue;
                                } else {
                                    let keys: Vec<String> =
                                        ap.sites.iter().map(|s| format!("{:?}", s.key)).collect();
                                    self.fail(
                                        g.range,
                                        format!(
                                            "`continuable` on multi-site port {port:?} requires \
                                             `site = ...` (available sites: {})",
                                            keys.join(", ")
                                        ),
                                    );
                                    continue;
                                }
                            }
                        };
                        if !seen_continuables.insert((port.clone(), resolved_site.clone())) {
                            let site_desc = if resolved_site.is_empty() {
                                String::new()
                            } else {
                                format!(" site {resolved_site:?}")
                            };
                            self.fail(
                                g.range,
                                format!(
                                    "duplicate active `continuable` guarantee on port \
                                     {port:?}{site_desc}: one site offers at most one continuable \
                                     conductor"
                                ),
                            );
                            continue;
                        }
                        let to_edge = to.map_or_else(String::new, |e| e.as_str().to_string());
                        let along_leaf = if let Some(expr) = along {
                            let diag_before = self.diagnostics.len();
                            let mut along_leaves: Vec<AuthoredAccessLeaf> = Vec::new();
                            let mut noop = PortExportTracker {
                                suppress_exports: true,
                                ..Default::default()
                            };
                            self.expand_access_expr(
                                port,
                                expr,
                                &run_members,
                                &mut noop,
                                &mut along_leaves,
                            );
                            if along_leaves.len() != 1 {
                                if self.diagnostics.len() == diag_before {
                                    self.fail(
                                        expr.range(),
                                        format!(
                                            "`continuable` `along` on port {port:?} must select \
                                             one straight conductor or placed site (got {})",
                                            along_leaves.len()
                                        ),
                                    );
                                }
                                continue;
                            }
                            MessageField::some(along_leaves.remove(0))
                        } else {
                            MessageField::none()
                        };
                        let label = if resolved_site.is_empty() {
                            format!("continuable({port:?})")
                        } else {
                            format!("continuable({port:?}, site = {resolved_site:?})")
                        };
                        authored.continuables.push(AuthoredContinuable {
                            port: port.clone(),
                            site_key: resolved_site,
                            site_explicit: site.is_some(),
                            to_edge,
                            along: along_leaf,
                            label,
                            start: g.range.start,
                            end: g.range.end,
                            ..Default::default()
                        });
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
                                format!("reaches_group({group:?}) (member {port:?})")
                            }
                            (None, Some(k)) => format!("reaches({port:?}, site = {k:?})"),
                            (None, None) => format!("reaches({port:?})"),
                        };
                        let Some(ap) = authored.ports.iter().find(|p| p.name == *port) else {
                            self.fail(
                                g.range,
                                format!(
                                    "`{decl_label}` references unknown or inactive port {port:?}"
                                ),
                            );
                            continue;
                        };
                        let resolved_site = match site {
                            Some(req) => {
                                if !ap.named_sites {
                                    self.fail(
                                        g.range,
                                        format!(
                                            "`{decl_label}` specifies `site = {req:?}`, but port \
                                             {port:?} has a single unnamed site: omit `site`"
                                        ),
                                    );
                                    continue;
                                }
                                if !ap.sites.iter().any(|s| s.key == *req) {
                                    let keys: Vec<String> =
                                        ap.sites.iter().map(|s| format!("{:?}", s.key)).collect();
                                    self.fail(
                                        g.range,
                                        format!(
                                            "`{decl_label}` references unknown site {req:?} \
                                             (available sites: {})",
                                            keys.join(", ")
                                        ),
                                    );
                                    continue;
                                }
                                req.clone()
                            }
                            None => {
                                if ap.sites.len() == 1 {
                                    ap.sites[0].key.clone()
                                } else if ap.sites.is_empty() {
                                    self.fail(
                                        g.range,
                                        format!(
                                            "`{decl_label}` on port {port:?} has no active site \
                                             to bind"
                                        ),
                                    );
                                    continue;
                                } else {
                                    let keys: Vec<String> =
                                        ap.sites.iter().map(|s| format!("{:?}", s.key)).collect();
                                    if let Some(group) = from_group.as_deref() {
                                        self.fail(
                                            g.range,
                                            format!(
                                                "`reaches_group({group:?})` member {port:?} has {} \
                                                 sites ({}): `reaches_group` requires exactly one \
                                                 site on each member port; declare individual \
                                                 `reaches({port:?}, site = ..., to = ...)` \
                                                 guarantees instead",
                                                ap.sites.len(),
                                                keys.join(", ")
                                            ),
                                        );
                                    } else {
                                        self.fail(
                                            g.range,
                                            format!(
                                                "`{decl_label}` on multi-site port {port:?} \
                                                 requires `site = ...` (available sites: {})",
                                                keys.join(", ")
                                            ),
                                        );
                                    }
                                    continue;
                                }
                            }
                        };
                        let label = match (from_group.as_deref(), resolved_site.is_empty()) {
                            (Some(group), _) => {
                                format!("reaches_group({group:?}) (member {port:?})")
                            }
                            (None, true) => format!("reaches({port:?})"),
                            (None, false) => format!("reaches({port:?}, site = {resolved_site:?})"),
                        };
                        let mut dup = false;
                        for &edge in to {
                            if let Some((first_span, first_label)) =
                                seen_reaches.get(&(port.clone(), resolved_site.clone(), edge))
                            {
                                let site_desc = if resolved_site.is_empty() {
                                    String::new()
                                } else {
                                    format!(" site {resolved_site:?}")
                                };
                                self.fail(
                                    g.range,
                                    format!(
                                        "duplicate explicit mating offer on port \
                                         {port:?}{site_desc} side {:?}: `{label}` conflicts with \
                                         earlier `{first_label}` (at byte {})",
                                        edge.as_str(),
                                        first_span.start
                                    ),
                                );
                                dup = true;
                            } else {
                                seen_reaches.insert(
                                    (port.clone(), resolved_site.clone(), edge),
                                    (g.range, label.clone()),
                                );
                            }
                        }
                        if dup {
                            continue;
                        }
                        let along_leaf = if let Some(expr) = along {
                            let diag_before = self.diagnostics.len();
                            let mut along_leaves: Vec<AuthoredAccessLeaf> = Vec::new();
                            let mut noop = PortExportTracker {
                                suppress_exports: true,
                                ..Default::default()
                            };
                            self.expand_access_expr(
                                port,
                                expr,
                                &run_members,
                                &mut noop,
                                &mut along_leaves,
                            );
                            if along_leaves.len() != 1 {
                                if self.diagnostics.len() == diag_before {
                                    self.fail(
                                        expr.range(),
                                        format!(
                                            "`{label}` `along` must select one straight conductor \
                                             or placed site (got {})",
                                            along_leaves.len()
                                        ),
                                    );
                                }
                                continue;
                            }
                            MessageField::some(along_leaves.remove(0))
                        } else {
                            MessageField::none()
                        };
                        authored.reaches.push(AuthoredReaches {
                            port: port.clone(),
                            site_key: resolved_site,
                            site_explicit: site.is_some(),
                            to_edges: to.iter().map(|e| e.as_str().to_string()).collect(),
                            along: along_leaf,
                            label,
                            from_group: from_group.clone().unwrap_or_default(),
                            start: g.range.start,
                            end: g.range.end,
                            ..Default::default()
                        });
                    }
                }
            }
            for req in &iface.requires_from_parent {
                authored.connects.push(expand_authored_connect(req));
            }
        }

        for spec in local_line_ats {
            if let Some(la) = self.expand_line_at(rows, spec, false, String::new(), &run_members) {
                authored.line_positions.push(la);
            }
        }

        self.authored_interface = Some(authored);
    }

    /// If schematic instance `instance` is owned by an active private subcell
    /// row in this scope, returns `(row_id, subcell_name, placed_row,
    /// placed_instance)`.
    fn intervening_subcell_row(
        &self,
        instance: &str,
    ) -> Option<(Id, String, Option<&'a Row>, Option<&'a PlacedInstance>)> {
        for (i, thing) in self.variant.things.iter().enumerate() {
            if let Def::Cells(c) = &thing.def
                && let Some(sub) = c.subcell.as_deref()
                && self
                    .variant
                    .callees
                    .iter()
                    .any(|p| p.name == sub && p.instances.iter().any(|x| x == instance))
            {
                let row_id = Id(i as u32);
                let row_label = self.label(self.lines.band(row_id));
                let row = self.placed.row(&row_label);
                let pi = row.and_then(|r| {
                    r.placed_instances
                        .iter()
                        .find(|p| p.instance == sub && p.is_subcell)
                });
                return Some((row_id, sub.to_string(), row, pi));
            }
        }
        None
    }

    fn format_placed_port_site_keys(row: &Row, pi: &PlacedInstance, net: &str) -> String {
        let Some(port) = pi.ports.iter().find(|p| p.name == net) else {
            return "none".to_string();
        };
        if port.single_unnamed_site {
            return "<single unnamed site>".to_string();
        }
        let keys: Vec<String> = port
            .contacts
            .iter()
            .filter_map(|cname| row.contacts.iter().find(|c| c.name == *cname))
            .map(|c| {
                if c.site_key.is_empty() {
                    "<unnamed>".to_string()
                } else {
                    format!("{:?}", c.site_key)
                }
            })
            .collect();
        if keys.is_empty() {
            return "none".to_string();
        }
        keys.join(", ")
    }

    fn format_placed_landmarks(pi: &PlacedInstance) -> String {
        if pi.landmarks.is_empty() {
            return "none".to_string();
        }
        pi.landmarks
            .iter()
            .map(|l| format!("{:?}", l.name))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn expand_authored_port(
        &mut self,
        port: &PortDecl,
        run_members: &BTreeMap<String, Vec<String>>,
    ) -> Option<AuthoredPort> {
        let mut sites = Vec::new();
        let mut tracker = PortExportTracker::default();
        let (named_sites, whole_forward) = match &port.body {
            PortBody::Single(access) => {
                let mut leaves = Vec::new();
                self.expand_access_expr(&port.name, access, run_members, &mut tracker, &mut leaves);
                sites.push(AuthoredSite {
                    key: String::new(),
                    optional_site: false,
                    leaves,
                    start: access.range().start,
                    end: access.range().end,
                    ..Default::default()
                });
                (false, MessageField::none())
            }
            PortBody::Sites {
                sites: decl_sites, ..
            } => {
                for site in decl_sites {
                    let mut leaves = Vec::new();
                    self.expand_access_expr(
                        &port.name,
                        &site.access,
                        run_members,
                        &mut tracker,
                        &mut leaves,
                    );
                    sites.push(AuthoredSite {
                        key: site.key.clone(),
                        optional_site: site.optional,
                        leaves,
                        start: site.key_range.start,
                        end: site.access.range().end,
                        ..Default::default()
                    });
                }
                (true, MessageField::none())
            }
            PortBody::Forward {
                instance,
                child_port,
                from_group,
            } => {
                let source_desc = port.source_desc();
                // Resolve either from an immediate placed direct schematic
                // instance OR through an unbroken whole-forward chain across
                // a placed private subcell.
                let (row, placed_inst, placed_port_name, port_meta) = if let Some((row, pi)) = self
                    .placed
                    .placed_instance(instance)
                    .filter(|(_, pi)| !pi.is_subcell)
                {
                    if !pi.checked {
                        self.fail(
                            port.range,
                            format!(
                                "{source_desc} cannot forward `{instance}.{child_port}`: \
                                     instance {instance:?} does not have a checked physical \
                                     interface"
                            ),
                        );
                        return None;
                    }
                    let Some(pm) = pi.ports.iter().find(|p| p.name == *child_port) else {
                        self.fail(
                            port.range,
                            format!(
                                "{source_desc}: checked instance {instance:?} has no port \
                                     {child_port:?}"
                            ),
                        );
                        return None;
                    };
                    (row, pi, child_port.as_str(), pm)
                } else if let Some((row_id, sub, row_opt, pi_opt)) =
                    self.intervening_subcell_row(instance)
                {
                    let row_name = self.variant.name(row_id);
                    let (Some(row), Some(pi)) = (row_opt, pi_opt) else {
                        self.fail(
                            port.range,
                            format!(
                                "{source_desc} cannot whole-forward `{instance}.{child_port}` \
                                     through private subcell `{sub}` placed in {row_name}: \
                                     `{sub}` does not declare an explicit `interface(...)` that \
                                     whole-forwards `{instance}.{child_port}`"
                            ),
                        );
                        return None;
                    };
                    if !pi.checked {
                        self.fail(
                            port.range,
                            format!(
                                "{source_desc} cannot whole-forward `{instance}.{child_port}` \
                                     through private subcell `{sub}` placed in {row_name}: \
                                     `{sub}` does not declare an explicit `interface(...)` that \
                                     whole-forwards `{instance}.{child_port}`"
                            ),
                        );
                        return None;
                    }
                    let Some(pm) = pi.ports.iter().find(|p| p.name == port.name) else {
                        self.fail(
                            port.range,
                            format!(
                                "{source_desc} cannot whole-forward `{instance}.{child_port}` \
                                     through private subcell `{sub}` placed in {row_name}: \
                                     `{sub}` does not expose crossing net {:?}",
                                port.name
                            ),
                        );
                        return None;
                    };
                    match pm.whole_forward.as_option() {
                        Some(wf) if wf.instance == *instance && wf.child_port == *child_port => {
                            (row, pi, port.name.as_str(), pm)
                        }
                        Some(wf) => {
                            self.fail(
                                port.range,
                                format!(
                                    "{source_desc} cannot whole-forward \
                                         `{instance}.{child_port}` through private subcell \
                                         `{sub}` placed in {row_name}: `{sub}` whole-forwards \
                                         {:?} from `{}.{}`, not `{instance}.{child_port}`",
                                    port.name, wf.instance, wf.child_port
                                ),
                            );
                            return None;
                        }
                        None => {
                            let keys = Self::format_placed_port_site_keys(row, pi, &port.name);
                            let suggest = if let Some(group) = from_group {
                                format!(
                                    "exclude rewritten member `{instance}.{child_port}` with \
                                         `forward_group({instance:?}, {group:?}, without = \
                                         [{child_port:?}])` and declare `port({:?}, \
                                         contact_set({row_name}, {:?}, ...))`",
                                    port.name, port.name
                                )
                            } else {
                                format!(
                                    "use `port({:?}, contact_set({row_name}, {:?}, ...))` \
                                         instead",
                                    port.name, port.name
                                )
                            };
                            self.fail(
                                port.range,
                                format!(
                                    "{source_desc} cannot whole-forward \
                                         `{instance}.{child_port}` through private subcell \
                                         `{sub}` placed in {row_name}: `{sub}` declares an \
                                         explicit `port({:?}, ...)` (site keys: {keys}), which \
                                         breaks the whole-forward chain; {suggest}",
                                    port.name
                                ),
                            );
                            return None;
                        }
                    }
                } else {
                    self.fail(
                        port.range,
                        format!(
                            "{source_desc}: instance {instance:?} is not placed in any row or \
                                 private subcell with a checked physical interface"
                        ),
                    );
                    return None;
                };
                for contact_name in &port_meta.contacts {
                    let Some(contact) = row.contacts.iter().find(|c| {
                        c.name == *contact_name
                            && matches!(
                                c.kind.as_known(),
                                Some(ContactKind::TERMINAL | ContactKind::RAIL)
                            )
                    }) else {
                        self.fail(
                            port.range,
                            format!(
                                "{source_desc}: placed instance `{}` port `{placed_port_name}` is \
                                 missing expected contact {contact_name:?}",
                                placed_inst.instance
                            ),
                        );
                        return None;
                    };
                    sites.push(AuthoredSite {
                        key: contact.site_key.clone(),
                        optional_site: contact.optional_site,
                        leaves: vec![AuthoredAccessLeaf {
                            label: source_desc.clone(),
                            start: port.range.start,
                            end: port.range.end,
                            kind: Some(authored_access_leaf::Kind::ChildSite(Box::new(
                                AuthoredChildSite {
                                    contact: contact.name.clone(),
                                    row: row.name.clone(),
                                    instance: placed_inst.instance.clone(),
                                    child_port: placed_port_name.to_string(),
                                    child_site_key: contact.site_key.clone(),
                                    ..Default::default()
                                },
                            ))),
                            ..Default::default()
                        }],
                        start: port.range.start,
                        end: port.range.end,
                        ..Default::default()
                    });
                }
                (
                    !port_meta.single_unnamed_site,
                    MessageField::some(AuthoredWholeForward {
                        instance: instance.clone(),
                        child_port: child_port.clone(),
                        ..Default::default()
                    }),
                )
            }
        };
        Some(AuthoredPort {
            name: port.name.clone(),
            named_sites,
            sites,
            whole_forward,
            start: port.range.start,
            end: port.range.end,
            ..Default::default()
        })
    }

    /// Recursively flattens `AccessExpr` leaves, emitting `Graph.exports` for
    /// local pieces/runs/rails and collecting `AuthoredAccessLeaf` entries.
    fn expand_access_expr(
        &mut self,
        port_name: &str,
        expr: &AccessExpr,
        run_members: &BTreeMap<String, Vec<String>>,
        tracker: &mut PortExportTracker,
        out: &mut Vec<AuthoredAccessLeaf>,
    ) {
        match expr {
            AccessExpr::Union { items, .. } => {
                for item in items {
                    self.expand_access_expr(port_name, item, run_members, tracker, out);
                }
            }
            AccessExpr::Run { id, range } => {
                self.expand_access_whole_run(port_name, *id, *range, run_members, tracker, out);
            }
            AccessExpr::EdgePart { run, edge, range } => {
                self.expand_access_edge_part(port_name, *run, *edge, *range, tracker, out);
            }
            AccessExpr::RunAtEnd { run, edge, range } => {
                self.expand_access_run_at_end(
                    port_name,
                    *run,
                    *edge,
                    *range,
                    run_members,
                    tracker,
                    out,
                );
            }
            AccessExpr::BetweenJoins {
                run,
                first,
                last,
                range,
            } => {
                self.expand_access_between_joins(
                    port_name,
                    *run,
                    first,
                    last,
                    *range,
                    run_members,
                    tracker,
                    out,
                );
            }
            AccessExpr::Site { pin, range } => {
                if let Some(leaf) = self.expand_access_site(port_name, pin, *range, tracker) {
                    out.push(leaf);
                }
            }
            AccessExpr::ContactSet(set) => {
                if !matches!(self.variant.thing(set.of.band).def, Def::Cells(_)) {
                    self.fail(
                        set.range,
                        format!(
                            "`contact_set` in port {port_name:?} access references {} ({}), not a \
                             row of cells: `contact_set` in port access only selects a placed \
                             block or private subcell site",
                            self.variant.name(set.of.band),
                            self.variant.thing(set.of.band).def.word()
                        ),
                    );
                    return;
                }
                let Some(contacts) = self.contact_set(set, "interface") else {
                    return;
                };
                if contacts.len() != 1 {
                    self.fail(
                        set.range,
                        format!(
                            "interface `contact_set` on port {port_name:?} matched {} contacts; \
                             expected exactly one site",
                            contacts.len()
                        ),
                    );
                    return;
                }
                let c = contacts[0];
                if c.device.is_empty() {
                    self.fail(
                        set.range,
                        format!(
                            "`contact_set` in port {port_name:?} access matched non-cell contact \
                             `{}`: `contact_set` in port access only selects a placed block or \
                             private subcell site",
                            c.name
                        ),
                    );
                    return;
                }
                let label = format!(
                    "contact_set({}, {:?})",
                    self.variant.name(set.of.band),
                    set.net
                );
                if !tracker.suppress_exports {
                    if let Some(first) = tracker.child_sites.get(&c.name) {
                        self.fail(
                            set.range,
                            format!(
                                "port {port_name:?} exports child site {label} more than once \
                                 (overlaps earlier {first})"
                            ),
                        );
                        return;
                    }
                    tracker.child_sites.insert(c.name.clone(), label.clone());
                }
                let row_name = self.label(self.lines.band(set.of.band));
                out.push(AuthoredAccessLeaf {
                    label,
                    start: set.range.start,
                    end: set.range.end,
                    kind: Some(authored_access_leaf::Kind::ChildSite(Box::new(
                        AuthoredChildSite {
                            contact: c.name.clone(),
                            row: row_name,
                            instance: c.device.clone(),
                            child_port: c.terminal.clone(),
                            child_site_key: c.site_key.clone(),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                });
            }
        }
    }

    fn expand_access_whole_run(
        &mut self,
        port_name: &str,
        id: Id,
        range: Span,
        run_members: &BTreeMap<String, Vec<String>>,
        tracker: &mut PortExportTracker,
        out: &mut Vec<AuthoredAccessLeaf>,
    ) {
        let who = self.variant.name(id);
        match &self.variant.thing(id).def {
            Def::Wire(_) => {
                let Some(made) = self.wires_made.get(&id).cloned() else {
                    self.fail(
                        range,
                        format!(
                            "{who} produced no routed segments to export for port {port_name:?}"
                        ),
                    );
                    return;
                };
                let run_reps: Vec<String> = made
                    .runs
                    .iter()
                    .filter_map(|r| r.first().map(|&k| made.pieces[k].0.clone()))
                    .collect();
                if run_reps.is_empty() {
                    self.fail(
                        range,
                        format!("{who} has no segments to export for port {port_name:?}"),
                    );
                    return;
                }
                let covered: Vec<String> = made
                    .runs
                    .iter()
                    .flat_map(|r| r.iter().map(|&k| made.pieces[k].0.clone()))
                    .collect();
                if let Err(msg) = tracker.claim_segments(port_name, &who, &covered) {
                    self.fail(range, msg);
                    return;
                }
                if !tracker.suppress_exports {
                    for rep in &run_reps {
                        self.export(port_name, rep, true);
                    }
                }
                out.push(AuthoredAccessLeaf {
                    label: who,
                    start: range.start,
                    end: range.end,
                    kind: Some(authored_access_leaf::Kind::Segments(Box::new(
                        AuthoredSegments {
                            segments: run_reps,
                            expand_whole_run: true,
                            straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                });
            }
            Def::Column(_) => {
                let Some(col) = self.columns_made.get(&id) else {
                    self.fail(
                        range,
                        format!(
                            "{who} produced no routed segments to export for port {port_name:?}"
                        ),
                    );
                    return;
                };
                let run_reps: Vec<String> = col
                    .runs
                    .iter()
                    .filter_map(|r| r.first().map(|&k| col.pieces[k].0.clone()))
                    .collect();
                if run_reps.is_empty() {
                    self.fail(
                        range,
                        format!("{who} has no segments to export for port {port_name:?}"),
                    );
                    return;
                }
                let covered: Vec<String> = col
                    .runs
                    .iter()
                    .flat_map(|r| r.iter().map(|&k| col.pieces[k].0.clone()))
                    .collect();
                if let Err(msg) = tracker.claim_segments(port_name, &who, &covered) {
                    self.fail(range, msg);
                    return;
                }
                if !tracker.suppress_exports {
                    for rep in &run_reps {
                        self.export(port_name, rep, true);
                    }
                }
                out.push(AuthoredAccessLeaf {
                    label: who,
                    start: range.start,
                    end: range.end,
                    kind: Some(authored_access_leaf::Kind::Segments(Box::new(
                        AuthoredSegments {
                            segments: run_reps,
                            expand_whole_run: true,
                            straight_orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                });
            }
            Def::Rail(_) => {
                let Some(rail_made) = self.rails_made.get(&id) else {
                    self.fail(
                        range,
                        format!("{who} has no placed rail to export for port {port_name:?}"),
                    );
                    return;
                };
                let row_name = rail_made.row_name.clone();
                let source_contact = rail_made.source_contact.clone();
                let pins = rail_made.pins.clone();
                let beyond_pieces = rail_made.beyond_pieces.clone();
                let ends = rail_made.ends.clone();

                let mut extra_segments: Vec<String> = Vec::new();
                for edge in [Edge::Left, Edge::Right] {
                    if let Some(pieces) = beyond_pieces.get(&edge) {
                        for (p, _) in pieces {
                            extra_segments.push(p.clone());
                        }
                    }
                }
                if !tracker.suppress_exports {
                    if let Some(first) = tracker.rails.get(&row_name) {
                        self.fail(
                            range,
                            format!(
                                "port {port_name:?} exports {who} more than once (overlaps \
                                 earlier {first})"
                            ),
                        );
                        return;
                    }
                    if let Err(msg) = tracker.claim_segments(port_name, &who, &extra_segments) {
                        self.fail(range, msg);
                        return;
                    }
                    tracker.rails.insert(row_name.clone(), who.clone());

                    // Export the rail body together with all continuing extensions as
                    // one physical pin rectangle matching `AuthoredRail`.
                    let mut left: Vec<String> = beyond_pieces
                        .get(&Edge::Left)
                        .map(|m| m.iter().map(|(p, _)| p.clone()).collect())
                        .unwrap_or_default();
                    let right: Vec<String> = beyond_pieces
                        .get(&Edge::Right)
                        .map(|m| m.iter().map(|(p, _)| p.clone()).collect())
                        .unwrap_or_default();
                    left.reverse();
                    if !left.is_empty() || !right.is_empty() {
                        let rail_pin = ends
                            .get(&Edge::Left)
                            .or_else(|| ends.get(&Edge::Right))
                            .or_else(|| pins.first())
                            .cloned();
                        let mut members: Vec<String> = left;
                        if let Some(pin) = rail_pin {
                            members.push(pin);
                        }
                        members.extend(right);
                        let first = members.remove(0);
                        self.export_parts(port_name, &first, members);
                    } else if let Some(pin) = pins.first() {
                        self.export(port_name, pin, false);
                    } else {
                        let pin = format!("{}.pin", self.label(id));
                        let what = format!("the pin of {who}, exported by `interface`");
                        if self.rail_pin(&pin, &source_contact, range, what) {
                            self.export(port_name, &pin, false);
                        }
                    }
                }
                out.push(AuthoredAccessLeaf {
                    label: who,
                    start: range.start,
                    end: range.end,
                    kind: Some(authored_access_leaf::Kind::Rail(Box::new(AuthoredRail {
                        row: row_name,
                        extra_segments,
                        ..Default::default()
                    }))),
                    ..Default::default()
                });
            }
            Def::Strap(_) => {
                let Some(expanded) = self.labelled_straps.get(&id) else {
                    self.fail(
                        range,
                        format!("{who} produced no geometry to export for port {port_name:?}"),
                    );
                    return;
                };
                match expanded {
                    StrapExpanded::Beside { made, .. } => {
                        let run_reps: Vec<String> = made
                            .runs
                            .iter()
                            .filter_map(|r| r.first().map(|&k| made.pieces[k].0.clone()))
                            .collect();
                        if run_reps.is_empty() {
                            self.fail(
                                range,
                                format!("{who} has no segments to export for port {port_name:?}"),
                            );
                            return;
                        }
                        let covered: Vec<String> = made
                            .runs
                            .iter()
                            .flat_map(|r| r.iter().map(|&k| made.pieces[k].0.clone()))
                            .collect();
                        if let Err(msg) = tracker.claim_segments(port_name, &who, &covered) {
                            self.fail(range, msg);
                            return;
                        }
                        if !tracker.suppress_exports {
                            for rep in &run_reps {
                                self.export(port_name, rep, true);
                            }
                        }
                        out.push(AuthoredAccessLeaf {
                            label: who,
                            start: range.start,
                            end: range.end,
                            kind: Some(authored_access_leaf::Kind::Segments(Box::new(
                                AuthoredSegments {
                                    segments: run_reps,
                                    expand_whole_run: true,
                                    straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                                    ..Default::default()
                                },
                            ))),
                            ..Default::default()
                        });
                    }
                    StrapExpanded::Rows { links, .. } => {
                        let links = links.clone();
                        if links.is_empty() {
                            self.fail(
                                range,
                                format!("{who} has no segments to export for port {port_name:?}"),
                            );
                            return;
                        }
                        let chains = rows_strap_chains(&links, run_members);
                        let single_straight = chains.len() == 1;
                        let pieces: Vec<String> = if single_straight {
                            chains[0].1.iter().map(|s| (*s).to_string()).collect()
                        } else {
                            links.iter().map(|(p, ..)| p.clone()).collect()
                        };
                        if let Err(msg) = tracker.claim_segments(port_name, &who, &pieces) {
                            self.fail(range, msg);
                            return;
                        }
                        if !tracker.suppress_exports {
                            if single_straight {
                                self.export_straight_pieces(port_name, &pieces);
                            } else {
                                for p in &pieces {
                                    self.export(port_name, p, false);
                                }
                            }
                        }
                        let orientation = if single_straight {
                            Axis::AXIS_VERTICAL
                        } else {
                            Axis::AXIS_UNSPECIFIED
                        };
                        out.push(AuthoredAccessLeaf {
                            label: who,
                            start: range.start,
                            end: range.end,
                            kind: Some(authored_access_leaf::Kind::Segments(Box::new(
                                AuthoredSegments {
                                    segments: pieces,
                                    expand_whole_run: false,
                                    straight_orientation: EnumValue::from(orientation),
                                    ..Default::default()
                                },
                            ))),
                            ..Default::default()
                        });
                    }
                    StrapExpanded::Diode { pieces, .. } => {
                        let pieces = pieces.clone();
                        if pieces.is_empty() {
                            self.fail(
                                range,
                                format!("{who} has no segments to export for port {port_name:?}"),
                            );
                            return;
                        }
                        if let Err(msg) = tracker.claim_segments(port_name, &who, &pieces) {
                            self.fail(range, msg);
                            return;
                        }
                        if !tracker.suppress_exports {
                            for p in &pieces {
                                self.export(port_name, p, false);
                            }
                        }
                        let orientation = self.single_segment_axis(&pieces);
                        out.push(AuthoredAccessLeaf {
                            label: who,
                            start: range.start,
                            end: range.end,
                            kind: Some(authored_access_leaf::Kind::Segments(Box::new(
                                AuthoredSegments {
                                    segments: pieces,
                                    expand_whole_run: false,
                                    straight_orientation: EnumValue::from(orientation),
                                    ..Default::default()
                                },
                            ))),
                            ..Default::default()
                        });
                    }
                    StrapExpanded::LonePin { node, .. } => {
                        let node = node.clone();
                        if !tracker.suppress_exports {
                            if let Some(first) = tracker.pin_nodes.get(&node) {
                                self.fail(
                                    range,
                                    format!(
                                        "port {port_name:?} exports {who} more than once \
                                         (overlaps earlier {first})"
                                    ),
                                );
                                return;
                            }
                            tracker.pin_nodes.insert(node.clone(), who.clone());
                            self.export(port_name, &node, false);
                        }
                        out.push(AuthoredAccessLeaf {
                            label: who,
                            start: range.start,
                            end: range.end,
                            kind: Some(authored_access_leaf::Kind::PinNode(node)),
                            ..Default::default()
                        });
                    }
                }
            }
            _ => {
                self.fail(
                    range,
                    format!("{who} is not a conductor that can be exported for port {port_name:?}"),
                );
            }
        }
    }

    fn expand_access_edge_part(
        &mut self,
        port_name: &str,
        run_id: Id,
        edge: Edge,
        range: Span,
        tracker: &mut PortExportTracker,
        out: &mut Vec<AuthoredAccessLeaf>,
    ) {
        let who = self.variant.name(run_id);
        let (piece, orientation) = match &self.variant.thing(run_id).def {
            Def::Wire(_) => {
                let Some(made) = self.wires_made.get(&run_id) else {
                    self.fail(range, format!("{who} has no expanded run for `edge_part`"));
                    return;
                };
                let end_node = format!("{}.{edge}", made.name);
                let found = made
                    .pieces
                    .iter()
                    .find(|(_, a, b)| *a == end_node || *b == end_node)
                    .map(|(p, ..)| p.clone());
                (found, Axis::AXIS_HORIZONTAL)
            }
            Def::Column(_) => {
                let Some(col) = self.columns_made.get(&run_id) else {
                    self.fail(
                        range,
                        format!("{who} has no expanded column for `edge_part`"),
                    );
                    return;
                };
                let at = if edge == Edge::Top {
                    0
                } else {
                    col.chain.len().saturating_sub(2)
                };
                let found = col
                    .pieces
                    .iter()
                    .find(|(_, k)| *k == at)
                    .map(|(p, _)| p.clone());
                (found, Axis::AXIS_VERTICAL)
            }
            Def::Rail(_) => {
                let Some(rail) = self.rails_made.get(&run_id) else {
                    self.fail(range, format!("{who} has no expanded rail for `edge_part`"));
                    return;
                };
                let found = rail
                    .edges
                    .iter()
                    .find(|(e, ..)| *e == edge)
                    .map(|(_, p, _)| p.clone());
                (found, Axis::AXIS_HORIZONTAL)
            }
            _ => (None, Axis::AXIS_UNSPECIFIED),
        };
        let Some(piece) = piece else {
            self.fail(
                range,
                format!(
                    "`edge_part({who}, {edge:?})` matched no segment reaching the {edge:?} edge"
                ),
            );
            return;
        };
        let label = format!("edge_part({who}, {edge:?})");
        if let Err(msg) = tracker.claim_segments(port_name, &label, std::slice::from_ref(&piece)) {
            self.fail(range, msg);
            return;
        }
        if !tracker.suppress_exports {
            self.export(port_name, &piece, false);
        }
        out.push(AuthoredAccessLeaf {
            label,
            start: range.start,
            end: range.end,
            kind: Some(authored_access_leaf::Kind::Segments(Box::new(
                AuthoredSegments {
                    segments: vec![piece],
                    expand_whole_run: false,
                    straight_orientation: EnumValue::from(orientation),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn expand_access_run_at_end(
        &mut self,
        port_name: &str,
        run_id: Id,
        edge: Edge,
        range: Span,
        run_members: &BTreeMap<String, Vec<String>>,
        tracker: &mut PortExportTracker,
        out: &mut Vec<AuthoredAccessLeaf>,
    ) {
        let who = self.variant.name(run_id);
        let label = format!("run_at_end({who}, {edge:?})");
        match &self.variant.thing(run_id).def {
            Def::Wire(_) => {
                let Some(made) = self.wires_made.get(&run_id).cloned() else {
                    self.fail(range, format!("{who} has no expanded run for `run_at_end`"));
                    return;
                };
                let end_node = format!("{}.{edge}", made.name);
                let Some(piece) = made
                    .pieces
                    .iter()
                    .find(|(_, a, b)| *a == end_node || *b == end_node)
                    .map(|(p, ..)| p.clone())
                else {
                    self.fail(
                        range,
                        format!(
                            "`run_at_end({who}, {edge:?})` matched no run reaching the {edge:?} edge"
                        ),
                    );
                    return;
                };
                let covered = run_members
                    .get(&piece)
                    .cloned()
                    .unwrap_or_else(|| vec![piece.clone()]);
                if let Err(msg) = tracker.claim_segments(port_name, &label, &covered) {
                    self.fail(range, msg);
                    return;
                }
                if !tracker.suppress_exports {
                    self.export(port_name, &piece, true);
                }
                out.push(AuthoredAccessLeaf {
                    label,
                    start: range.start,
                    end: range.end,
                    kind: Some(authored_access_leaf::Kind::Segments(Box::new(
                        AuthoredSegments {
                            segments: vec![piece],
                            expand_whole_run: true,
                            straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                });
            }
            Def::Column(_) => {
                let Some(col) = self.columns_made.get(&run_id) else {
                    self.fail(
                        range,
                        format!("{who} has no expanded column for `run_at_end`"),
                    );
                    return;
                };
                let at = if edge == Edge::Top {
                    0
                } else {
                    col.chain.len().saturating_sub(2)
                };
                let Some(piece) = col
                    .pieces
                    .iter()
                    .find(|(_, k)| *k == at)
                    .map(|(p, _)| p.clone())
                else {
                    self.fail(
                        range,
                        format!(
                            "`run_at_end({who}, {edge:?})` matched no run reaching the {edge:?} edge"
                        ),
                    );
                    return;
                };
                let covered = run_members
                    .get(&piece)
                    .cloned()
                    .unwrap_or_else(|| vec![piece.clone()]);
                if let Err(msg) = tracker.claim_segments(port_name, &label, &covered) {
                    self.fail(range, msg);
                    return;
                }
                if !tracker.suppress_exports {
                    self.export(port_name, &piece, true);
                }
                out.push(AuthoredAccessLeaf {
                    label,
                    start: range.start,
                    end: range.end,
                    kind: Some(authored_access_leaf::Kind::Segments(Box::new(
                        AuthoredSegments {
                            segments: vec![piece],
                            expand_whole_run: true,
                            straight_orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                });
            }
            Def::Rail(_) => {
                let Some(rail) = self.rails_made.get(&run_id) else {
                    self.fail(
                        range,
                        format!("{who} has no expanded rail for `run_at_end`"),
                    );
                    return;
                };
                let Some(pieces) = rail.beyond_pieces.get(&edge) else {
                    self.fail(
                        range,
                        format!(
                            "`run_at_end({who}, {edge:?})` matched no extension reaching the \
                             {edge:?} edge"
                        ),
                    );
                    return;
                };
                let segs: Vec<String> = pieces.iter().map(|(p, _)| p.clone()).collect();
                if segs.is_empty() {
                    self.fail(
                        range,
                        format!(
                            "`run_at_end({who}, {edge:?})` matched no extension reaching the \
                             {edge:?} edge"
                        ),
                    );
                    return;
                }
                if let Err(msg) = tracker.claim_segments(port_name, &label, &segs) {
                    self.fail(range, msg);
                    return;
                }
                let last = segs.last().expect("non-empty").clone();
                let expand_whole_run = segs.len() > 1;
                if !tracker.suppress_exports {
                    self.export(port_name, &last, expand_whole_run);
                }
                out.push(AuthoredAccessLeaf {
                    label,
                    start: range.start,
                    end: range.end,
                    kind: Some(authored_access_leaf::Kind::Segments(Box::new(
                        AuthoredSegments {
                            segments: vec![last],
                            expand_whole_run,
                            straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                });
            }
            _ => {
                self.fail(range, format!("`run_at_end` does not apply to {who}"));
            }
        }
    }

    /// Resolve a `JoinEndpoint` to the placed `Contact.name`s it selects (for
    /// `ContactSet`, `Gate`, or row/band `Thing`), or `None` when it names a
    /// column/rail/via/join-label rather than contacts.
    fn endpoint_contacts(&mut self, ep: &JoinEndpoint) -> Option<Vec<String>> {
        match ep {
            JoinEndpoint::ContactSet(set) => {
                let contacts = self.contact_set(set, "between_joins")?;
                Some(contacts.into_iter().map(|c| c.name.clone()).collect())
            }
            JoinEndpoint::Gate {
                of,
                net,
                parts,
                range,
            } => {
                let row = self.row(of.band, *range)?;
                let mut members = self.placed.select(
                    row,
                    &[placed_rust_proto::ledare::rows::contact::Kind::GATE],
                    net,
                    of.half,
                    None,
                );
                if let Some(half) = of.half.filter(|_| !parts.is_empty()) {
                    match crate::contacts::part(&members, half, parts) {
                        Ok(taken) => members = taken,
                        Err((part, given)) => {
                            self.fail(
                                part.range,
                                format!(
                                    "`{}` takes {} of gates, of which it is given {given}",
                                    part.end.word(),
                                    part.words()
                                ),
                            );
                            return None;
                        }
                    }
                }
                Some(members.into_iter().map(|c| c.name.clone()).collect())
            }
            _ => None,
        }
    }

    /// Match a `JoinEndpoint` against stops of a horizontal run (`run::Made`),
    /// returning candidate `(start_stop_idx, end_stop_idx)` spans (single stop
    /// `(i, i)` or bracketed landing `(i, j)`), or an ownership/station error
    /// naming both runs.
    fn match_run_endpoint(
        &mut self,
        run_id: Id,
        run_line: Id,
        made: &super::run::Made,
        ep: &JoinEndpoint,
    ) -> Result<Vec<(usize, usize)>, String> {
        let stop_idx = |node: &str| made.stops.iter().position(|s| s == node);
        let run_name = self.variant.name(run_id);
        match ep {
            JoinEndpoint::Thing(id, _) => match &self.variant.thing(*id).def {
                Def::Column(_) => {
                    if !self.variant.run_lists_column(run_id, *id) {
                        return Err(format!(
                            "`between_joins` on {run_name} references {}, which {run_name} does \
                             not join",
                            self.variant.name(*id)
                        ));
                    }
                    if let Some(station) = self.stations.get(&(*id, run_line))
                        && let Some(i) = stop_idx(&station.name)
                    {
                        return Ok(vec![(i, i)]);
                    }
                    if let Some((_, first, last)) = made.landed.iter().find(|(c, ..)| *c == *id)
                        && let (Some(i), Some(j)) = (stop_idx(first), stop_idx(last))
                    {
                        return Ok(vec![(i.min(j), i.max(j))]);
                    }
                    Ok(Vec::new())
                }
                Def::Via(v) => {
                    let owned = match &self.variant.thing(run_id).def {
                        Def::Wire(_) | Def::Rail(_) => v.of == Some(run_id),
                        Def::Strap(_) => self.variant.strap_owns_via(run_id, *id),
                        _ => false,
                    };
                    if !owned {
                        let (_, owner) = self.variant.via_owner(*id);
                        return Err(format!(
                            "`between_joins` on {run_name} cannot use via {}, which belongs to \
                             {owner}, not {run_name}",
                            self.variant.name(*id)
                        ));
                    }
                    let col = v.column;
                    if let Some(station) = self.stations.get(&(col, run_line))
                        && let Some(i) = stop_idx(&station.name)
                    {
                        return Ok(vec![(i, i)]);
                    }
                    if let Some((_, first, last)) = made.landed.iter().find(|(c, ..)| *c == col)
                        && let (Some(i), Some(j)) = (stop_idx(first), stop_idx(last))
                    {
                        return Ok(vec![(i.min(j), i.max(j))]);
                    }
                    Ok(Vec::new())
                }
                Def::Rail(_) => {
                    let lands = matches!(self.variant.thing(run_id).def, Def::Strap(_))
                        && self
                            .variant
                            .strap_of(run_id)
                            .joins
                            .iter()
                            .flat_map(Item::joins)
                            .any(|j| matches!(j, StrapJoin::Rail(l) if l.rail == *id));
                    if !lands {
                        return Err(format!(
                            "`between_joins` on {run_name} references {}, which {run_name} does \
                             not land on",
                            self.variant.name(*id)
                        ));
                    }
                    let rail_label = self.label(*id);
                    let suffix = format!("/{rail_label}");
                    Ok(made
                        .stops
                        .iter()
                        .enumerate()
                        .filter(|(_, n)| n.ends_with(&suffix))
                        .map(|(i, _)| (i, i))
                        .collect())
                }
                Def::Row(_)
                | Def::Cells(_)
                | Def::Resistors(_)
                | Def::Capacitors(_)
                | Def::CapacitorUnits(_)
                | Def::Diodes(_) => {
                    let row_prefix = format!("{}.", self.label(*id));
                    Ok(made
                        .stop_keys
                        .iter()
                        .enumerate()
                        .filter(|(_, ks)| ks.iter().any(|k| k.starts_with(&row_prefix)))
                        .map(|(i, _)| (i, i))
                        .collect())
                }
                _ => Ok(Vec::new()),
            },
            JoinEndpoint::JoinLabel {
                name, def_range, ..
            } => {
                if let Some((owner_id, owner_desc)) = self.variant.join_label_owner(*def_range) {
                    if owner_id != Some(run_id) {
                        return Err(format!(
                            "`between_joins` on {run_name} cannot use join `{name}`, which \
                             belongs to {owner_desc}, not {run_name}"
                        ));
                    }
                } else {
                    return Err(format!(
                        "`between_joins` on {run_name} cannot use join `{name}`, which does not \
                         belong to {run_name}"
                    ));
                }
                Ok(made
                    .stop_ranges
                    .iter()
                    .enumerate()
                    .filter(|(_, srs)| srs.contains(def_range))
                    .map(|(i, _)| (i, i))
                    .collect())
            }
            JoinEndpoint::ContactSet(_) | JoinEndpoint::Gate { .. } => {
                let Some(contacts) = self.endpoint_contacts(ep) else {
                    return Ok(Vec::new());
                };
                let set: BTreeSet<&str> = contacts.iter().map(String::as_str).collect();
                Ok(made
                    .stop_keys
                    .iter()
                    .enumerate()
                    .filter(|(_, ks)| {
                        ks.iter().any(|k| {
                            set.contains(k.as_str())
                                || k.strip_suffix(".left_end")
                                    .or_else(|| k.strip_suffix(".right_end"))
                                    .is_some_and(|base| set.contains(base))
                        })
                    })
                    .map(|(i, _)| (i, i))
                    .collect())
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn expand_access_between_joins(
        &mut self,
        port_name: &str,
        run_id: Id,
        first: &JoinEndpoint,
        last: &JoinEndpoint,
        range: Span,
        run_members: &BTreeMap<String, Vec<String>>,
        tracker: &mut PortExportTracker,
        out: &mut Vec<AuthoredAccessLeaf>,
    ) {
        let who = self.variant.name(run_id);
        if self.variant.same_join_endpoint(run_id, first, last) {
            self.fail(
                range,
                format!(
                    "`between_joins` on {who} requires two distinct endpoints, not the same \
                     endpoint twice"
                ),
            );
            return;
        }
        match &self.variant.thing(run_id).def {
            Def::Wire(wire) => {
                let run_line = wire.track;
                let Some(made) = self.wires_made.get(&run_id).cloned() else {
                    self.fail(
                        range,
                        format!("{who} has no expanded run for `between_joins`"),
                    );
                    return;
                };
                self.expand_between_on_run(
                    port_name, run_id, &who, run_line, &made, first, last, range, tracker, out,
                );
            }
            Def::Strap(_) => {
                let Some(expanded) = self.labelled_straps.get(&run_id) else {
                    self.fail(
                        range,
                        format!("{who} has no expanded pieces for `between_joins`"),
                    );
                    return;
                };
                match expanded {
                    StrapExpanded::Beside { line, made, .. } => {
                        let line = *line;
                        let made = made.clone();
                        self.expand_between_on_run(
                            port_name, run_id, &who, line, &made, first, last, range, tracker, out,
                        );
                    }
                    StrapExpanded::Rows { links, .. } => {
                        let links = links.clone();
                        let a_contacts = match self.resolve_rows_strap_endpoint(run_id, first) {
                            Ok(c) => c,
                            Err(msg) => {
                                self.fail(first.range(), msg);
                                return;
                            }
                        };
                        let b_contacts = match self.resolve_rows_strap_endpoint(run_id, last) {
                            Ok(c) => c,
                            Err(msg) => {
                                self.fail(last.range(), msg);
                                return;
                            }
                        };
                        let a_set: BTreeSet<&str> = a_contacts.iter().map(String::as_str).collect();
                        let b_set: BTreeSet<&str> = b_contacts.iter().map(String::as_str).collect();
                        if !a_set.is_empty() && a_set == b_set {
                            self.fail(
                                range,
                                format!(
                                    "`between_joins` on {who} requires two distinct endpoints, not \
                                     the same endpoint twice"
                                ),
                            );
                            return;
                        }
                        let chains = rows_strap_chains(&links, run_members);
                        let mut matched: Vec<Vec<String>> = Vec::new();
                        for (contacts, pieces) in chains {
                            for i in 0..contacts.len() {
                                for j in (i + 1)..contacts.len() {
                                    let ab =
                                        a_set.contains(contacts[i]) && b_set.contains(contacts[j]);
                                    let ba =
                                        b_set.contains(contacts[i]) && a_set.contains(contacts[j]);
                                    if ab || ba {
                                        let sub: Vec<String> =
                                            pieces[i..j].iter().map(|p| (*p).to_string()).collect();
                                        if !matched.contains(&sub) {
                                            matched.push(sub);
                                        }
                                    }
                                }
                            }
                        }
                        match matched.as_slice() {
                            [selected] => {
                                let label = format!("between_joins({who}, ...)");
                                if let Err(msg) =
                                    tracker.claim_segments(port_name, &label, selected)
                                {
                                    self.fail(range, msg);
                                    return;
                                }
                                if !tracker.suppress_exports {
                                    self.export_straight_pieces(port_name, selected);
                                }
                                out.push(AuthoredAccessLeaf {
                                    label,
                                    start: range.start,
                                    end: range.end,
                                    kind: Some(authored_access_leaf::Kind::Segments(Box::new(
                                        AuthoredSegments {
                                            segments: selected.clone(),
                                            expand_whole_run: false,
                                            straight_orientation: EnumValue::from(
                                                Axis::AXIS_VERTICAL,
                                            ),
                                            ..Default::default()
                                        },
                                    ))),
                                    ..Default::default()
                                });
                            }
                            [] => {
                                self.fail(
                                    range,
                                    format!(
                                        "`between_joins` on {who} matched no facing pair or \
                                         continuous vertical subrun between the two endpoints"
                                    ),
                                );
                            }
                            many => {
                                let names: Vec<String> =
                                    many.iter().map(|s| s.join("..")).collect();
                                self.fail(
                                    range,
                                    format!(
                                        "`between_joins` on {who} is ambiguous across {} competing \
                                         subruns ({}): narrow the endpoints to select one subrun",
                                        many.len(),
                                        names.join(", ")
                                    ),
                                );
                            }
                        }
                    }
                    _ => {
                        self.fail(
                            range,
                            format!(
                                "`between_joins` does not support diode or lone-terminal strap \
                                 {who}"
                            ),
                        );
                    }
                }
            }
            Def::Column(_) => {
                let Some(col) = self.columns_made.get(&run_id) else {
                    self.fail(
                        range,
                        format!("{who} has no expanded column for `between_joins`"),
                    );
                    return;
                };
                let chain = col.chain.clone();
                let pieces = col.pieces.clone();
                let runs = col.runs.clone();
                let a_idx = match self.match_column_endpoint(run_id, &chain, first) {
                    Ok(idx) => idx,
                    Err(msg) => {
                        self.fail(first.range(), msg);
                        return;
                    }
                };
                let b_idx = match self.match_column_endpoint(run_id, &chain, last) {
                    Ok(idx) => idx,
                    Err(msg) => {
                        self.fail(last.range(), msg);
                        return;
                    }
                };
                if !a_idx.is_empty() && a_idx == b_idx {
                    self.fail(
                        range,
                        format!(
                            "`between_joins` on {who} requires two distinct endpoints, not the \
                             same endpoint twice"
                        ),
                    );
                    return;
                }
                let mut valid: Vec<(usize, usize)> = Vec::new();
                for &i in &a_idx {
                    for &j in &b_idx {
                        if i == j {
                            continue;
                        }
                        let (lo, hi) = (i.min(j), i.max(j));
                        let seg_indices: Vec<usize> = pieces
                            .iter()
                            .enumerate()
                            .filter(|(_, (_, k))| lo <= *k && *k < hi)
                            .map(|(pi, _)| pi)
                            .collect();
                        if !seg_indices.is_empty()
                            && runs
                                .iter()
                                .any(|r| seg_indices.iter().all(|pi| r.contains(pi)))
                            && !valid.contains(&(lo, hi))
                        {
                            valid.push((lo, hi));
                        }
                    }
                }
                match valid.as_slice() {
                    [(lo, hi)] => {
                        let names: Vec<String> = pieces
                            .iter()
                            .filter(|(_, k)| *lo <= *k && *k < *hi)
                            .map(|(p, _)| p.clone())
                            .collect();
                        let label = format!("between_joins({who}, ...)");
                        if let Err(msg) = tracker.claim_segments(port_name, &label, &names) {
                            self.fail(range, msg);
                            return;
                        }
                        if !tracker.suppress_exports {
                            for piece in &names {
                                self.export(port_name, piece, false);
                            }
                        }
                        out.push(AuthoredAccessLeaf {
                            label,
                            start: range.start,
                            end: range.end,
                            kind: Some(authored_access_leaf::Kind::Segments(Box::new(
                                AuthoredSegments {
                                    segments: names,
                                    expand_whole_run: false,
                                    straight_orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                                    ..Default::default()
                                },
                            ))),
                            ..Default::default()
                        });
                    }
                    [] => self.fail(
                        range,
                        format!(
                            "`between_joins` on column {who} matched no continuous subrun between \
                             the two endpoints"
                        ),
                    ),
                    many => self.fail(
                        range,
                        format!(
                            "`between_joins` on column {who} is ambiguous across {} competing \
                             subruns",
                            many.len()
                        ),
                    ),
                }
            }
            Def::Rail(_) => {
                let Some(rail) = self.rails_made.get(&run_id) else {
                    self.fail(
                        range,
                        format!("{who} has no expanded rail for `between_joins`"),
                    );
                    return;
                };
                let beyond_pieces = rail.beyond_pieces.clone();
                let col_of = |ep: &JoinEndpoint| -> Result<Id, String> {
                    match ep {
                        JoinEndpoint::Thing(id, _) => match &self.variant.thing(*id).def {
                            Def::Column(_) => Ok(*id),
                            Def::Via(v) => {
                                if v.of != Some(run_id) {
                                    let (_, owner) = self.variant.via_owner(*id);
                                    return Err(format!(
                                        "`between_joins` on rail {who} cannot use via {}, which \
                                         belongs to {owner}, not {who}",
                                        self.variant.name(*id)
                                    ));
                                }
                                Ok(v.column)
                            }
                            _ => Err(format!(
                                "`between_joins` on rail {who} requires two column stops beyond \
                                 one end of the rail"
                            )),
                        },
                        _ => Err(format!(
                            "`between_joins` on rail {who} requires two column stops beyond one \
                             end of the rail"
                        )),
                    }
                };
                let ca = match col_of(first) {
                    Ok(c) => c,
                    Err(msg) => {
                        self.fail(first.range(), msg);
                        return;
                    }
                };
                let cb = match col_of(last) {
                    Ok(c) => c,
                    Err(msg) => {
                        self.fail(last.range(), msg);
                        return;
                    }
                };
                let mut found_sets: Vec<Vec<String>> = Vec::new();
                for made in beyond_pieces.values() {
                    let at = |column: Id| made.iter().position(|(_, c)| *c == Some(column));
                    if let (Some(i), Some(j)) = (at(ca), at(cb))
                        && i != j
                    {
                        let (lo, hi) = (i.min(j), i.max(j));
                        found_sets.push(made[lo + 1..=hi].iter().map(|(p, _)| p.clone()).collect());
                    }
                }
                match found_sets.as_slice() {
                    [names] if !names.is_empty() => {
                        let label = format!("between_joins({who}, ...)");
                        if let Err(msg) = tracker.claim_segments(port_name, &label, names) {
                            self.fail(range, msg);
                            return;
                        }
                        if !tracker.suppress_exports {
                            for p in names {
                                self.export(port_name, p, false);
                            }
                        }
                        out.push(AuthoredAccessLeaf {
                            label,
                            start: range.start,
                            end: range.end,
                            kind: Some(authored_access_leaf::Kind::Segments(Box::new(
                                AuthoredSegments {
                                    segments: names.clone(),
                                    expand_whole_run: false,
                                    straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                                    ..Default::default()
                                },
                            ))),
                            ..Default::default()
                        });
                    }
                    _ => self.fail(
                        range,
                        format!(
                            "`between_joins` on rail {who} matched no continuous subrun between \
                             those two columns"
                        ),
                    ),
                }
            }
            _ => {
                self.fail(range, format!("`between_joins` does not apply to {who}"));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn expand_between_on_run(
        &mut self,
        port_name: &str,
        run_id: Id,
        who: &str,
        run_line: Id,
        made: &super::run::Made,
        first: &JoinEndpoint,
        last: &JoinEndpoint,
        range: Span,
        tracker: &mut PortExportTracker,
        out: &mut Vec<AuthoredAccessLeaf>,
    ) {
        if self.variant.same_join_endpoint(run_id, first, last) {
            self.fail(
                range,
                format!(
                    "`between_joins` on {who} requires two distinct endpoints, not the same \
                     endpoint twice"
                ),
            );
            return;
        }
        let a_spans = match self.match_run_endpoint(run_id, run_line, made, first) {
            Ok(spans) => spans,
            Err(msg) => {
                self.fail(first.range(), msg);
                return;
            }
        };
        let b_spans = match self.match_run_endpoint(run_id, run_line, made, last) {
            Ok(spans) => spans,
            Err(msg) => {
                self.fail(last.range(), msg);
                return;
            }
        };
        let is_stop_set =
            |spans: &[(usize, usize)]| !spans.is_empty() && spans.iter().all(|(lo, hi)| lo == hi);
        if is_stop_set(&a_spans) && a_spans == b_spans {
            self.fail(
                range,
                format!(
                    "`between_joins` on {who} requires two distinct endpoints, not the same \
                     endpoint twice"
                ),
            );
            return;
        }
        let mut valid: Vec<(usize, usize)> = Vec::new();
        for &(a0, a1) in &a_spans {
            for &(b0, b1) in &b_spans {
                let lo = a0.min(b0);
                let hi = a1.max(b1);
                if lo >= hi {
                    continue;
                }
                if made.runs.iter().any(|r| (lo..hi).all(|k| r.contains(&k)))
                    && !valid.contains(&(lo, hi))
                {
                    valid.push((lo, hi));
                }
            }
        }
        match valid.as_slice() {
            [(lo, hi)] => {
                let names: Vec<String> = made.pieces[*lo..*hi]
                    .iter()
                    .map(|(p, ..)| p.clone())
                    .collect();
                let label = format!("between_joins({who}, ...)");
                if let Err(msg) = tracker.claim_segments(port_name, &label, &names) {
                    self.fail(range, msg);
                    return;
                }
                if !tracker.suppress_exports {
                    self.export_straight_pieces(port_name, &names);
                }
                out.push(AuthoredAccessLeaf {
                    label,
                    start: range.start,
                    end: range.end,
                    kind: Some(authored_access_leaf::Kind::Segments(Box::new(
                        AuthoredSegments {
                            segments: names,
                            expand_whole_run: false,
                            straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                });
            }
            [] => self.fail(
                range,
                format!(
                    "`between_joins` on {who} matched no continuous subrun between the two \
                     endpoints"
                ),
            ),
            many => {
                let desc: Vec<String> = many
                    .iter()
                    .map(|&(lo, hi)| format!("{}..{}", made.stops[lo], made.stops[hi]))
                    .collect();
                self.fail(
                    range,
                    format!(
                        "`between_joins` on {who} is ambiguous across {} competing subruns ({}): \
                         narrow the endpoints to select one subrun",
                        many.len(),
                        desc.join(", ")
                    ),
                );
            }
        }
    }

    fn resolve_rows_strap_endpoint(
        &mut self,
        strap_id: Id,
        ep: &JoinEndpoint,
    ) -> Result<Vec<String>, String> {
        if let Some(contacts) = self.endpoint_contacts(ep) {
            return Ok(contacts);
        }
        match ep {
            JoinEndpoint::Thing(id, range) => {
                let Some(row) = self.row(*id, *range) else {
                    return Ok(Vec::new());
                };
                Ok(row.contacts.iter().map(|c| c.name.clone()).collect())
            }
            JoinEndpoint::JoinLabel {
                name, def_range, ..
            } => {
                let target = *def_range;
                let strap_name = self.variant.name(strap_id);
                if let Some((owner_id, owner_desc)) = self.variant.join_label_owner(target) {
                    if owner_id != Some(strap_id) {
                        return Err(format!(
                            "`between_joins` on {strap_name} cannot use join `{name}`, which \
                             belongs to {owner_desc}, not {strap_name}"
                        ));
                    }
                } else {
                    return Err(format!(
                        "`between_joins` on {strap_name} cannot use join `{name}`, which does not \
                         belong to {strap_name}"
                    ));
                }
                let strap = self.variant.strap_of(strap_id);
                for join in strap.joins.iter().flat_map(Item::joins) {
                    match join {
                        StrapJoin::Contacts(c) if c.range == target => {
                            let set = stick_frontend::variant::ContactSet {
                                of: c.of,
                                net: c.net.clone(),
                                parts: Vec::new(),
                                pins: c.pins.clone(),
                                range: c.range,
                            };
                            return Ok(self
                                .contact_set(&set, "between_joins")
                                .map(|cs| cs.into_iter().map(|c| c.name.clone()).collect())
                                .unwrap_or_default());
                        }
                        StrapJoin::Gate(g) if g.range == target => {
                            return Ok(self
                                .endpoint_contacts(&JoinEndpoint::Gate {
                                    of: g.of,
                                    net: g.net.clone(),
                                    parts: Vec::new(),
                                    range: g.range,
                                })
                                .unwrap_or_default());
                        }
                        _ => {}
                    }
                }
                Ok(Vec::new())
            }
            _ => Ok(Vec::new()),
        }
    }

    fn match_column_endpoint(
        &mut self,
        col_id: Id,
        chain: &[(String, Vec<Id>)],
        ep: &JoinEndpoint,
    ) -> Result<Vec<usize>, String> {
        let col_name = self.variant.name(col_id);
        let station_matches = |this: &Self, line: Id| -> Vec<usize> {
            let Some(station) = this.stations.get(&(col_id, line)) else {
                return Vec::new();
            };
            chain
                .iter()
                .enumerate()
                .filter(|(_, (node, lines))| *node == station.name && lines.contains(&line))
                .map(|(i, _)| i)
                .collect()
        };
        match ep {
            JoinEndpoint::Thing(id, _) => match &self.variant.thing(*id).def {
                Def::Track(_) => {
                    let matches = station_matches(self, *id);
                    if matches.is_empty() {
                        return Err(format!(
                            "`between_joins` on column {col_name} references {}, which {col_name} \
                             does not cross",
                            self.variant.name(*id)
                        ));
                    }
                    Ok(matches)
                }
                Def::Rail(_) => {
                    let matches = station_matches(self, *id);
                    if matches.is_empty() {
                        return Err(format!(
                            "`between_joins` on column {col_name} references {}, which {col_name} \
                             does not join",
                            self.variant.name(*id)
                        ));
                    }
                    Ok(matches)
                }
                Def::Via(v) => {
                    if v.column != col_id {
                        return Err(format!(
                            "`between_joins` on column {col_name} cannot use via {}, which \
                             belongs to {}, not {col_name}",
                            self.variant.name(*id),
                            self.variant.name(v.column)
                        ));
                    }
                    let Some(line) = super::stations::line_of_via(self.variant, *id) else {
                        return Err(format!(
                            "`between_joins` on column {col_name} references via {}, which has no \
                             station on {col_name}",
                            self.variant.name(*id)
                        ));
                    };
                    let matches = station_matches(self, line);
                    if matches.is_empty() {
                        return Err(format!(
                            "`between_joins` on column {col_name} references via {}, which has no \
                             expanded station on {col_name}",
                            self.variant.name(*id)
                        ));
                    }
                    Ok(matches)
                }
                Def::Wire(w) => {
                    if !self.variant.run_lists_column(*id, col_id) {
                        return Err(format!(
                            "`between_joins` on column {col_name} references {}, which does not \
                             join {col_name}",
                            self.variant.name(*id)
                        ));
                    }
                    Ok(station_matches(self, w.track))
                }
                Def::Strap(_) => {
                    if !self.variant.run_lists_column(*id, col_id) {
                        return Err(format!(
                            "`between_joins` on column {col_name} references {}, which does not \
                             join {col_name}",
                            self.variant.name(*id)
                        ));
                    }
                    match super::stations::strap_kind(self.variant, self.variant.strap_of(*id)) {
                        super::stations::StrapKind::Beside(Some(line)) => {
                            Ok(station_matches(self, line))
                        }
                        _ => Ok(Vec::new()),
                    }
                }
                _ => Err(format!(
                    "`between_joins` on column {col_name} cannot stop at {}",
                    self.variant.name(*id)
                )),
            },
            JoinEndpoint::ContactSet(_) | JoinEndpoint::Gate { .. } => {
                let Some(contacts) = self.endpoint_contacts(ep) else {
                    return Ok(Vec::new());
                };
                let set: BTreeSet<&str> = contacts.iter().map(String::as_str).collect();
                let nodes: BTreeSet<&str> = set
                    .iter()
                    .filter_map(|c| self.pin_nodes.get(*c).map(String::as_str))
                    .chain(set.iter().copied())
                    .collect();
                Ok(chain
                    .iter()
                    .enumerate()
                    .filter(|(_, (node, _))| nodes.contains(node.as_str()))
                    .map(|(i, _)| i)
                    .collect())
            }
            JoinEndpoint::JoinLabel {
                name, def_range, ..
            } => {
                let owner_desc = self
                    .variant
                    .join_label_owner(*def_range)
                    .map(|(_, desc)| desc)
                    .unwrap_or_else(|| "another run".to_string());
                Err(format!(
                    "`between_joins` on column {col_name} cannot use join `{name}`, which belongs \
                     to {owner_desc}, not {col_name}"
                ))
            }
        }
    }

    fn expand_access_site(
        &mut self,
        port_name: &str,
        pin: &PinEntry,
        range: Span,
        tracker: &mut PortExportTracker,
    ) -> Option<AuthoredAccessLeaf> {
        let Some(row) = self.placed.row_of_instance(&pin.device) else {
            if let Some((row_id, sub, row_opt, pi_opt)) = self.intervening_subcell_row(&pin.device)
            {
                let row_name = self.variant.name(row_id);
                let keys_hint = match (row_opt, pi_opt) {
                    (Some(r), Some(pi)) => format!(
                        " (available site keys on {port_name:?}: {})",
                        Self::format_placed_port_site_keys(r, pi, port_name)
                    ),
                    _ => String::new(),
                };
                self.fail(
                    range,
                    format!(
                        "{} on port {port_name:?} cannot reach through private subcell `{sub}` \
                         placed in {row_name} to inner instance {:?}: address the private cut via \
                         `contact_set({row_name}, {port_name:?}, ...)`{keys_hint}",
                        pin.code(),
                        pin.device
                    ),
                );
            } else {
                self.fail(
                    range,
                    format!(
                        "{} on port {port_name:?}: instance {:?} is not placed in any row",
                        pin.code(),
                        pin.device
                    ),
                );
            }
            return None;
        };
        let contact = match self.placed.select_child_site(
            row,
            &pin.device,
            &pin.terminal,
            pin.site.as_ref().map(|s| s.value.as_str()),
            &format!("port {port_name:?}"),
        ) {
            Ok(c) => c,
            Err(msg) => {
                self.fail(range, msg);
                return None;
            }
        };
        let label = pin.code();
        if !tracker.suppress_exports {
            if let Some(first) = tracker.child_sites.get(&contact.name) {
                self.fail(
                    range,
                    format!(
                        "port {port_name:?} exports child site {label} more than once (overlaps \
                         earlier {first})"
                    ),
                );
                return None;
            }
            tracker
                .child_sites
                .insert(contact.name.clone(), label.clone());
        }
        Some(AuthoredAccessLeaf {
            label,
            start: range.start,
            end: range.end,
            kind: Some(authored_access_leaf::Kind::ChildSite(Box::new(
                AuthoredChildSite {
                    contact: contact.name.clone(),
                    row: row.name.clone(),
                    instance: contact.device.clone(),
                    child_port: contact.terminal.clone(),
                    child_site_key: contact.site_key.clone(),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        })
    }

    fn expand_authored_landmark(
        &mut self,
        rows: &Rows,
        lm: &LandmarkDecl,
        run_members: &BTreeMap<String, Vec<String>>,
    ) -> Option<AuthoredLandmark> {
        let (line, _) = self.expand_line_expr(rows, &lm.line, run_members)?;
        Some(AuthoredLandmark {
            name: lm.name.clone(),
            line: MessageField::some(line),
            start: lm.name_range.start,
            end: lm.line.range().end,
            ..Default::default()
        })
    }

    fn expand_line_at(
        &mut self,
        rows: &Rows,
        spec: &LineAtSpec,
        guaranteed: bool,
        guaranteed_landmark: String,
        run_members: &BTreeMap<String, Vec<String>>,
    ) -> Option<AuthoredLineAt> {
        let (authored_line, _) = self.expand_line_expr(rows, &spec.line, run_members)?;
        let label = if guaranteed && !guaranteed_landmark.is_empty() {
            format!("landmark({guaranteed_landmark:?})")
        } else {
            authored_line.label.clone()
        };
        // Resolve through local landmarks so the lowering solver can constrain
        // movable lines via `BoundLine`.
        let resolved_expr = self.follow_local_landmarks(&spec.line).cloned();
        if let Some((resolved_line, bound_source)) = resolved_expr
            .as_ref()
            .and_then(|e| self.expand_line_expr(rows, e, run_members))
        {
            if let Some(known_axis) = resolved_line.axis.as_known()
                && known_axis != Axis::AXIS_UNSPECIFIED
                && known_axis != coord_to_proto_axis(spec.coord)
            {
                let got = spec.coord.word();
                let want = if known_axis == Axis::AXIS_VERTICAL {
                    "x"
                } else {
                    "y"
                };
                self.fail(
                    spec.range,
                    format!(
                        "`line_at` on {label} sets `{got}`, but this line is {:?} and takes \
                         `{want}`",
                        known_axis
                    ),
                );
                return None;
            }
            if let Some(src) = bound_source {
                self.bound_lines.push(BoundLine {
                    label: label.clone(),
                    axis: EnumValue::from(coord_to_line_axis(spec.coord)),
                    at_nm: spec.value,
                    source: Some(src),
                    ..Default::default()
                });
            }
        }
        Some(AuthoredLineAt {
            label,
            axis: EnumValue::from(coord_to_proto_axis(spec.coord)),
            at_nm: spec.value,
            line: MessageField::some(authored_line),
            guaranteed,
            guaranteed_landmark,
            start: spec.range.start,
            end: spec.range.end,
            ..Default::default()
        })
    }

    fn follow_local_landmarks<'b>(&'b self, start: &'b LineExpr) -> Option<&'b LineExpr> {
        let mut cur = start;
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        while let LineExpr::Landmark { name, .. } = cur {
            if !seen.insert(name.as_str()) {
                return None;
            }
            let iface = self.variant.interface.as_ref()?;
            cur = &iface.landmarks.iter().find(|l| l.name == *name)?.line;
        }
        Some(cur)
    }

    fn expand_line_expr(
        &mut self,
        rows: &Rows,
        expr: &LineExpr,
        run_members: &BTreeMap<String, Vec<String>>,
    ) -> Option<(AuthoredLine, Option<bound_line::Source>)> {
        match expr {
            LineExpr::Landmark { name, range } => Some((
                AuthoredLine {
                    label: format!("landmark({name:?})"),
                    axis: EnumValue::from(Axis::AXIS_UNSPECIFIED),
                    start: range.start,
                    end: range.end,
                    kind: Some(authored_line::Kind::LocalLandmark(name.clone())),
                    ..Default::default()
                },
                None,
            )),
            LineExpr::Axis { mirror, range } => {
                let (frame_idx, sym) = self.variant.mirror_of(*mirror);
                let frame_id = self.variant.frames[frame_idx];
                let several = self.variant.frames.len() > 1;
                let frame_name = if several {
                    self.frame_name(frame_id)
                } else {
                    String::new()
                };
                let corr_name = if several {
                    format!("{frame_name}.{}", sym.text)
                } else {
                    sym.text.clone()
                };
                let mut sources: Vec<MirrorSource> = Vec::new();
                let axis = match sym.kind {
                    SymmetryKind::MirrorX => {
                        sources.push(MirrorSource {
                            kind: Some(mirror_source::Kind::FrameOrigin(frame_name.clone())),
                            ..Default::default()
                        });
                        if self.paired.contains(&sym.range) {
                            sources.push(MirrorSource {
                                kind: Some(mirror_source::Kind::Correspondence(corr_name)),
                                ..Default::default()
                            });
                        }
                        Axis::AXIS_VERTICAL
                    }
                    SymmetryKind::MirrorY => {
                        let ah = self.axis_height(frame_id, &frame_name, sym);
                        if !ah.correspondence.is_empty() {
                            let cname = if several {
                                ah.correspondence.clone()
                            } else {
                                sym.text.clone()
                            };
                            sources.push(MirrorSource {
                                kind: Some(mirror_source::Kind::Correspondence(cname)),
                                ..Default::default()
                            });
                        }
                        for rail in ah.rails {
                            sources.push(MirrorSource {
                                kind: Some(mirror_source::Kind::RailRow(rail)),
                                ..Default::default()
                            });
                        }
                        for pair in ah.images {
                            sources.push(MirrorSource {
                                kind: Some(mirror_source::Kind::PassiveRows(Box::new(
                                    PassiveRowPair {
                                        upper: pair.upper,
                                        lower: pair.lower,
                                        ..Default::default()
                                    },
                                ))),
                                ..Default::default()
                            });
                        }
                        for cell_row in &ah.cells {
                            if let Some(row) = self.placed.row(cell_row)
                                && let Some(twice_y) = row.subcell_twice_axis_y
                            {
                                let Ok(local_qnm) = i64::try_from(
                                    2 * i128::from(twice_y) - 4 * i128::from(row.offset),
                                ) else {
                                    self.fail(
                                        *range,
                                        format!(
                                            "`axis({})`: subcell axis in row `{cell_row}` \
                                             overflows quarter-nm coordinates",
                                            self.variant.name(*mirror)
                                        ),
                                    );
                                    return None;
                                };
                                sources.push(MirrorSource {
                                    kind: Some(mirror_source::Kind::Placed(Box::new(PlacedLine {
                                        row: row.name.clone(),
                                        frame: row.frame.clone(),
                                        local_quarter_nm: local_qnm,
                                        source_id: format!("{cell_row}.axis_cells"),
                                        ..Default::default()
                                    }))),
                                    ..Default::default()
                                });
                            }
                        }
                        Axis::AXIS_HORIZONTAL
                    }
                    SymmetryKind::HalfTurn => {
                        self.fail(
                            *range,
                            "`axis` requires a `mirror_x` or `mirror_y`, not a `half_turn`",
                        );
                        return None;
                    }
                };
                if sources.is_empty() {
                    self.fail(
                        *range,
                        format!(
                            "`axis({})` has no checked axis source (no paired correspondence, \
                             self-image rail, passive pair, or axis subcell)",
                            self.variant.name(*mirror)
                        ),
                    );
                    return None;
                }
                let mirror_axis = MirrorAxis {
                    name: self.variant.name(*mirror),
                    sources,
                    ..Default::default()
                };
                Some((
                    AuthoredLine {
                        label: format!("axis({})", self.variant.name(*mirror)),
                        axis: EnumValue::from(axis),
                        start: range.start,
                        end: range.end,
                        kind: Some(authored_line::Kind::Mirror(Box::new(mirror_axis.clone()))),
                        ..Default::default()
                    },
                    Some(bound_line::Source::Mirror(Box::new(mirror_axis))),
                ))
            }
            LineExpr::LandmarkOf {
                target,
                name,
                range,
            } => {
                let (src, axis, term) =
                    self.expand_landmark_of_source(rows, target, name, *range)?;
                Some((
                    AuthoredLine {
                        label: src.label.clone(),
                        axis: EnumValue::from(axis),
                        start: range.start,
                        end: range.end,
                        kind: Some(authored_line::Kind::Single(Box::new(src))),
                        ..Default::default()
                    },
                    term.map(|t| bound_line::Source::Single(Box::new(t))),
                ))
            }
            LineExpr::Midline {
                first,
                second,
                range,
            } => {
                let (s1, a1, t1) = self.expand_midline_source(rows, first, run_members)?;
                let Some(second) = second else {
                    return Some((
                        AuthoredLine {
                            label: format!("midline({})", s1.label),
                            axis: EnumValue::from(a1),
                            start: range.start,
                            end: range.end,
                            kind: Some(authored_line::Kind::Single(Box::new(s1))),
                            ..Default::default()
                        },
                        t1.map(|t| bound_line::Source::Single(Box::new(t))),
                    ));
                };
                let (s2, a2, t2) = self.expand_midline_source(rows, second, run_members)?;
                let axis = match (a1, a2) {
                    (Axis::AXIS_UNSPECIFIED, other) | (other, Axis::AXIS_UNSPECIFIED) => other,
                    (a, b) if a == b => a,
                    _ => {
                        self.fail(
                            *range,
                            format!(
                                "`midline({}, {})` combines perpendicular lines ({a1:?} and \
                                 {a2:?})",
                                s1.label, s2.label
                            ),
                        );
                        return None;
                    }
                };
                let bound_src = match (t1, t2) {
                    (Some(ft), Some(st)) => {
                        Some(bound_line::Source::Midpoint(Box::new(LineMidpoint {
                            first: MessageField::some(ft),
                            second: MessageField::some(st),
                            ..Default::default()
                        })))
                    }
                    _ => None,
                };
                Some((
                    AuthoredLine {
                        label: format!("midline({}, {})", s1.label, s2.label),
                        axis: EnumValue::from(axis),
                        start: range.start,
                        end: range.end,
                        kind: Some(authored_line::Kind::Midpoint(Box::new(
                            AuthoredLineMidpoint {
                                first: MessageField::some(s1),
                                second: MessageField::some(s2),
                                ..Default::default()
                            },
                        ))),
                        ..Default::default()
                    },
                    bound_src,
                ))
            }
        }
    }

    fn expand_landmark_of_source(
        &mut self,
        rows: &Rows,
        target: &LandmarkTarget,
        landmark: &str,
        range: Span,
    ) -> Option<(AuthoredLineSource, Axis, Option<LineTerm>)> {
        let (row, inst_name, placed_inst) = match target {
            LandmarkTarget::Instance(inst, _) => {
                let Some((row, pi)) = self.placed.placed_instance(inst) else {
                    if let Some((row_id, sub, _, pi_opt)) = self.intervening_subcell_row(inst) {
                        let row_name = self.variant.name(row_id);
                        let lm_hint = pi_opt
                            .map(|pi| {
                                format!(
                                    " (available landmarks on `{sub}`: {})",
                                    Self::format_placed_landmarks(pi)
                                )
                            })
                            .unwrap_or_default();
                        self.fail(
                            range,
                            format!(
                                "`landmark_of({inst:?}, {landmark:?})` cannot reach through \
                                 private subcell `{sub}` placed in {row_name} to inner instance \
                                 {inst:?}: use `landmark_of({row_name}, \"<landmark>\")`{lm_hint}"
                            ),
                        );
                    } else {
                        self.fail(
                            range,
                            format!(
                                "`landmark_of({inst:?}, {landmark:?})`: instance {inst:?} has no \
                                 checked physical interface as placed"
                            ),
                        );
                    }
                    return None;
                };
                (row, inst.clone(), pi)
            }
            LandmarkTarget::Row(row_id, _) => {
                let Def::Cells(cells) = &self.variant.thing(*row_id).def else {
                    self.fail(
                        range,
                        format!(
                            "`landmark_of({}, {landmark:?})`: not a row of cells",
                            self.variant.name(*row_id),
                        ),
                    );
                    return None;
                };
                let inst_name = if let Some(subcell) = &cells.subcell {
                    subcell.clone()
                } else {
                    let placed = cells.pattern.half(None);
                    match placed.as_slice() {
                        [only] => (*only).to_string(),
                        [] => {
                            self.fail(
                                range,
                                format!(
                                    "`landmark_of({}, {landmark:?})`: row places no instance",
                                    self.variant.name(*row_id),
                                ),
                            );
                            return None;
                        }
                        _ => {
                            self.fail(
                                range,
                                format!(
                                    "`landmark_of({}, {landmark:?})`: row places more than one \
                                     instance ({}); name the instance explicitly",
                                    self.variant.name(*row_id),
                                    placed
                                        .iter()
                                        .map(|s| s.as_str())
                                        .collect::<Vec<_>>()
                                        .join(", "),
                                ),
                            );
                            return None;
                        }
                    }
                };
                let row = self.row(*row_id, range)?;
                let Some(pi) = row
                    .placed_instances
                    .iter()
                    .find(|pi| pi.instance == inst_name)
                else {
                    self.fail(
                        range,
                        format!(
                            "`landmark_of({}, {landmark:?})`: instance {inst_name:?} has no \
                             checked physical interface as placed",
                            self.variant.name(*row_id),
                        ),
                    );
                    return None;
                };
                (row, inst_name, pi)
            }
        };
        if !placed_inst.checked {
            self.fail(
                range,
                format!(
                    "`landmark_of({inst_name:?}, {landmark:?})`: instance {inst_name:?} does not \
                     have a checked physical interface"
                ),
            );
            return None;
        }
        let Some(lm) = placed_inst.landmarks.iter().find(|l| l.name == landmark) else {
            let avail: Vec<String> = placed_inst
                .landmarks
                .iter()
                .map(|l| format!("{:?}", l.name))
                .collect();
            let avail_msg = if avail.is_empty() {
                "none".to_string()
            } else {
                avail.join(", ")
            };
            self.fail(
                range,
                format!(
                    "`landmark_of({inst_name:?}, {landmark:?})`: unknown landmark {landmark:?} on \
                     instance {inst_name:?} (available landmarks: {avail_msg})"
                ),
            );
            return None;
        };
        let axis = lm.axis.as_known().unwrap_or(Axis::AXIS_UNSPECIFIED);
        let term = placed_line_term(
            rows,
            row,
            axis,
            lm.coordinate_quarter_nm,
            format!("{inst_name}.{landmark}"),
        );
        let label = format!("landmark_of({inst_name:?}, {landmark:?})");
        Some((
            AuthoredLineSource {
                label,
                kind: Some(authored_line_source::Kind::ChildLandmark(Box::new(
                    AuthoredChildLandmark {
                        row: row.name.clone(),
                        instance: inst_name,
                        landmark: landmark.to_string(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
            axis,
            Some(term),
        ))
    }

    fn expand_midline_source(
        &mut self,
        rows: &Rows,
        src: &MidlineSource,
        run_members: &BTreeMap<String, Vec<String>>,
    ) -> Option<(AuthoredLineSource, Axis, Option<LineTerm>)> {
        match src {
            MidlineSource::Conductor(id, range) => {
                let who = self.variant.name(*id);
                match &self.variant.thing(*id).def {
                    Def::Wire(_) => {
                        let Some(made) = self.wires_made.get(id) else {
                            self.fail(*range, format!("`midline({who})`: wire has no routed run"));
                            return None;
                        };
                        let segs: Vec<String> =
                            made.pieces.iter().map(|(p, ..)| p.clone()).collect();
                        if segs.is_empty() {
                            self.fail(
                                *range,
                                format!("`midline({who})`: wire produced no segments"),
                            );
                            return None;
                        }
                        let term = LineTerm {
                            kind: Some(line_term::Kind::Segment(canonical_run_segment(
                                run_members,
                                &segs[0],
                            ))),
                            ..Default::default()
                        };
                        Some((
                            AuthoredLineSource {
                                label: who,
                                kind: Some(authored_line_source::Kind::Segments(Box::new(
                                    AuthoredSegments {
                                        segments: segs,
                                        expand_whole_run: true,
                                        straight_orientation: EnumValue::from(
                                            Axis::AXIS_HORIZONTAL,
                                        ),
                                        ..Default::default()
                                    },
                                ))),
                                ..Default::default()
                            },
                            Axis::AXIS_HORIZONTAL,
                            Some(term),
                        ))
                    }
                    Def::Column(_) => {
                        let Some(col) = self.columns_made.get(id) else {
                            self.fail(
                                *range,
                                format!("`midline({who})`: column has no routed run"),
                            );
                            return None;
                        };
                        let segs: Vec<String> = col.pieces.iter().map(|(p, _)| p.clone()).collect();
                        if segs.is_empty() {
                            self.fail(
                                *range,
                                format!("`midline({who})`: column produced no segments"),
                            );
                            return None;
                        }
                        let term = LineTerm {
                            kind: Some(line_term::Kind::Segment(canonical_run_segment(
                                run_members,
                                &segs[0],
                            ))),
                            ..Default::default()
                        };
                        Some((
                            AuthoredLineSource {
                                label: who,
                                kind: Some(authored_line_source::Kind::Segments(Box::new(
                                    AuthoredSegments {
                                        segments: segs,
                                        expand_whole_run: true,
                                        straight_orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                                        ..Default::default()
                                    },
                                ))),
                                ..Default::default()
                            },
                            Axis::AXIS_VERTICAL,
                            Some(term),
                        ))
                    }
                    Def::Rail(_) => {
                        let Some(rail) = self.rails_made.get(id) else {
                            self.fail(*range, format!("`midline({who})`: rail is not placed"));
                            return None;
                        };
                        let row_name = rail.row_name.clone();
                        let term = LineTerm {
                            kind: Some(line_term::Kind::RailRow(row_name.clone())),
                            ..Default::default()
                        };
                        Some((
                            AuthoredLineSource {
                                label: who,
                                kind: Some(authored_line_source::Kind::RailRow(row_name)),
                                ..Default::default()
                            },
                            Axis::AXIS_HORIZONTAL,
                            Some(term),
                        ))
                    }
                    Def::Strap(_) => {
                        let Some(expanded) = self.labelled_straps.get(id) else {
                            self.fail(*range, format!("`midline({who})`: strap has no geometry"));
                            return None;
                        };
                        match expanded {
                            StrapExpanded::Beside { made, .. } => {
                                let segs: Vec<String> =
                                    made.pieces.iter().map(|(p, ..)| p.clone()).collect();
                                if segs.is_empty() {
                                    self.fail(
                                        *range,
                                        format!("`midline({who})`: strap has no segments"),
                                    );
                                    return None;
                                }
                                let term = LineTerm {
                                    kind: Some(line_term::Kind::Segment(canonical_run_segment(
                                        run_members,
                                        &segs[0],
                                    ))),
                                    ..Default::default()
                                };
                                Some((
                                    AuthoredLineSource {
                                        label: who,
                                        kind: Some(authored_line_source::Kind::Segments(Box::new(
                                            AuthoredSegments {
                                                segments: segs,
                                                expand_whole_run: true,
                                                straight_orientation: EnumValue::from(
                                                    Axis::AXIS_HORIZONTAL,
                                                ),
                                                ..Default::default()
                                            },
                                        ))),
                                        ..Default::default()
                                    },
                                    Axis::AXIS_HORIZONTAL,
                                    Some(term),
                                ))
                            }
                            StrapExpanded::Rows { links, .. } if !links.is_empty() => {
                                let chains = rows_strap_chains(links, run_members);
                                if chains.len() == 1 && !chains[0].1.is_empty() {
                                    let segs: Vec<String> =
                                        chains[0].1.iter().map(|s| (*s).to_string()).collect();
                                    let term = LineTerm {
                                        kind: Some(line_term::Kind::Segment(
                                            canonical_run_segment(run_members, &segs[0]),
                                        )),
                                        ..Default::default()
                                    };
                                    Some((
                                        AuthoredLineSource {
                                            label: who,
                                            kind: Some(authored_line_source::Kind::Segments(
                                                Box::new(AuthoredSegments {
                                                    segments: segs,
                                                    expand_whole_run: false,
                                                    straight_orientation: EnumValue::from(
                                                        Axis::AXIS_VERTICAL,
                                                    ),
                                                    ..Default::default()
                                                }),
                                            )),
                                            ..Default::default()
                                        },
                                        Axis::AXIS_VERTICAL,
                                        Some(term),
                                    ))
                                } else {
                                    self.fail(
                                        *range,
                                        format!(
                                            "`midline({who})` requires a single straight \
                                             conductor, not a multi-column strap"
                                        ),
                                    );
                                    None
                                }
                            }
                            StrapExpanded::Diode { pieces } if pieces.len() == 1 => {
                                let axis = self.single_segment_axis(pieces);
                                if axis == Axis::AXIS_UNSPECIFIED {
                                    self.fail(
                                        *range,
                                        format!(
                                            "`midline({who})` requires a straight conductor with \
                                             a known orientation"
                                        ),
                                    );
                                    return None;
                                }
                                let seg = pieces[0].clone();
                                let term = LineTerm {
                                    kind: Some(line_term::Kind::Segment(canonical_run_segment(
                                        run_members,
                                        &seg,
                                    ))),
                                    ..Default::default()
                                };
                                Some((
                                    AuthoredLineSource {
                                        label: who,
                                        kind: Some(authored_line_source::Kind::Segments(Box::new(
                                            AuthoredSegments {
                                                segments: vec![seg],
                                                expand_whole_run: false,
                                                straight_orientation: EnumValue::from(axis),
                                                ..Default::default()
                                            },
                                        ))),
                                        ..Default::default()
                                    },
                                    axis,
                                    Some(term),
                                ))
                            }
                            _ => {
                                self.fail(
                                    *range,
                                    format!(
                                        "`midline({who})` requires a single straight conductor, \
                                         not a bent, branched, or multi-link strap"
                                    ),
                                );
                                None
                            }
                        }
                    }
                    _ => {
                        self.fail(
                            *range,
                            format!("`midline({who})` requires a straight conductor"),
                        );
                        None
                    }
                }
            }
            MidlineSource::Site { pin, range } => {
                let Some(row) = self.placed.row_of_instance(&pin.device) else {
                    if let Some((row_id, sub, _, pi_opt)) =
                        self.intervening_subcell_row(&pin.device)
                    {
                        let row_name = self.variant.name(row_id);
                        let lm_hint = pi_opt
                            .map(|pi| {
                                format!(
                                    " (available landmarks on `{sub}`: {})",
                                    Self::format_placed_landmarks(pi)
                                )
                            })
                            .unwrap_or_default();
                        self.fail(
                            *range,
                            format!(
                                "`midline({})` cannot reach through private subcell `{sub}` \
                                 placed in {row_name} to inner instance {:?}: use \
                                 `contact_set({row_name}, ...)` or `landmark_of({row_name}, \
                                 ...)`{lm_hint}",
                                pin.code(),
                                pin.device
                            ),
                        );
                    } else {
                        self.fail(
                            *range,
                            format!(
                                "`midline({})`: instance {:?} is not placed in any row",
                                pin.code(),
                                pin.device
                            ),
                        );
                    }
                    return None;
                };
                let contact = match self.placed.select_child_site(
                    row,
                    &pin.device,
                    &pin.terminal,
                    pin.site.as_ref().map(|s| s.value.as_str()),
                    "midline",
                ) {
                    Ok(c) => c,
                    Err(msg) => {
                        self.fail(*range, msg);
                        return None;
                    }
                };
                self.midline_from_contact(rows, row, contact, pin.code(), *range)
            }
            MidlineSource::ContactSet(set) => {
                let contacts = self.contact_set(set, "midline")?;
                if contacts.len() != 1 {
                    self.fail(
                        set.range,
                        format!(
                            "`midline(contact_set(...))` matched {} contacts; expected exactly \
                             one directed site",
                            contacts.len()
                        ),
                    );
                    return None;
                }
                let row = self.row(set.of.band, set.range)?;
                let label = format!(
                    "contact_set({}, {:?})",
                    self.variant.name(set.of.band),
                    set.net
                );
                self.midline_from_contact(rows, row, contacts[0], label, set.range)
            }
        }
    }

    fn midline_from_contact(
        &mut self,
        rows: &Rows,
        row: &Row,
        contact: &Contact,
        label: String,
        range: Span,
    ) -> Option<(AuthoredLineSource, Axis, Option<LineTerm>)> {
        let axis = physical_interface::placed_site_effective_orientation(
            contact
                .site_orientation
                .as_known()
                .unwrap_or(Axis::AXIS_UNSPECIFIED),
            contact.site_designated_rect.is_set(),
            contact
                .site_designated_orientation
                .as_known()
                .unwrap_or(Axis::AXIS_UNSPECIFIED),
        );
        let Some(coord_qnm_i128) = physical_interface::placed_site_midline_quarter_nm(
            axis,
            contact.site_designated_rect.as_option(),
            contact.site_region.as_option(),
        ) else {
            self.fail(
                range,
                format!(
                    "`midline({label})` cannot derive a midline from an undirected or bent site: \
                     publish a named child landmark and reference it with `landmark_of(...)`"
                ),
            );
            return None;
        };
        let coord_qnm = i64::try_from(coord_qnm_i128).ok()?;
        let term = placed_line_term(rows, row, axis, coord_qnm, format!("site:{}", contact.name));
        Some((
            AuthoredLineSource {
                label,
                kind: Some(authored_line_source::Kind::ChildSite(Box::new(
                    AuthoredChildSite {
                        contact: contact.name.clone(),
                        row: row.name.clone(),
                        instance: contact.device.clone(),
                        child_port: contact.terminal.clone(),
                        child_site_key: contact.site_key.clone(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
            axis,
            Some(term),
        ))
    }

    /// Orientation of a single-piece strap (`AXIS_HORIZONTAL` or `AXIS_VERTICAL`),
    /// or `AXIS_UNSPECIFIED` when empty, multi-piece, or without a known direction.
    fn single_segment_axis(&self, pieces: &[String]) -> Axis {
        let [only] = pieces else {
            return Axis::AXIS_UNSPECIFIED;
        };
        let Some(seg) = self.graph.segments.iter().find(|s| s.name == *only) else {
            return Axis::AXIS_UNSPECIFIED;
        };
        match seg.direction.as_known() {
            Some(segment::Direction::LEFT | segment::Direction::RIGHT) => Axis::AXIS_HORIZONTAL,
            Some(segment::Direction::UP | segment::Direction::DOWN) => Axis::AXIS_VERTICAL,
            _ => Axis::AXIS_UNSPECIFIED,
        }
    }
}

fn canonical_run_segment(run_members: &BTreeMap<String, Vec<String>>, seg: &str) -> String {
    run_members
        .get(seg)
        .and_then(|members| members.iter().min())
        .cloned()
        .unwrap_or_else(|| seg.to_string())
}

fn placed_line_term(
    rows: &Rows,
    row: &Row,
    axis: Axis,
    coord_quarter_nm: i64,
    source_id: String,
) -> LineTerm {
    let frame_offset = if rows.frames.is_empty() {
        0
    } else {
        rows.frames
            .iter()
            .find(|f| f.name == row.frame)
            .map_or(0, |f| f.offset)
    };
    let anchor_offset = match axis {
        Axis::AXIS_HORIZONTAL => row.offset,
        Axis::AXIS_VERTICAL => frame_offset,
        Axis::AXIS_UNSPECIFIED => 0,
    };
    let local_quarter_nm = coord_quarter_nm - 4 * anchor_offset;
    LineTerm {
        kind: Some(line_term::Kind::Placed(Box::new(PlacedLine {
            row: row.name.clone(),
            frame: row.frame.clone(),
            local_quarter_nm,
            source_id,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn expand_authored_connect(req: &ConnectDecl) -> AuthoredConnect {
    let kind = match &req.kind {
        ConnectKind::AllOf(keys) => authored_connect::Kind::AllOf(Box::new(AuthoredSiteKeys {
            keys: keys.clone(),
            ..Default::default()
        })),
        ConnectKind::AnyOf(keys) => authored_connect::Kind::AnyOf(Box::new(AuthoredSiteKeys {
            keys: keys.clone(),
            ..Default::default()
        })),
        ConnectKind::AllSites => authored_connect::Kind::AllSites(true),
    };
    AuthoredConnect {
        port: req.port.clone(),
        kind: Some(kind),
        start: req.range.start,
        end: req.range.end,
        ..Default::default()
    }
}

/// Groups a vertical row-to-row strap's upward `(piece, low_contact, high_contact)`
/// links into maximal continuous straight-run chains ordered bottom-to-top.
///
/// Each returned chain is `(contacts, pieces)` where `contacts.len() == pieces.len() + 1`
/// and `pieces[i]` runs upward from `contacts[i]` to `contacts[i + 1]` within one
/// lowered straight run.
fn rows_strap_chains<'b>(
    links: &'b [(String, String, String)],
    run_members: &BTreeMap<String, Vec<String>>,
) -> Vec<(Vec<&'b str>, Vec<&'b str>)> {
    let same_run = |p1: &str, p2: &str| {
        run_members
            .get(p1)
            .is_some_and(|members| members.iter().any(|m| m == p2))
    };
    let n = links.len();
    let mut next_of: Vec<Option<usize>> = vec![None; n];
    let mut prev_count: Vec<usize> = vec![0; n];
    for (i, (p1, _, high1)) in links.iter().enumerate() {
        let succs: Vec<usize> = links
            .iter()
            .enumerate()
            .filter(|&(j, (p2, low2, _))| j != i && low2 == high1 && same_run(p1, p2))
            .map(|(j, _)| j)
            .collect();
        if let [j] = succs.as_slice() {
            next_of[i] = Some(*j);
            prev_count[*j] += 1;
        }
    }
    // Break any fan-in link so chains remain strictly linear.
    for slot in &mut next_of {
        if let Some(j) = *slot
            && prev_count[j] > 1
        {
            *slot = None;
        }
    }
    let mut has_prev = vec![false; n];
    for j in next_of.iter().flatten() {
        has_prev[*j] = true;
    }
    let mut visited = vec![false; n];
    let mut chains = Vec::new();
    for start in 0..n {
        if has_prev[start] || visited[start] {
            continue;
        }
        let mut contacts = vec![links[start].1.as_str()];
        let mut pieces = Vec::new();
        let mut cur = Some(start);
        while let Some(idx) = cur {
            if visited[idx] {
                break;
            }
            visited[idx] = true;
            pieces.push(links[idx].0.as_str());
            contacts.push(links[idx].2.as_str());
            cur = next_of[idx];
        }
        chains.push((contacts, pieces));
    }
    for idx in 0..n {
        if !visited[idx] {
            chains.push((
                vec![links[idx].1.as_str(), links[idx].2.as_str()],
                vec![links[idx].0.as_str()],
            ));
        }
    }
    chains
}

impl Expander<'_> {
    /// Verifies shield grounding over the actual expanded routing graph so
    /// position-dependent `inner`/`outer` part selectors, pin/site filters,
    /// independent vertical strap arms, and partial `between_joins` exports
    /// cannot falsely ground an unconnected shield conductor.
    pub(super) fn check_shield_grounding(&mut self, facts: &Facts, passed: &[PassedPin]) {
        #[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
        enum GroundNode {
            GraphNode(String),
            Contact(String),
        }

        let shields: Vec<(String, String, Span)> = self
            .variant
            .statements
            .iter()
            .filter_map(|st| match &st.kind {
                StatementKind::Shield { net, by } => Some((net.clone(), by.clone(), st.range)),
                _ => None,
            })
            .collect();
        if shields.is_empty() {
            return;
        }

        let mut base_edges: BTreeMap<GroundNode, BTreeSet<GroundNode>> = BTreeMap::new();
        let add_edge = |edges: &mut BTreeMap<GroundNode, BTreeSet<GroundNode>>,
                        a: GroundNode,
                        b: GroundNode| {
            edges.entry(a.clone()).or_default().insert(b.clone());
            edges.entry(b).or_default().insert(a);
        };
        let mut seg_endpoints: BTreeMap<&str, (&str, &str)> = BTreeMap::new();
        for seg in &self.graph.segments {
            seg_endpoints.insert(seg.name.as_str(), (seg.start.as_str(), seg.end.as_str()));
            add_edge(
                &mut base_edges,
                GroundNode::GraphNode(seg.start.clone()),
                GroundNode::GraphNode(seg.end.clone()),
            );
        }
        let mut graph_nodes: BTreeSet<&str> = BTreeSet::new();
        for n in &self.graph.nodes {
            match &n.kind {
                Some(node::Kind::Pin(p)) => {
                    graph_nodes.insert(p.name.as_str());
                    if !p.source.is_empty() {
                        add_edge(
                            &mut base_edges,
                            GroundNode::GraphNode(p.name.clone()),
                            GroundNode::Contact(p.source.clone()),
                        );
                    }
                }
                Some(node::Kind::Via(v)) => {
                    graph_nodes.insert(v.name.as_str());
                    if let Some(at) = v.at.as_deref().filter(|s| !s.is_empty()) {
                        add_edge(
                            &mut base_edges,
                            GroundNode::GraphNode(v.name.clone()),
                            GroundNode::GraphNode(at.to_string()),
                        );
                    }
                    if let Some(on) = v.on.as_option() {
                        if !on.first.is_empty() {
                            add_edge(
                                &mut base_edges,
                                GroundNode::GraphNode(v.name.clone()),
                                GroundNode::GraphNode(on.first.clone()),
                            );
                        }
                        if !on.second.is_empty() {
                            add_edge(
                                &mut base_edges,
                                GroundNode::GraphNode(v.name.clone()),
                                GroundNode::GraphNode(on.second.clone()),
                            );
                        }
                    }
                }
                Some(node::Kind::Junction(j)) => {
                    graph_nodes.insert(j.name.as_str());
                }
                Some(node::Kind::Boundary(b)) => {
                    graph_nodes.insert(b.name.as_str());
                }
                None => {}
            }
        }
        for opp in &self.opposing {
            let upper = GroundNode::Contact(opp.upper.pin.clone());
            let lower = GroundNode::Contact(opp.lower.pin.clone());
            add_edge(&mut base_edges, upper.clone(), lower);
            if let Some((left, right)) = &opp.track {
                add_edge(
                    &mut base_edges,
                    upper.clone(),
                    GroundNode::GraphNode(left.clone()),
                );
                add_edge(&mut base_edges, upper, GroundNode::GraphNode(right.clone()));
            }
        }
        for step in &self.stepped {
            let pin = GroundNode::Contact(step.pin.clone());
            add_edge(
                &mut base_edges,
                pin.clone(),
                GroundNode::GraphNode(step.track.0.clone()),
            );
            add_edge(
                &mut base_edges,
                pin,
                GroundNode::GraphNode(step.track.1.clone()),
            );
        }

        let v = self.variant;
        let mut failures: Vec<(Span, String)> = Vec::new();
        for (net, by, range) in shields {
            let guards = stick_frontend::shield_guards(v, facts, &net, &by);
            if guards.is_empty() {
                continue;
            }
            let mut roots: BTreeSet<GroundNode> = BTreeSet::new();
            let insert_target = |roots: &mut BTreeSet<GroundNode>, target: &str| {
                if let Some(&(start, end)) = seg_endpoints.get(target) {
                    roots.insert(GroundNode::GraphNode(start.to_string()));
                    roots.insert(GroundNode::GraphNode(end.to_string()));
                } else if graph_nodes.contains(target) {
                    roots.insert(GroundNode::GraphNode(target.to_string()));
                }
            };

            for (index, thing) in v.things.iter().enumerate() {
                let id = Id(index as u32);
                if let Def::Rail(rail) = &thing.def
                    && rail.net == by
                {
                    if let Some(rail_made) = self.rails_made.get(&id) {
                        roots.insert(GroundNode::Contact(rail_made.source_contact.clone()));
                        for pin in &rail_made.pins {
                            roots.insert(GroundNode::GraphNode(pin.clone()));
                        }
                        for end in rail_made.ends.values() {
                            roots.insert(GroundNode::GraphNode(end.clone()));
                        }
                    } else if let Some(rc) = self
                        .placed
                        .row(&self.label(self.lines.band(id)))
                        .and_then(|r| r.rail.as_option())
                    {
                        roots.insert(GroundNode::Contact(rc.name.clone()));
                    }
                }
            }

            for export in self.graph.exports.iter().filter(|e| e.net == by) {
                insert_target(&mut roots, &export.segment);
                for part in &export.parts {
                    insert_target(&mut roots, part);
                }
            }

            for pin in passed.iter().filter(|p| p.port == by) {
                for contact in &pin.contacts {
                    roots.insert(GroundNode::Contact(contact.clone()));
                }
            }
            if let Some(authored) = self.authored_interface.as_ref() {
                for port in authored.ports.iter().filter(|p| p.name == by) {
                    for site in &port.sites {
                        for leaf in &site.leaves {
                            match &leaf.kind {
                                Some(authored_access_leaf::Kind::ChildSite(cs)) => {
                                    roots.insert(GroundNode::Contact(cs.contact.clone()));
                                }
                                Some(authored_access_leaf::Kind::Rail(r)) => {
                                    if let Some(rc) =
                                        self.placed.row(&r.row).and_then(|row| row.rail.as_option())
                                    {
                                        roots.insert(GroundNode::Contact(rc.name.clone()));
                                    }
                                    for seg in &r.extra_segments {
                                        insert_target(&mut roots, seg);
                                    }
                                }
                                Some(authored_access_leaf::Kind::Segments(s)) => {
                                    for seg in &s.segments {
                                        insert_target(&mut roots, seg);
                                    }
                                }
                                Some(authored_access_leaf::Kind::PinNode(node)) => {
                                    insert_target(&mut roots, node);
                                }
                                None => {}
                            }
                        }
                    }
                }
            }

            let mut reached = roots.clone();
            let mut stack: Vec<GroundNode> = roots.into_iter().collect();
            while let Some(node) = stack.pop() {
                for next in base_edges.get(&node).into_iter().flatten() {
                    if reached.insert(next.clone()) {
                        stack.push(next.clone());
                    }
                }
            }

            let thing_grounded = |id: Id| -> bool {
                match &v.thing(id).def {
                    Def::Rail(_) => true,
                    Def::Column(_) => {
                        self.columns_made.get(&id).is_some_and(|col| {
                            col.chain
                                .iter()
                                .any(|(n, _)| reached.contains(&GroundNode::GraphNode(n.clone())))
                        }) || self.stations.iter().any(|((col, _), s)| {
                            *col == id && reached.contains(&GroundNode::GraphNode(s.name.clone()))
                        })
                    }
                    Def::Wire(_) => self.wires_made.get(&id).is_some_and(|made| {
                        made.stops
                            .iter()
                            .chain(&made.metal)
                            .any(|n| reached.contains(&GroundNode::GraphNode(n.clone())))
                    }),
                    _ => false,
                }
            };

            let mut reported: BTreeSet<(Id, &'static str)> = BTreeSet::new();
            for guard in guards {
                if !thing_grounded(guard.thing) && reported.insert((guard.column, guard.side)) {
                    failures.push((
                        range,
                        format!(
                            "{by:?} doesn't shield {}: {} at its {} at {} joins no rail of \
                             {by:?} and isn't its pin",
                            v.name(guard.column),
                            guard.what,
                            guard.side,
                            guard.line
                        ),
                    ));
                }
            }
        }
        for (range, msg) in failures {
            self.fail(range, msg);
        }
    }
}
