// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Two rows' joins that face each other across a wire, joined as the
//! construction catalogue offers (routing/constructions.rs;
//! proposals/done/lowering_construction_choices.md, step 4; decisions/routing.md,
//! "Two rows' contacts, or two rows' gate straps, that face each other on
//! one wire are joined as the construction catalogue offers, ...").
//!
//! Two that face each other, a contact or gate strap of the row above
//! escaping down to the wire's track and one of the row below escaping up,
//! of one kind, on one layer below the wire's and in one group of the wire,
//! share the upper one's via where their windows stand aligned for one via
//! over both ([`aligned`]): the one via fits by the lowering's own rule of an
//! escape's place. Two aligned each with the other alone pair as any two do
//! instead (run/pairs.rs, `open`) where their statements ask their vias two
//! ways ([`Expander::asks_apart`]), or where another net's escape crowds the
//! via ([`Expander::crowded`]) and their windows differ across or the wire is
//! the two alone; and so does one that a symmetry statement maps onto one
//! that opens, in another pass of the expansion ([`Aligned`]). Of the rest, a
//! run pairs two in the same `among` with a column (or neither in such
//! an `among`), within the family's envelope when in an `among`, and in no group
//! that holds a terminal on the wire's own metal (`Pin` stop, which `Via.on`
//! cannot name), each the other's nearest across of the other row's
//! ([`nearest`]); a join that pairs with none takes a via of its own.
//! The run names no PDK figure to pair them: whether the two join on one via
//! that the other's escape reaches along the track or on a via each is the
//! lowering's to choose, by the PDK's own rules.
//!
//! Each pair is one construction of a family: `opposing_joins_direct` where
//! the wire is the two joins alone, with no column, end, edge, pin or width,
//! no statement that names its vias and no order that holds its run
//! ([`Expander::run_ordered`]), so that the whole connection is the
//! construction's; else `opposing_joins_on_track`, whose vias land on the
//! wire's run between its nearest stops beyond the two, or a free end of the
//! run held at the outermost of its joins where it has none there. The run
//! makes its stops without the two, so its pieces are the same whichever the
//! lowering chooses.
//!
//! Once every statement is written ([`Expander::constructions`]), each pair
//! becomes a site of the graph (graph.proto's `Site`) where some pair of its
//! symmetry orbit, the pairs that the statements' correspondences make each
//! other's images, stands within its family's coarse envelope across, and
//! else the family's fallback, a plain construction. Two pairs are images
//! where a statement maps both joins of the one onto both of the other's, as
//! its transform maps the rows. A pair that a statement maps to a join of no
//! pair, by one join alone, or that its images can't join alike, takes the
//! fallback with every pair of its orbit, so symmetry never pairs a site
//! with a plain via, and the statement pairs each fallback's via with its
//! join's image's alone; one that maps a pair of one family onto one of the
//! other, maps a `DIRECT` pair onto a plain join's via, or pairs two
//! `DIRECT` fallbacks whose bridge overhangs turn the wrong way under the
//! transform is refused, as no via of the one is the image of one of the
//! other.
//! What a site offers follows from design intent alone:
//! a contact whose net the block states resistance-critical, or of a row
//! whose MOSFET on its net is a matched group's member, never reaches by its
//! escape turned along the track (`Expander::excepted`), and the statements
//! that name the site's vias, its joins' `cuts` and `no_end_pads`, leave out
//! the alternatives that bind them otherwise than they ask.
//!
//! This file holds which joins pair and what a pair is ([`Opposing`]), and the
//! steps of [`Expander::constructions`]. What the correspondences make of the
//! pairs is [`orbits`]'s, and the sites and fallbacks made of them are
//! [`sites`]'s.

use std::collections::{BTreeMap, BTreeSet};

use constructions::Access;
use constructions_rust_proto::ledare::routing::construction::Intent;
use graph_rust_proto::ledare::routing::correspondence::Transform;
use placed_rust_proto::ledare::rows::Contact;
use statements_rust_proto::ledare::Statement;
use stick_frontend::variant::{Bound, Cuts, Def, Id, Join, Released, Side, StatementKind};
use stick_frontend::{DeviceKind, PdkLayers, Span};

