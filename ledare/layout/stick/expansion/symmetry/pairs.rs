// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a symmetry statement pairs on the placed rows ([`Paired`]): its
//! points' nodes, its rows' heads, its rows of cells' pins, and the joins that
//! constructions make.

use std::collections::{BTreeMap, BTreeSet};

use cell_rust_proto::ledare::Rect;
use placed_rust_proto::ledare::rows::Contact;
use stick_frontend::Span;
use stick_frontend::variant::{
    Def, Edge, Half, Id, Line, Place, Point, Set, Symmetry, SymmetryKind,
};

use super::cell_pins::{CellPinCandidate, match_cell_pins};
use super::images::{Mirror, image_window, images};
use super::sites::SymmetrySiteTable;
use super::{Expander, Landed, Mapped};
use crate::contacts::window;

/// What a statement pairs on the placed rows ([`Expander::pairs`]).
pub(super) struct Paired {
    /// The nodes that it pairs, each pair once, in the order of its points.
    pub(super) pairs: Vec<(String, String)>,
    /// The rows' heads that it pairs, by their pins, each pair once: the
    /// gate straps of two sets of gate straps that it pairs, on a row's own
    /// line or on a track, each with the image set's at its mirror place as
    /// placed, whatever joins take them (graph.proto's `HeadPairs`).
    pub(super) heads: Vec<(String, String)>,
    /// The rows of cells' pins that it pairs, by their contact names, each
    /// distinct pair once: of two sets of rows of cells that it pairs, each
    /// pin with the image set's at its mirror place on its layer as placed,
    /// whether joined through a via, on its own metal, or passed through
    /// (expansion.proto's `CellPinPairs`).
    pub(super) cell_pins: Vec<(String, String)>,
    /// Of each contact that it maps to one at its mirror place, where either
    /// is one of a pair's joins, which each is and its node (opposing.rs).
    pub(super) links: Vec<(Mapped, Mapped)>,
    /// The first two sets that the front end pairs whose contacts pair
    /// none as placed, if any, which says why a statement that pairs no
    /// node pairs none.
    pub(super) missed: Option<Missed>,
}

/// Two sets that the front end pairs whose contacts pair none as placed:
/// the first set's first contact that makes a node, the window at its
/// mirror place, the image set's net and its contacts.
pub(super) struct Missed {
    pub(super) contact: Landed,
    pub(super) image: Rect,
    pub(super) net: String,
    pub(super) others: Vec<Landed>,
}

impl<'a> Expander<'a> {
    /// The node of `point`, of one node: its column's station there, its
    /// column's top or bottom boundary node for an explicit, distinct pair of
    /// `mirror_y(columns = ...)`, or what its join made.
    fn node_at(&self, s: &Symmetry, point: &Point) -> Option<String> {
        match (&point.line, &point.place) {
            (Line::Line(line), Place::Column(column)) => {
                let name = &self.stations.get(&(*column, *line))?.name;
                self.made.contains(name).then(|| name.clone())
            }
            (Line::Edge(edge @ (Edge::Top | Edge::Bottom)), Place::Column(column))
                if s.kind == SymmetryKind::MirrorY
                    && s.column(*column).is_some_and(|other| other != *column) =>
            {
                let name = format!("{}.{}", self.label(*column), edge);
                self.has_node(&name).then_some(name)
            }
            (Line::Edge(_), _) | (_, Place::Edge(_)) => None,
            _ => self.points.get(point)?.nodes.first()?.node.clone(),
        }
    }

