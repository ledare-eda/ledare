// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a symmetry statement pairs on the placed rows ([`Paired`]): its
//! points' nodes, its rows' heads, its rows of cells' pins, and the joins that
//! constructions make.

use std::collections::{BTreeMap, BTreeSet};

use cell_rust_proto::ledare::Rect;
use stick_frontend::variant::{Def, Edge, Id, Line, Place, Point, Set, Symmetry, SymmetryKind};

use super::cell_matches::{CellMatches, Lone, Settled};
use super::images::{Mirror, image_window, images};
use super::sites::SymmetrySiteTable;
use super::{Expander, Landed, Made, Mapped};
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

/// Pairs of names, each two once whichever comes first, in the order in which
/// they are pushed.
#[derive(Default)]
struct Once {
    pairs: Vec<(String, String)>,
    seen: BTreeSet<(String, String)>,
}

/// What [`Expander::pairs`] has found of a statement so far, as [`Paired`]
/// gives it, with the pins that have no image, in the order in which they are
/// to be listed.
#[derive(Default)]
struct Pairing {
    nodes: Once,
    heads: Once,
    cell_pins: Once,
    links: Vec<(Mapped, Mapped)>,
    missed: Option<Missed>,
    lone: Vec<Lone>,
}

/// Which contacts of two sets that a statement pairs are each other's images:
/// of rows of cells, as the statement's matches settled them, whatever stands
/// at a mirror place; of other sets, those at each other's mirror places.
struct Matched<'s> {
    mirror: Mirror,
    /// Of sets of rows of cells, the first's pins each with its image.
    images: Option<BTreeMap<&'s str, &'s str>>,
    /// The pins that the statement's matches list without an image.
    lone: BTreeSet<&'s str>,
}

impl Once {
    fn push(&mut self, a: &str, b: &str) {
        let (a, b) = (a.to_string(), b.to_string());
        let key = if a <= b {
            (a.clone(), b.clone())
        } else {
            (b.clone(), a.clone())
        };
        if self.seen.insert(key) {
            self.pairs.push((a, b));
        }
    }
}

impl Pairing {
    /// Takes what a match of rows of cells' pins keeps: its pairs, and the
    /// pins that it lists.
    fn take_cell_pins(&mut self, settled: &Settled) {
        for (first, second) in &settled.paired {
            if !first.is_empty() && !second.is_empty() && first != second {
                self.cell_pins.push(first, second);
            }
        }
        self.lone.extend(settled.lone.iter().cloned());
    }

    /// Lists each contact of `set` that `made`, a join, takes, but those that
    /// `matched` lists.
    fn list_lone(&mut self, set: &Set, made: &Made, matched: &Matched<'_>) {
        for p in made.nodes.iter().filter(|p| !matched.lists(p)) {
            self.lone
                .push(Lone::new(&p.contact, &set.net, made.range, ""));
        }
    }

    /// A pair's join and its image, `p` and `q` either way, which make the two
    /// pairs' constructions each other's images, or of a pair whose image is a
    /// join of none, its fallback (opposing.rs).
    fn link(&mut self, p: &Landed, q: &Landed) {
        if p.site.is_none() && q.site.is_none() {
            return;
        }
        let point = |l: &Landed| Mapped {
            site: l.site.clone(),
            node: l.node.clone(),
        };
        let link = (point(p), point(q));
        if !self.links.contains(&link) {
            self.links.push(link);
        }
    }
}

impl<'s> Matched<'s> {
    fn new(mirror: Mirror, settled: Option<&'s Settled>) -> Self {
        let paired = |s: &'s Settled| s.paired.iter().map(|(p, q)| (p.as_str(), q.as_str()));
        let lone = settled.map_or(&[][..], |s| &s.lone);
        Self {
            mirror,
            images: settled.map(|s| paired(s).collect()),
            lone: lone.iter().map(|l| l.contact.as_str()).collect(),
        }
    }

    /// Whether the statement's matches list `p` already.
    fn lists(&self, p: &Landed) -> bool {
        self.lone.contains(p.contact.as_str())
    }