use super::{Expander, OriginPin, Taken};
use crate::contacts::{layer_of, window};

#[path = "opposing/orbits.rs"]
mod orbits;
#[path = "opposing/sites.rs"]
mod sites;

use orbits::{Orbits, Refusal};

/// Whether `family`'s vias land on a run of the wire's track between two of
/// its nodes: `constructions::ON_TRACK`'s and `FEET_ON_TRACK`'s, each binding
/// the two via slots, unlike `DIRECT`'s.
pub(super) fn lands_on_track(family: &str) -> bool {
    family == constructions::ON_TRACK || family == constructions::FEET_ON_TRACK
}

/// Of `candidates`, each a lower join's index, an upper one's and how far
/// apart across their windows' middles stand, the pairs of which each is the
/// other's one nearest: a join whose nearest two stand alike takes none.
pub(super) fn nearest(candidates: &[(usize, usize, i64)]) -> Vec<(usize, usize)> {
    let best = |of: &dyn Fn(&(usize, usize, i64)) -> usize| -> BTreeMap<usize, Option<usize>> {
        let mut found: BTreeMap<usize, (i64, Option<usize>)> = BTreeMap::new();
        for c in candidates {
            let other = if of(c) == c.0 { c.1 } else { c.0 };
            match found.get_mut(&of(c)) {
                None => {
                    found.insert(of(c), (c.2, Some(other)));
                }
                Some(seen) if c.2 < seen.0 => *seen = (c.2, Some(other)),
                Some(seen) if c.2 == seen.0 => seen.1 = None,
                Some(_) => {}
            }
        }
        found.into_iter().map(|(k, (_, o))| (k, o)).collect()
    };
    let lower = best(&|c| c.0);
    let upper = best(&|c| c.1);
    let mut pairs: Vec<(usize, usize)> = lower
        .iter()
        .filter_map(|(&l, &u)| {
            let u = u?;
            (upper.get(&u).copied().flatten() == Some(l)).then_some((l, u))
        })
        .collect();
    pairs.sort_unstable();
    pairs
}

/// Whether `lower`'s and `upper`'s windows stand aligned for one via over
/// both, as the joins that pair in no construction share one (run/facing.rs):
/// each escape holds the via at its own place across, which the lowering keeps
/// within its window shrunk by half an escape each side, an escape the
/// escapes' layer's least width rounded up to twice the grid, so the two
/// ranges meet; where the descriptor gives no least width of the layer, or
/// the two are on different layers, where their windows overlap at all.
pub(super) fn aligned(pdk: &PdkLayers, lower: &Contact, upper: &Contact) -> bool {
    let (w, v) = (window(lower), window(upper));
    let overlap = w.x1.min(v.x1) - w.x0.max(v.x0);
    let layer = layer_of(lower);
    let escape = pdk.min_widths.get(layer).map(|&width| {
        let step = 2 * pdk.grid.max(1);
        (width + step - 1) / step * step
    });
    match escape {
        Some(e) if layer == layer_of(upper) && w.x1 - w.x0 >= e && v.x1 - v.x0 >= e => {
            let h = e / 2;
            (w.x0 + h).max(v.x0 + h) <= (w.x1 - h).min(v.x1 - h)
        }
        _ => overlap > 0,
    }
}

/// The aligned pairs, by their constructions' names, that a pass of the
/// expansion opens as sites whatever their own triggers (`promote`), as a
/// symmetry statement maps a pair that opens onto them, and that it keeps
/// on one plain via whatever their triggers (`demote`), as a statement maps
/// them onto a join that can't open with them. `demote` wins.
#[derive(Clone, Debug, Default)]
pub(crate) struct Aligned {
    pub promote: BTreeSet<String>,
    pub demote: BTreeSet<String>,
}

impl Aligned {
    /// Whether it names none.
    pub fn is_empty(&self) -> bool {
        self.promote.is_empty() && self.demote.is_empty()
    }

    /// It with `more`'s names too.
    pub fn extend(&mut self, more: Aligned) {
        self.promote.extend(more.promote);
        self.demote.extend(more.demote);
    }
}