    /// The nodes that `s` pairs, each pair once, in the order of its
    /// points, two sets' contacts by where they stand: mirrored about
    /// `centre`, a written `about`'s x four times over, or else its frame's
    /// axis, under `mirror_x` and `half_turn`. A row of cells' pin, or a
    /// row of capacitor units' terminal, of such a set that has no image
    /// there is listed under `name`, the statement's correspondence's
    /// (`Expanded.unpaired`), as the front end, which pairs the sets, can't
    /// see it ([`Paired`]).
    pub(super) fn pairs(
        &mut self,
        s: &Symmetry,
        centre: Option<i64>,
        name: &str,
        site_table: &SymmetrySiteTable<'a>,
    ) -> Paired {
        let mut pairs: Vec<(String, String)> = Vec::new();
        let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
        let mut push = |a: String, b: String| {
            let key = if a <= b {
                (a.clone(), b.clone())
            } else {
                (b.clone(), a.clone())
            };
            if seen.insert(key) {
                pairs.push((a, b));
            }
        };
        let mut heads: Vec<(String, String)> = Vec::new();
        let mut heads_seen: BTreeSet<(String, String)> = BTreeSet::new();
        let mut cell_pins: Vec<(String, String)> = Vec::new();
        let mut cell_pins_seen: BTreeSet<(String, String)> = BTreeSet::new();
        let mut push_cell_pin = |first: &str, second: &str| {
            if first.is_empty() || second.is_empty() || first == second {
                return;
            }
            let key = if first <= second {
                (first.to_string(), second.to_string())
            } else {
                (second.to_string(), first.to_string())
            };
            if cell_pins_seen.insert(key) {
                cell_pins.push((first.to_string(), second.to_string()));
            }
        };
        // Each pin without an image, its net, what takes it, and an optional
        // reason (for stacked pins whose vertical centre is unknown at expansion).
        let mut unpaired: Vec<(String, String, Span, &'static str)> = Vec::new();
        let mut missed: Option<Missed> = None;
        let mut links: Vec<(Mapped, Mapped)> = Vec::new();
        // Reconcile whole-row and track-level cell-pin matches across the entire
        // statement before emitting `cell_pin_pairs`, routing `pairs`, and
        // `Expanded.unpaired`:
        // 1. When a cell-set pair has filtered track joins and no unfiltered
        //    join, the unrouted whole-row entry must not pull in unreferenced
        //    default sites (only unrouted explicitly authored exports
        //    participate).
        // 2. Across all entries of `s`, every cell pin may hold at most one
        //    symmetry partner and cannot be simultaneously paired and unpaired.
        let is_cell_band = |band: Id| matches!(self.variant.thing(band).def, Def::Cells(_));
        type CellSetKey = (Id, Option<Half>, String);
        let cell_set_key = |set: &Set| -> CellSetKey {
            (self.lines.band(set.of.band), set.of.half, set.net.clone())
        };
        let canonical_set_pair = |a: &CellSetKey, b: &CellSetKey| -> (CellSetKey, CellSetKey) {
            if a <= b {
                (a.clone(), b.clone())
            } else {
                (b.clone(), a.clone())
            }
        };
        #[derive(Default)]
        struct CellSetPairUsage {
            has_filtered_routed: bool,
            has_unfiltered_routed: bool,
        }
        let mut set_pair_usage: BTreeMap<(CellSetKey, CellSetKey), CellSetPairUsage> =
            BTreeMap::new();
        let mut routed_contacts_by_set: BTreeMap<CellSetKey, BTreeSet<String>> = BTreeMap::new();
        for (a, b) in &s.judged.images {
            let (Place::Set(set), Place::Set(other)) = (&a.place, &b.place) else {
                continue;
            };
            let band_a = self.lines.band(set.of.band);
            let band_b = self.lines.band(other.of.band);
            if !is_cell_band(band_a) || !is_cell_band(band_b) {
                continue;
            }
            let key_a = cell_set_key(set);
            let key_b = cell_set_key(other);
            let usage = set_pair_usage
                .entry(canonical_set_pair(&key_a, &key_b))
                .or_default();
            for (pt, set_key) in [(a, &key_a), (b, &key_b)] {
                if let Some(made) = self.points.get(pt) {
                    if made.filtered {
                        usage.has_filtered_routed = true;
                    } else {
                        usage.has_unfiltered_routed = true;
                    }
                    let routed = routed_contacts_by_set.entry(set_key.clone()).or_default();
                    for node in &made.nodes {
                        if !node.contact.is_empty() {
                            routed.insert(node.contact.clone());
                        }
                    }
                }
            }
        }
        struct EntryCellMatch {
            paired: Vec<(String, String)>,
            unpaired: Vec<(String, String, Span, &'static str)>,
            net_a: String,
            net_b: String,
            range_a: Span,
            range_b: Span,
        }
        let mut entry_matches: Vec<Option<EntryCellMatch>> =
            Vec::with_capacity(s.judged.images.len());
        let mut extra_export_matches: Vec<EntryCellMatch> = Vec::new();
        for (a, b) in &s.judged.images {
            let (Place::Set(set), Place::Set(other)) = (&a.place, &b.place) else {
                entry_matches.push(None);
                continue;
            };
            let band_a = self.lines.band(set.of.band);
            let band_b = self.lines.band(other.of.band);
            if !is_cell_band(band_a) || !is_cell_band(band_b) {
                entry_matches.push(None);
                continue;
            }
            let mirror = Mirror {
                kind: s.kind,
                centre: if s.kind.swaps_x() {
                    centre.or_else(|| self.axis(set).map(|axis| 4 * axis))
                } else {
                    None
                },
                level: s.kind == SymmetryKind::MirrorX,
            };
            let centre_y = self.written_centre_y(s, band_a, band_b);
            let is_row_line =
                a.line == Line::Line(set.of.band) && b.line == Line::Line(other.of.band);
            let point_a = self.points.get(a);
            let point_b = self.points.get(b);
            let key_a = cell_set_key(set);
            let key_b = cell_set_key(other);
            let usage = &set_pair_usage[&canonical_set_pair(&key_a, &key_b)];
            let match_unrouted_exports = || -> Option<EntryCellMatch> {
                let exp_a =
                    site_table.exported_contacts(self.variant, band_a, &set.net, set.of.half);
                let exp_b =
                    site_table.exported_contacts(self.variant, band_b, &other.net, other.of.half);
                let routed_a = routed_contacts_by_set.get(&key_a);
                let routed_b = routed_contacts_by_set.get(&key_b);
                let unrouted_a: Vec<&Contact> = exp_a
                    .into_iter()
                    .filter(|c| !routed_a.is_some_and(|r| r.contains(&c.name)))
                    .collect();
                let unrouted_b: Vec<&Contact> = exp_b
                    .into_iter()
                    .filter(|c| !routed_b.is_some_and(|r| r.contains(&c.name)))
                    .collect();
                if unrouted_a.is_empty() && unrouted_b.is_empty() {
                    return None;
                }
                let a_cands = site_table.candidates_for(&unrouted_a);
                let b_cands = site_table.candidates_for(&unrouted_b);
                let found = match_cell_pins(&a_cands, &b_cands, mirror, centre_y, s.kind);
                let paired_a: BTreeSet<&str> = found.paired.iter().map(|(p, _)| *p).collect();
                let paired_b: BTreeSet<&str> = found.paired.iter().map(|(_, q)| *q).collect();
                let mut seen_unpaired_a: BTreeSet<&str> = BTreeSet::new();
                let mut seen_unpaired_b: BTreeSet<&str> = BTreeSet::new();
                let mut entry_unpaired = Vec::new();
                for (p, reason) in found.unpaired_a {
                    seen_unpaired_a.insert(p);
                    let contact = unrouted_a.iter().find(|c| c.name == p).copied();
                    let range = site_table
                        .export_span(band_a, &set.net, contact)
                        .unwrap_or(s.range);
                    entry_unpaired.push((p.to_string(), set.net.clone(), range, reason));
                }
                for (q, reason) in found.unpaired_b {
                    seen_unpaired_b.insert(q);
                    let contact = unrouted_b.iter().find(|c| c.name == q).copied();
                    let range = site_table
                        .export_span(band_b, &other.net, contact)
                        .unwrap_or(s.range);
                    entry_unpaired.push((q.to_string(), other.net.clone(), range, reason));
                }
                for c in &unrouted_a {
                    if !c.name.is_empty()
                        && !paired_a.contains(c.name.as_str())
                        && !seen_unpaired_a.contains(c.name.as_str())
                    {
                        let range = site_table
                            .export_span(band_a, &set.net, Some(c))
                            .unwrap_or(s.range);
                        entry_unpaired.push((c.name.clone(), set.net.clone(), range, ""));
                    }
                }
                for c in &unrouted_b {
                    if !c.name.is_empty()
                        && !paired_b.contains(c.name.as_str())
                        && !seen_unpaired_b.contains(c.name.as_str())
                    {
                        let range = site_table
                            .export_span(band_b, &other.net, Some(c))
                            .unwrap_or(s.range);
                        entry_unpaired.push((c.name.clone(), other.net.clone(), range, ""));
                    }
                }
                Some(EntryCellMatch {
                    paired: found
                        .paired
                        .into_iter()
                        .map(|(p, q)| (p.to_string(), q.to_string()))
                        .collect(),
                    unpaired: entry_unpaired,
                    net_a: set.net.clone(),
                    net_b: other.net.clone(),
                    range_a: site_table
                        .export_span(band_a, &set.net, None)
                        .unwrap_or(s.range),
                    range_b: site_table
                        .export_span(band_b, &other.net, None)
                        .unwrap_or(s.range),
                })
            };
            let entry = if is_row_line && point_a.is_none() && point_b.is_none() {
                if usage.has_filtered_routed && !usage.has_unfiltered_routed {
                    match_unrouted_exports()
                } else {
                    let ours = self.contacts_for_cell_pin_match(set, site_table);
                    let theirs = self.contacts_for_cell_pin_match(other, site_table);
                    let a_cands = site_table.candidates_for(&ours);
                    let b_cands = site_table.candidates_for(&theirs);
                    let found = match_cell_pins(&a_cands, &b_cands, mirror, centre_y, s.kind);
                    let mut entry_unpaired = Vec::new();
                    for (p, reason) in found.unpaired_a {
                        let contact = ours.iter().find(|c| c.name == p).copied();
                        let range = site_table
                            .export_span(band_a, &set.net, contact)
                            .unwrap_or(s.range);
                        entry_unpaired.push((p.to_string(), set.net.clone(), range, reason));
                    }
                    for (q, reason) in found.unpaired_b {
                        let contact = theirs.iter().find(|c| c.name == q).copied();
                        let range = site_table
                            .export_span(band_b, &other.net, contact)
                            .unwrap_or(s.range);
                        entry_unpaired.push((q.to_string(), other.net.clone(), range, reason));
                    }
                    Some(EntryCellMatch {
                        paired: found
                            .paired
                            .into_iter()
                            .map(|(p, q)| (p.to_string(), q.to_string()))
                            .collect(),
                        unpaired: entry_unpaired,
                        net_a: set.net.clone(),
                        net_b: other.net.clone(),
                        range_a: site_table
                            .export_span(band_a, &set.net, None)
                            .unwrap_or(s.range),
                        range_b: site_table
                            .export_span(band_b, &other.net, None)
                            .unwrap_or(s.range),
                    })
                }
            } else if is_row_line
                && !point_a.is_some_and(|m| m.filtered)
                && !point_b.is_some_and(|m| m.filtered)
            {
                let ours = self.contacts_for_cell_pin_match(set, site_table);
                let theirs = self.contacts_for_cell_pin_match(other, site_table);
                let a_cands = site_table.candidates_for(&ours);
                let b_cands = site_table.candidates_for(&theirs);
                let found = match_cell_pins(&a_cands, &b_cands, mirror, centre_y, s.kind);
                let paired_a: BTreeSet<&str> = found.paired.iter().map(|(p, _)| *p).collect();
                let paired_b: BTreeSet<&str> = found.paired.iter().map(|(_, q)| *q).collect();
                let mut seen_unpaired_a: BTreeSet<&str> = BTreeSet::new();
                let mut seen_unpaired_b: BTreeSet<&str> = BTreeSet::new();
                let point_a_range = point_a.map(|m| m.range);
                let point_b_range = point_b.map(|m| m.range);
                let mut entry_unpaired = Vec::new();
                for (p, reason) in found.unpaired_a {
                    seen_unpaired_a.insert(p);
                    let contact = ours.iter().find(|c| c.name == p).copied();
                    let range = point_a_range
                        .or_else(|| site_table.export_span(band_a, &set.net, contact))
                        .unwrap_or(s.range);
                    entry_unpaired.push((p.to_string(), set.net.clone(), range, reason));
                }
                for (q, reason) in found.unpaired_b {
                    seen_unpaired_b.insert(q);
                    let contact = theirs.iter().find(|c| c.name == q).copied();
                    let range = point_b_range
                        .or_else(|| site_table.export_span(band_b, &other.net, contact))
                        .unwrap_or(s.range);
                    entry_unpaired.push((q.to_string(), other.net.clone(), range, reason));
                }
                if let (Some(x), Some(y)) = (point_a, point_b) {
                    for p in &x.nodes {
                        if !p.contact.is_empty()
                            && !paired_a.contains(p.contact.as_str())
                            && seen_unpaired_a.insert(p.contact.as_str())
                        {
                            entry_unpaired.push((p.contact.clone(), set.net.clone(), x.range, ""));
                        }
                    }
                    for q in &y.nodes {
                        if !q.contact.is_empty()
                            && !paired_b.contains(q.contact.as_str())
                            && seen_unpaired_b.insert(q.contact.as_str())
                        {
                            entry_unpaired.push((
                                q.contact.clone(),
                                other.net.clone(),
                                y.range,
                                "",
                            ));
                        }
                    }
                }
                Some(EntryCellMatch {
                    paired: found
                        .paired
                        .into_iter()
                        .map(|(p, q)| (p.to_string(), q.to_string()))
                        .collect(),
                    unpaired: entry_unpaired,
                    net_a: set.net.clone(),
                    net_b: other.net.clone(),
                    range_a: point_a_range.unwrap_or(s.range),
                    range_b: point_b_range.unwrap_or(s.range),
                })
            } else if let (Some(x), Some(y)) = (point_a, point_b) {
                let a_cands: Vec<CellPinCandidate<'_>> = x
                    .nodes
                    .iter()
                    .map(|p| CellPinCandidate {
                        name: p.contact.as_str(),
                        window: p.window.clone(),
                        site_region: p.site_region.as_ref(),
                        layer: p.layer.as_str(),
                    })
                    .collect();
                let b_cands: Vec<CellPinCandidate<'_>> = y
                    .nodes
                    .iter()
                    .map(|q| CellPinCandidate {
                        name: q.contact.as_str(),
                        window: q.window.clone(),
                        site_region: q.site_region.as_ref(),
                        layer: q.layer.as_str(),
                    })
                    .collect();
                if is_row_line && let Some(extra) = match_unrouted_exports() {
                    extra_export_matches.push(extra);
                }
                let found = match_cell_pins(&a_cands, &b_cands, mirror, centre_y, s.kind);
                let paired_a: BTreeSet<&str> = found.paired.iter().map(|(p, _)| *p).collect();
                let paired_b: BTreeSet<&str> = found.paired.iter().map(|(_, q)| *q).collect();
                let mut seen_unpaired_a: BTreeSet<&str> = BTreeSet::new();
                let mut seen_unpaired_b: BTreeSet<&str> = BTreeSet::new();
                let mut entry_unpaired = Vec::new();
                for (p, reason) in found.unpaired_a {
                    seen_unpaired_a.insert(p);
                    entry_unpaired.push((p.to_string(), set.net.clone(), x.range, reason));
                }
                for (q, reason) in found.unpaired_b {
                    seen_unpaired_b.insert(q);
                    entry_unpaired.push((q.to_string(), other.net.clone(), y.range, reason));
                }
                for p in &x.nodes {
                    if !p.contact.is_empty()
                        && !paired_a.contains(p.contact.as_str())
                        && seen_unpaired_a.insert(p.contact.as_str())
                    {
                        entry_unpaired.push((p.contact.clone(), set.net.clone(), x.range, ""));
                    }
                }
                for q in &y.nodes {
                    if !q.contact.is_empty()
                        && !paired_b.contains(q.contact.as_str())
                        && seen_unpaired_b.insert(q.contact.as_str())
                    {
                        entry_unpaired.push((q.contact.clone(), other.net.clone(), y.range, ""));
                    }
                }
                Some(EntryCellMatch {
                    paired: found
                        .paired
                        .into_iter()
                        .map(|(p, q)| (p.to_string(), q.to_string()))
                        .collect(),
                    unpaired: entry_unpaired,
                    net_a: set.net.clone(),
                    net_b: other.net.clone(),
                    range_a: x.range,
                    range_b: y.range,
                })
            } else if let (Some(x), None) = (point_a, point_b)
                && x.filtered
            {
                Some(EntryCellMatch {
                    paired: Vec::new(),
                    unpaired: x
                        .nodes
                        .iter()
                        .map(|p| (p.contact.clone(), set.net.clone(), x.range, ""))
                        .collect(),
                    net_a: set.net.clone(),
                    net_b: other.net.clone(),
                    range_a: x.range,
                    range_b: s.range,
                })
            } else if let (None, Some(y)) = (point_a, point_b)
                && y.filtered
            {
                Some(EntryCellMatch {
                    paired: Vec::new(),
                    unpaired: y
                        .nodes
                        .iter()
                        .map(|q| (q.contact.clone(), other.net.clone(), y.range, ""))
                        .collect(),
                    net_a: set.net.clone(),
                    net_b: other.net.clone(),
                    range_a: s.range,
                    range_b: y.range,
                })
            } else {
                None
            };
            entry_matches.push(entry);
        }
        // Statement-wide reconciliation: any pin assigned multiple distinct
        // partners across points of `s`, or left unpaired by any point of `s`,
        // cannot hold a valid partner anywhere in `s`.
        let mut partners: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut globally_unpaired: BTreeSet<String> = BTreeSet::new();
        for entry in entry_matches
            .iter()
            .flatten()
            .chain(extra_export_matches.iter())
        {
            for (p, q) in &entry.paired {
                partners.entry(p.clone()).or_default().insert(q.clone());
                partners.entry(q.clone()).or_default().insert(p.clone());
            }
            for (c, ..) in &entry.unpaired {
                globally_unpaired.insert(c.clone());
            }
        }
        let conflicting_partners: BTreeSet<String> = partners
            .iter()
            .filter(|(_, set)| set.len() > 1)
            .map(|(k, _)| k.clone())
            .collect();
        let invalid_contacts: BTreeSet<String> = globally_unpaired
            .union(&conflicting_partners)
            .cloned()
            .collect();
        const CONFLICT_REASON: &str =
            "different joins pair this pin with conflicting mirror partners";
        for (idx, (a, b)) in s.judged.images.iter().enumerate() {
            match (&a.place, &b.place) {
                (Place::Set(set), Place::Set(other)) => {
                    let mirror = Mirror {
                        kind: s.kind,
                        centre: if s.kind.swaps_x() {
                            centre.or_else(|| self.axis(set).map(|axis| 4 * axis))
                        } else {
                            None
                        },
                        level: s.kind == SymmetryKind::MirrorX,
                    };
                    // Two sets of gate straps that it pairs, on a row's own
                    // line or on a track: each gate strap with the image
                    // set's at its mirror place as the rows place them, two
                    // heads that it pairs, whatever joins take them or
                    // their routing does.
                    if set.gate && other.gate {
                        let theirs = self.contacts_of(other);
                        for p in self.contacts_of(set) {
                            let image = theirs
                                .iter()
                                .find(|q| site_table.contacts_mirror(p, q, mirror));
                            if let Some(q) = image {
                                let key = if p.name <= q.name {
                                    (p.name.clone(), q.name.clone())
                                } else {
                                    (q.name.clone(), p.name.clone())
                                };
                                if heads_seen.insert(key) {
                                    heads.push((p.name.clone(), q.name.clone()));
                                }
                            }
                        }
                    }
                    let mut resolved_cell_pairs: Option<BTreeMap<String, String>> = None;
                    let mut cell_pin_unpaired: BTreeSet<String> = BTreeSet::new();
                    if let Some(entry) = &entry_matches[idx] {
                        let mut map = BTreeMap::new();
                        for (c, net, range, reason) in &entry.unpaired {
                            cell_pin_unpaired.insert(c.clone());
                            unpaired.push((c.clone(), net.clone(), *range, *reason));
                        }
                        for (p, q) in &entry.paired {
                            if invalid_contacts.contains(p) || invalid_contacts.contains(q) {
                                let reason = if conflicting_partners.contains(p)
                                    || conflicting_partners.contains(q)
                                {
                                    CONFLICT_REASON
                                } else {
                                    ""
                                };
                                if cell_pin_unpaired.insert(p.clone()) {
                                    unpaired.push((
                                        p.clone(),
                                        entry.net_a.clone(),
                                        entry.range_a,
                                        reason,
                                    ));
                                }
                                if cell_pin_unpaired.insert(q.clone()) {
                                    unpaired.push((
                                        q.clone(),
                                        entry.net_b.clone(),
                                        entry.range_b,
                                        reason,
                                    ));
                                }
                            } else {
                                push_cell_pin(p, q);
                                map.insert(p.clone(), q.clone());
                            }
                        }
                        resolved_cell_pairs = Some(map);
                    }
                    let (x, y) = match (self.points.get(a), self.points.get(b)) {
                        (Some(x), Some(y)) => (x, y),
                        // A filtered whole-row strap on a mirrored row may
                        // select pins from one half alone, leaving the
                        // image half's point absent; list those pins as
                        // unpaired rather than silently dropping them.
                        (Some(x), None) if x.filtered => {
                            for p in &x.nodes {
                                if !cell_pin_unpaired.contains(p.contact.as_str()) {
                                    unpaired.push((
                                        p.contact.clone(),
                                        set.net.clone(),
                                        x.range,
                                        "",
                                    ));
                                }
                            }
                            continue;
                        }
                        (None, Some(y)) if y.filtered => {
                            for q in &y.nodes {
                                if !cell_pin_unpaired.contains(q.contact.as_str()) {
                                    unpaired.push((
                                        q.contact.clone(),
                                        other.net.clone(),
                                        y.range,
                                        "",
                                    ));
                                }
                            }
                            continue;
                        }
                        _ => continue,
                    };
                    let list_unpaired = |set: &Set| {
                        x.filtered
                            || y.filtered
                            || matches!(
                                self.variant.thing(self.lines.band(set.of.band)).def,
                                Def::Cells(_) | Def::CapacitorUnits(_)
                            )
                    };
                    let mut any = false;
                    // The first contact that makes a node and has no
                    // contact of the image set at its mirror place, the
                    // placement's evidence; one whose image stands there
                    // but makes no node, on its own metal, is none.
                    let mut lost: Option<&Landed> = None;
                    for p in &x.nodes {
                        let image = if let Some(cell_map) = &resolved_cell_pairs
                            && !p.contact.is_empty()
                        {
                            cell_map
                                .get(p.contact.as_str())
                                .and_then(|target| y.nodes.iter().find(|q| q.contact == *target))
                        } else {
                            y.nodes.iter().find(|q| {
                                images(
                                    &p.window,
                                    p.site_region.as_ref(),
                                    &p.layer,
                                    &q.window,
                                    q.site_region.as_ref(),
                                    &q.layer,
                                    mirror,
                                )
                            })
                        };
                        if p.node.is_some() && image.is_none() && lost.is_none() {
                            lost = Some(p);
                        }
                        // A pair's join and its image, which make the two
                        // pairs' constructions each other's images, or of a
                        // pair whose image is a join of none, its fallback
                        // (opposing.rs).
                        if let Some(q) = image
                            && (p.site.is_some() || q.site.is_some())
                        {
                            let point = |l: &Landed| Mapped {
                                site: l.site.clone(),
                                node: l.node.clone(),
                            };
                            let link = (point(p), point(q));
                            if !links.contains(&link) {
                                links.push(link);
                            }
                        }
                        match (&p.node, image) {
                            (Some(n), Some(Landed { node: Some(m), .. })) => {
                                any = true;
                                push(n.clone(), m.clone());
                            }
                            (_, None)
                                if list_unpaired(set)
                                    && !cell_pin_unpaired.contains(p.contact.as_str()) =>
                            {
                                unpaired.push((p.contact.clone(), set.net.clone(), x.range, ""));
                            }
                            _ => {}
                        }
                    }
                    // Two sets of nodes that pair none, the first such
                    // where the placement is why: its first contact that
                    // makes a node with no image as placed, and the image
                    // set's contacts.
                    if !any
                        && missed.is_none()
                        && let Some(p) = lost
                    {
                        missed = Some(Missed {
                            contact: p.clone(),
                            image: image_window(&p.window, mirror),
                            net: other.net.clone(),
                            others: y.nodes.clone(),
                        });
                    }
                    // A pin of the image set that has none in the first is
                    // listed as well, as the front end lists each two sets
                    // once.
                    if list_unpaired(other) {
                        for q in &y.nodes {
                            if cell_pin_unpaired.contains(q.contact.as_str()) {
                                continue;
                            }
                            let image = if let Some(cell_map) = &resolved_cell_pairs
                                && !q.contact.is_empty()
                            {
                                cell_map.iter().any(|(src, dst)| {
                                    dst == &q.contact && x.nodes.iter().any(|p| p.contact == *src)
                                })
                            } else {
                                x.nodes.iter().any(|p| {
                                    images(
                                        &q.window,
                                        q.site_region.as_ref(),
                                        &q.layer,
                                        &p.window,
                                        p.site_region.as_ref(),
                                        &p.layer,
                                        mirror,
                                    )
                                })
                            };
                            if !image {
                                unpaired.push((q.contact.clone(), other.net.clone(), y.range, ""));
                            }
                        }
                    }
                }
                // A free end that is its own image holds nothing.
                (Place::End(..), _) if a == b => {}
                _ => {
                    if let (Some(p), Some(q)) = (self.node_at(s, a), self.node_at(s, b)) {
                        push(p, q);
                    }
                }
            }
        }
        for entry in &extra_export_matches {
            let mut seen_extra_unpaired: BTreeSet<String> = BTreeSet::new();
            for (c, net, range, reason) in &entry.unpaired {
                seen_extra_unpaired.insert(c.clone());
                unpaired.push((c.clone(), net.clone(), *range, *reason));
            }
            for (p, q) in &entry.paired {
                if invalid_contacts.contains(p) || invalid_contacts.contains(q) {
                    let reason =
                        if conflicting_partners.contains(p) || conflicting_partners.contains(q) {
                            CONFLICT_REASON
                        } else {
                            ""
                        };
                    if seen_extra_unpaired.insert(p.clone()) {
                        unpaired.push((p.clone(), entry.net_a.clone(), entry.range_a, reason));
                    }
                    if seen_extra_unpaired.insert(q.clone()) {
                        unpaired.push((q.clone(), entry.net_b.clone(), entry.range_b, reason));
                    }
                } else {
                    push_cell_pin(p, q);
                }
            }
        }
        for (contact, net, range, reason) in unpaired {
            self.list_unpaired(&contact, &net, (name, s.range), range, reason);
        }
        Paired {
            pairs,
            heads,
            cell_pins,
            links,
            missed,
        }
    }

    /// Four times the statement's vertical reflection centre
    /// (`y0 + y1 + y0' + y1'`), when a written `about` names two contacts on
    /// the exact same two bands `{band_a, band_b}` as the paired cell-pin sets
    /// (so each pin stack and its row's `about` contact sit rigidly in the same
    /// row, invariant under lowering's gap widening). Returns `None` otherwise.
    fn written_centre_y(&self, s: &Symmetry, band_a: Id, band_b: Id) -> Option<i64> {
        let centre = s.judged.centres.first()?;
        let (ca, cb) = self.written_about(s)?;
        let ca_band = self.lines.band(centre.a.of.band);
        let cb_band = self.lines.band(centre.b.of.band);
        if (ca_band == band_a && cb_band == band_b) || (ca_band == band_b && cb_band == band_a) {
            let wa = window(ca);
            let wb = window(cb);
            Some(wa.y0 + wa.y1 + wb.y0 + wb.y1)
        } else {
            None
        }
    }
}

#[cfg(test)]
#[path = "pairs_tests.rs"]
mod tests;