    /// The image of `p`, a contact of the first set, among `theirs`, the
    /// other's.
    fn image<'l>(&self, p: &Landed, theirs: &'l [Landed]) -> Option<&'l Landed> {
        if let Some(images) = &self.images
            && !p.contact.is_empty()
        {
            let target = images.get(p.contact.as_str())?;
            return theirs.iter().find(|q| q.contact == *target);
        }
        theirs.iter().find(|q| self.at_mirror_places(p, q))
    }

    /// Whether `q`, a contact of the other set, is the image of one among
    /// `ours`, the first's.
    fn is_image(&self, q: &Landed, ours: &[Landed]) -> bool {
        if let Some(images) = &self.images
            && !q.contact.is_empty()
        {
            return images
                .iter()
                .any(|(src, dst)| *dst == q.contact && ours.iter().any(|p| p.contact == *src));
        }
        ours.iter().any(|p| self.at_mirror_places(q, p))
    }

    /// Whether `p` and `q` are images by where they stand ([`images`]).
    fn at_mirror_places(&self, p: &Landed, q: &Landed) -> bool {
        images(
            &p.window,
            p.site_region.as_ref(),
            &p.layer,
            &q.window,
            q.site_region.as_ref(),
            &q.layer,
            self.mirror,
        )
    }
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
        let matches = CellMatches::of(self, s, centre, site_table);
        let mut found = Pairing::default();
        for (index, (a, b)) in s.judged.images.iter().enumerate() {
            match (&a.place, &b.place) {
                (Place::Set(set), Place::Set(other)) => {
                    let mirror = self.set_mirror(s, centre, set);
                    if set.gate && other.gate {
                        self.pair_heads(set, other, mirror, site_table, &mut found.heads);
                    }
                    let settled = matches.entry(index);
                    if let Some(settled) = &settled {
                        found.take_cell_pins(settled);
                    }
                    let matched = Matched::new(mirror, settled.as_ref());
                    match (self.points.get(a), self.points.get(b)) {
                        (Some(x), Some(y)) => {
                            self.pair_sets((set, x), (other, y), &matched, &mut found);
                        }
                        // A filtered whole-row strap on a mirrored row may
                        // select pins from one half alone, leaving the image
                        // half's point absent; list those pins as unpaired
                        // rather than silently dropping them.
                        (Some(x), None) if x.filtered => found.list_lone(set, x, &matched),
                        (None, Some(y)) if y.filtered => found.list_lone(other, y, &matched),
                        _ => {}
                    }
                }
                // A free end that is its own image holds nothing.
                (Place::End(..), _) if a == b => {}
                _ => {
                    if let (Some(p), Some(q)) = (self.node_at(s, a), self.node_at(s, b)) {
                        found.nodes.push(&p, &q);
                    }
                }
            }
        }
        for settled in matches.extra() {
            found.take_cell_pins(&settled);
        }
        for lone in found.lone {
            self.list_unpaired(
                &lone.contact,
                &lone.net,
                (name, s.range),
                lone.range,
                lone.reason,
            );
        }
        Paired {
            pairs: found.nodes.pairs,
            heads: found.heads.pairs,
            cell_pins: found.cell_pins.pairs,
            links: found.links,
            missed: found.missed,
        }
    }

    /// How `s` mirrors the contacts of `set`: across x about `centre`, a
    /// written `about`'s four times over, or else the axis of `set`'s frame.
    pub(super) fn set_mirror(&self, s: &Symmetry, centre: Option<i64>, set: &Set) -> Mirror {
        Mirror {
            kind: s.kind,
            centre: if s.kind.swaps_x() {
                centre.or_else(|| self.axis(set).map(|axis| 4 * axis))
            } else {
                None
            },
            level: s.kind == SymmetryKind::MirrorX,
        }
    }

    /// Two sets of gate straps that a statement pairs, on a row's own line or
    /// on a track: each gate strap with the image set's at its mirror place as
    /// the rows place them, two heads that it pairs, whatever joins take them
    /// or their routing does.
    fn pair_heads(
        &self,
        set: &Set,
        other: &Set,
        mirror: Mirror,
        site_table: &SymmetrySiteTable<'a>,
        heads: &mut Once,
    ) {
        let theirs = self.contacts_of(other);
        for p in self.contacts_of(set) {
            let image = theirs
                .iter()
                .find(|q| site_table.contacts_mirror(p, q, mirror));
            if let Some(q) = image {
                heads.push(&p.name, &q.name);
            }
        }
    }

    /// Two sets that a statement pairs, each with what a join made of it:
    /// the nodes of each two of their contacts that are images, and the
    /// contacts of either that have none.
    fn pair_sets(
        &self,
        (set, x): (&Set, &Made),
        (other, y): (&Set, &Made),
        matched: &Matched<'_>,
        found: &mut Pairing,
    ) {
        let lists_unpaired = |set: &Set| {
            x.filtered
                || y.filtered
                || matches!(
                    self.variant.thing(self.lines.band(set.of.band)).def,
                    Def::Cells(_) | Def::CapacitorUnits(_)
                )
        };
        let list_ours = lists_unpaired(set);
        let mut any = false;
        // The first contact that makes a node and has no contact of the image
        // set at its mirror place, the placement's evidence; one whose image
        // stands there but makes no node, on its own metal, is none.
        let mut lost: Option<&Landed> = None;
        for p in &x.nodes {
            let image = matched.image(p, &y.nodes);
            if p.node.is_some() && image.is_none() && lost.is_none() {
                lost = Some(p);
            }
            if let Some(q) = image {
                found.link(p, q);
            }
            match (&p.node, image) {
                (Some(n), Some(Landed { node: Some(m), .. })) => {
                    any = true;
                    found.nodes.push(n, m);
                }
                (_, None) if list_ours && !matched.lists(p) => {
                    found
                        .lone
                        .push(Lone::new(&p.contact, &set.net, x.range, ""));
                }
                _ => {}
            }
        }
        // Two sets of nodes that pair none, the first such where the placement
        // is why: its first contact that makes a node with no image as placed,
        // and the image set's contacts.
        if !any
            && found.missed.is_none()
            && let Some(p) = lost
        {
            found.missed = Some(Missed {
                contact: p.clone(),
                image: image_window(&p.window, matched.mirror),
                net: other.net.clone(),
                others: y.nodes.clone(),
            });
        }
        // A pin of the image set that has none in the first is listed as well,
        // as the front end lists each two sets once.
        if lists_unpaired(other) {
            for q in &y.nodes {
                if !matched.lists(q) && !matched.is_image(q, &x.nodes) {
                    found
                        .lone
                        .push(Lone::new(&q.contact, &other.net, y.range, ""));
                }
            }
        }
    }

    /// Four times the statement's vertical reflection centre
    /// (`y0 + y1 + y0' + y1'`), when a written `about` names two contacts on
    /// the exact same two bands `{band_a, band_b}` as the paired cell-pin sets
    /// (so each pin stack and its row's `about` contact sit rigidly in the same
    /// row, invariant under lowering's gap widening). Returns `None` otherwise.
    pub(super) fn written_centre_y(&self, s: &Symmetry, band_a: Id, band_b: Id) -> Option<i64> {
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