/// A contact or gate strap that a wire's join takes from a row of
/// transistors, escaping to the wire's track: its row, the side of the row
/// that the track stands on, its net, its layer and its window across.
#[derive(Clone, Debug)]
pub(crate) struct Escaping {
    band: Id,
    side: Side,
    net: String,
    layer: String,
    x0: i64,
    x1: i64,
}

/// One of a pair's two joins: its pin, the place of each join that takes
/// it, its own first, and its set in the diagram's words.
#[derive(Clone, Debug)]
pub(super) struct End {
    pub pin: String,
    /// The `"<device>.<terminal>"` pin for `Origin.pin`, or `""`.
    pub origin_pin: OriginPin,
    pub joins: Vec<Span>,
    pub set: String,
}

impl End {
    /// The place of its own join.
    pub fn range(&self) -> Span {
        self.joins[0]
    }
}

/// A pair of a run's joins, which [`Expander::constructions`] makes a site or
/// its family's fallback once every statement is written.
#[derive(Clone, Debug)]
pub(super) struct Opposing {
    /// The construction's name, `<wire>/<upper contact>-<lower contact>`,
    /// which its slots' and items' names start with.
    pub site: String,
    /// Its family, `constructions::ON_TRACK`, `constructions::DIRECT` or,
    /// of two rows of capacitor units' feet, `constructions::FEET_ON_TRACK`.
    pub family: &'static str,
    pub net: String,
    pub upper: End,
    pub lower: End,
    /// The escapes' layer, the feet's stubs' of `FEET_ON_TRACK`, the bottom
    /// plates' metal, and the wire's.
    pub escape: String,
    pub wire: String,
    /// Of `ON_TRACK` and `FEET_ON_TRACK`, the run's two nodes that its vias
    /// land between.
    pub track: Option<(String, String)>,
    /// The upper join's window's middle less the lower one's, as placed, in
    /// nm.
    pub offset: i64,
    /// The escapes' layer's least width and space, in nm, of which the
    /// family's envelope is a multiple.
    pub pitch: i64,
    /// The intents that the design allows of it.
    pub allowed: Vec<Intent>,
    /// The accesses of its pins, by the family's pin slots.
    pub accesses: BTreeMap<String, Access>,
    /// Its run, in the diagram's words.
    pub words: String,
    /// Whether it is an aligned pair opened from its one shared via
    /// (run/pairs.rs), which never takes its fallback.
    pub promoted: bool,
}

/// One of a pair's joins that a symmetry statement maps: its construction
/// and whether it is the upper join.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct SiteEnd {
    pub site: String,
    pub upper: bool,
}

/// A point of a symmetry statement's that it maps: the pair's join that it
/// is, if any, and the node that the run made of it, a plain join's via or
/// an `ON_TRACK` pair's slot, none of a `DIRECT` pair's join or of a join on
/// its contact's own metal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Mapped {
    pub site: Option<SiteEnd>,
    pub node: Option<String>,
}

/// Two points that a correspondence, its statement at `range`, makes each
/// other's images, either a pair's join ([`SiteEnd`]), the other where it
/// is one.
#[derive(Clone, Debug)]
pub(super) struct Link {
    pub correspondence: String,
    pub range: Span,
    pub transform: Transform,
    pub a: Mapped,
    pub b: Mapped,
}

/// Record the layers of `stack` on which a `no_end_pads` statement of `nets`
/// and `layers` releases the end pads of a via of net `net`.
fn record_release(
    released: &mut BTreeSet<String>,
    nets: &[String],
    layers: &[String],
    net: &str,
    stack: &BTreeSet<String>,
) {
    if !nets.is_empty() && !nets.iter().any(|n| n == net) {
        return;
    }
    if layers.is_empty() {
        released.extend(stack.iter().cloned());
    } else {
        for layer in layers {
            if stack.contains(layer) {
                released.insert(layer.clone());
            }
        }
    }
}

impl Expander<'_> {
    /// Whether `t`, a row's source or drain contact, keeps an escape of its
    /// own whatever its pair, never one turned along the track to the other
    /// join's via: where its net is one that the block states
    /// resistance-critical, or where a MOSFET of its row with a source or a
    /// drain on its net is a member of one of the block's matched groups
    /// (decisions/routing.md, "Two rows' contacts, or two rows' gate
    /// straps, that face each other on one wire are joined as the
    /// construction catalogue offers, ..."). By those intents, not by
    /// `Contact.matched`, which follows the enclosure that a
    /// `no_matched_enclosures` statement clears. The placed rows don't say
    /// which device a contact is of, so every device of the row that could
    /// own it is read. Of a band that is no row of transistors, true.
    pub(super) fn excepted(&self, t: &Taken) -> bool {
        if self.facts.resistance_critical.contains(&t.net) {
            return true;
        }
        let Def::Row(row) = &self.variant.thing(t.band).def else {
            return true;
        };
        row.pattern.devices().any(|name| {
            let carries = self.facts.devices.get(name).is_some_and(|d| {
                d.kind == DeviceKind::Mosfet
                    && (d.net("d") == Some(t.net.as_str()) || d.net("s") == Some(t.net.as_str()))
            });
            carries && self.facts.groups.iter().any(|g| g.members.contains(name))
        })
    }

    /// The intents that the design allows of a pair of `upper` and `lower`:
    /// one via that both share always, and the turn of a join's escape
    /// along the track to the other's via where it is a gate strap's or a
    /// contact's that isn't [`excepted`](Expander::excepted).
    pub(super) fn allowed(&self, upper: &Taken, lower: &Taken) -> Vec<Intent> {
        let mut allowed = vec![Intent::SHARED_VIA_ALLOWED];
        if upper.gate || !self.excepted(upper) {
            allowed.push(Intent::REACH_FROM_UPPER_ALLOWED);
        }
        if lower.gate || !self.excepted(lower) {
            allowed.push(Intent::REACH_FROM_LOWER_ALLOWED);
        }
        allowed
    }

    /// Whether a statement names the via of the join at `range` on the
    /// wire `wire`: its `cuts`, or a `no_end_pads` whose `at` names it.
    pub(super) fn names_via(&self, wire: Id, range: Span) -> bool {
        let cuts = self
            .variant
            .wire(wire)
            .joins
            .iter()
            .flat_map(|item| item.joins())
            .any(|join| match join {
                Join::Contacts(c) => c.range == range && c.cuts.is_some(),
                Join::Gate(g) => g.range == range && g.cuts.is_some(),
                _ => false,
            });
        cuts || self.variant.statements.iter().any(|s| match &s.kind {
            StatementKind::NoEndPads { at, .. } => at
                .iter()
                .any(|r| matches!(r, Released::Join { range: r, .. } if *r == range)),
            _ => false,
        })
    }

    /// The metals spanned by a via stack from `bottom` to `top`, inclusive.
    fn stack_layers(&self, bottom: &str, top: &str) -> BTreeSet<String> {
        match (self.metal(bottom), self.metal(top)) {
            (Some(x), Some(y)) => self.metals[x.min(y)..=x.max(y)].iter().cloned().collect(),
            (None, Some(y)) => self.metals[..=y].iter().cloned().collect(),
            _ => [bottom.to_string(), top.to_string()].into(),
        }
    }

    /// What the statements ask of the via of the join occurrences at `ranges`
    /// on the wire `wire` (of net `net`, with via stack `stack`): every `cuts`
    /// stated on those joins, and the layers of `stack` on which `no_end_pads`
    /// releases its end pads.
    fn join_asks(
        &self,
        wire: Id,
        ranges: &[Span],
        net: &str,
        stack: &BTreeSet<String>,
    ) -> (Vec<Cuts>, BTreeSet<String>) {
        let mut cuts = Vec::new();
        for join in self
            .variant
            .wire(wire)
            .joins
            .iter()
            .flat_map(|item| item.joins())
        {
            match join {
                Join::Contacts(c) if ranges.contains(&c.range) => {
                    if let Some(c) = c.cuts {
                        cuts.push(c);
                    }
                }
                Join::Gate(g) if ranges.contains(&g.range) => {
                    if let Some(c) = g.cuts {
                        cuts.push(c);
                    }
                }
                _ => {}
            }
        }
        let mut released = BTreeSet::new();
        for s in &self.variant.statements {
            if let StatementKind::NoEndPads { nets, layers, at } = &s.kind {
                let hits = at
                    .iter()
                    .any(|r| matches!(r, Released::Join { range, .. } if ranges.contains(range)));
                if hits || at.is_empty() {
                    record_release(&mut released, nets, layers, net, stack);
                }
            }
        }
        (cuts, released)
    }

    /// Whether the statements ask the vias of an aligned pair's joins, whose
    /// authored occurrences stand at `lower` and `upper` on the wire `wire`
    /// (of net `net`, from `escape` to `wire_layer`), two ways that one via
    /// can't be: `cuts` that differ, or `no_end_pads` releasing different
    /// effective layers of the via stack. As a site, the pair's slots then
    /// bind two vias (`vias_distinct`).
    pub(super) fn asks_apart(
        &self,
        wire: Id,
        lower: &[Span],
        upper: &[Span],
        net: &str,
        escape: &str,
        wire_layer: &str,
    ) -> bool {
        let stack = self.stack_layers(escape, wire_layer);
        let (l_cuts, l_released) = self.join_asks(wire, lower, net, &stack);
        let (u_cuts, u_released) = self.join_asks(wire, upper, net, &stack);
        l_cuts.iter().any(|a| u_cuts.iter().any(|b| a != b)) || l_released != u_released
    }

    /// The contacts and gate straps that the wires' joins take from rows of
    /// transistors, each with the side of its row that its wire's track
    /// stands on: every contact of the join's set, its half's where it
    /// names one, whatever part it takes.
    fn find_escaping(&self) -> Vec<Escaping> {
        let variant = self.variant;
        let mut found = Vec::new();
        for thing in &variant.things {
            let Def::Wire(wire) = &thing.def else {
                continue;
            };
            for join in wire.joins.iter().flat_map(|item| item.joins()) {
                let (of, net, gate) = match join {
                    Join::Contacts(c) => (c.of, &c.net, false),
                    Join::Gate(g) => (g.of, &g.net, true),
                    _ => continue,
                };
                let def = &variant.thing(of.band).def;
                if !matches!(def, Def::Row(_)) {
                    continue;
                }
                let at = |id: Id| self.lines.at.get(&id).copied();
                let side = match (at(wire.track), at(of.band)) {
                    (Some((tf, t)), Some((bf, b))) if tf == bf => {
                        if t < b {
                            Side::Up
                        } else {
                            Side::Down
                        }
                    }
                    _ => continue,
                };
                let band = self.lines.band(of.band);
                let label = variant.thing(band).label.clone().unwrap_or_default();
                let Some(row) = self.placed.row(&label) else {
                    continue;
                };
                let (kinds, _) = super::kinds(def, net, gate);
                for contact in self.placed.select(row, kinds, net, of.half, None) {
                    let w = window(contact);
                    found.push(Escaping {
                        band: of.band,
                        side,
                        net: net.clone(),
                        layer: layer_of(contact).to_string(),
                        x0: w.x0,
                        x1: w.x1,
                    });
                }
            }
        }
        found
    }

    /// [`Expander::find_escaping`], found once.
    pub(super) fn find_escaping_once(&mut self) {
        if self.escaping.is_none() {
            self.escaping = Some(self.find_escaping());
        }
    }

    /// Whether another net's contact or gate strap crowds the one via that
    /// `lower` and `upper`, an aligned pair, would share: one that a wire
    /// takes from the upper join's row escaping down, or from the lower
    /// join's row escaping up, into the gap that the pair's escapes cross,
    /// on their layer, its window within twice the layer's least width and
    /// space of where the two windows overlap across; of those that
    /// [`Expander::find_escaping_once`] found.
    pub(super) fn crowded(&self, lower: &Taken, upper: &Taken) -> bool {
        let (w, v) = (window(lower.contact), window(upper.contact));
        let (x0, x1) = (w.x0.max(v.x0), w.x1.min(v.x1));
        let layer = layer_of(upper.contact);
        let reach = 2 * self.pitch(layer);
        self.escaping.iter().flatten().any(|e| {
            e.net != upper.net
                && e.layer == layer
                && ((e.band == upper.band && e.side == Side::Down)
                    || (e.band == lower.band && e.side == Side::Up))
                && e.x0 <= x1 + reach
                && e.x1 >= x0 - reach
        })
    }

    /// Whether an order of the diagram's holds wire `wire`'s run, so that
    /// the wire keeps one where its two joins alone would leave it none
    /// (`constructions::DIRECT`): the order of its track and another one of
    /// its frame whose wires on its layer stand above or below it, a
    /// `left_to_right` or a `top_to_bottom` that names the wire or its track, or a
    /// `mirror_y` about its track. The orders that a track keeps against the
    /// bands beyond it and their straps hold of a run where it has one; the
    /// two joins' escapes, from the rows on either side, stand between them.
    pub(super) fn run_ordered(&self, wire: Id) -> bool {
        let variant = self.variant;
        let track = variant.wire(wire).track;
        let names = |id: Id| id == wire || id == track;
        let tracks = variant.bound.iter().any(|b| match b {
            Bound::Tracks { wires, .. } => wires.iter().any(|(h, l, _)| *h == wire || *l == wire),
            _ => false,
        });
        let stated = variant.statements.iter().any(|s| match &s.kind {
            StatementKind::LeftToRight { items, .. } | StatementKind::TopToBottom { items, .. } => {
                items.iter().any(|&id| names(id))
            }
            _ => false,
        });
        let about = variant.frames.iter().any(|&f| {
            variant
                .frame(f)
                .symmetry
                .iter()
                .any(|s| s.about_track == Some(track))
        });
        tracks || stated || about
    }

    /// The escapes' layer's least width and space, in nm, 0 where the
    /// descriptor gives neither.
    pub(super) fn pitch(&self, layer: &str) -> i64 {
        self.pdk.min_widths.get(layer).copied().unwrap_or(0)
            + self.pdk.min_spaces.get(layer).copied().unwrap_or(0)
    }

    /// The bottom and top metal of an `ON_TRACK` or `FEET_ON_TRACK` pair's
    /// via slot `name`, which holds a via from its escapes' layer, or its
    /// feet's, up to its wire's layer whichever alternative or fallback the
    /// pair takes; or of a stepped via stack's (stepped.rs), its lower via's
    /// metals or its upper one's, which the stacked via spans.
    pub(super) fn slot_stack(&self, name: &str) -> Option<(String, String)> {
        self.opposing
            .iter()
            .find_map(|o| {
                if !lands_on_track(o.family) {
                    return None;
                }
                let matches = name == constructions::slot_name(&o.site, "upper_via")
                    || name == constructions::slot_name(&o.site, "lower_via");
                matches.then(|| (o.escape.clone(), o.wire.clone()))
            })
            .or_else(|| self.stepped_slot_stack(name))
    }

    /// Each pair of the runs made a site of the graph or its family's
    /// fallback, once `statements`, the layout's, are written (the module's
    /// documentation): the sites' images under the correspondences that the
    /// symmetry statements made, and of each fallback's join that one maps,
    /// its via paired with its image's, each name with its provenance.
    pub(super) fn constructions(&mut self, statements: &[Statement]) {
        let opposing = std::mem::take(&mut self.opposing);
        if opposing.is_empty() {
            return;
        }
        let orbits = Orbits::of(&opposing, &self.site_links);
        // The correspondences refused.
        let mut refused: BTreeSet<String> = BTreeSet::new();
        self.refuse_links(orbits.unlike(), &mut refused);
        let more = orbits.realigned(&self.site_links, self.aligned, &self.aligned_plain);
        if !more.is_empty() {
            self.aligned_more.extend(more);
            return;
        }
        self.refuse_links(orbits.bridges_apart(&self.site_links), &mut refused);
        let offered = self.offered(&orbits, statements);
        let mut made = self.construct(&orbits, &offered);
        self.image_sites(&orbits, &mut made);
        let links = std::mem::take(&mut self.site_links);
        self.pair_fallbacks(&orbits, &made, &links);
        self.refuse_pairing_none(&made, &links, refused);
        self.graph.sites.extend(made.sites.into_iter().flatten());
    }

    /// Refuses each of `refusals` at its statement's place, and adds its
    /// correspondence to `refused`.
    fn refuse_links(&mut self, refusals: Vec<Refusal>, refused: &mut BTreeSet<String>) {
        for refusal in refusals {
            refused.insert(refusal.correspondence);
            self.fail(refusal.range, refusal.message);
        }
    }
}

#[cfg(test)]
#[path = "opposing_tests.rs"]
mod tests;
