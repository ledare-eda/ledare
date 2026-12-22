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
//! run pairs two in the same brackets with a column (or neither in such
//! brackets), within the family's envelope when in brackets, and in no group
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

use std::collections::{BTreeMap, BTreeSet};

use constructions::{Access, Bindings};
use constructions_rust_proto::ledare::routing::construction::Intent;
use expansion_rust_proto::ledare::stick::Origin;
use graph_rust_proto::ledare::routing::correspondence::Transform;
use graph_rust_proto::ledare::routing::{self as graph, Pair, node};
use placed_rust_proto::ledare::rows::Contact;
use statements_rust_proto::ledare::{Statement, statement, two_cuts};
use stick_frontend::variant::{Bound, Cuts, Def, Id, Join, Released, Side, StatementKind};
use stick_frontend::{DeviceKind, PdkLayers, Span};

use super::{Expander, OriginPin, Taken, origin, origin_on_pin};
use crate::contacts::{layer_of, window};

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

/// What the statements ask of one via slot: whether any names it, the cuts
/// that any states of it, and the layers of its via stack on which
/// `no_end_pads` releases its end pads.
#[derive(Default, PartialEq, Eq)]
struct Asked {
    named: bool,
    cuts: BTreeSet<(bool, i32)>,
    no_end_pads: BTreeSet<String>,
}

/// What `statements`, the graph's orders, withins and distances in `named`,
/// ask of the slot `slot` on a via of net `net` whose stack spans `stack`.
fn asked(
    statements: &[Statement],
    named: &BTreeSet<&str>,
    slot: &str,
    net: &str,
    stack: &BTreeSet<String>,
) -> Asked {
    let mut found = Asked {
        named: named.contains(slot),
        ..Asked::default()
    };
    let has = |at: &[String]| at.iter().any(|a| a == slot);
    for s in statements {
        match &s.kind {
            Some(statement::Kind::SingleCuts(c)) if has(&c.at) => {
                found.named = true;
                found.cuts.insert((true, 0));
            }
            Some(statement::Kind::TwoCuts(t)) if has(&t.at) => {
                found.named = true;
                let along = t.along.as_known().unwrap_or(two_cuts::Axis::X) as i32;
                found.cuts.insert((false, along));
            }
            Some(statement::Kind::NoEndPads(r)) => {
                let hits = has(&r.at);
                if hits {
                    found.named = true;
                }
                if hits || r.at.is_empty() {
                    record_release(&mut found.no_end_pads, &r.nets, &r.layers, net, stack);
                }
            }
            Some(statement::Kind::Ordered(o)) if o.first == slot || o.second == slot => {
                found.named = true;
            }
            Some(statement::Kind::Sided(o)) if o.via == slot || o.other == slot => {
                found.named = true;
            }
            _ => {}
        }
    }
    found
}

/// Whether `statements` or an order of `graph` name both slots, `a` and
/// `b`, as two items.
fn ordered_apart(statements: &[Statement], graph: &graph::Graph, a: &str, b: &str) -> bool {
    let both = |x: &str, y: &str| (x == a && y == b) || (x == b && y == a);
    statements.iter().any(|s| match &s.kind {
        Some(statement::Kind::Ordered(o)) => both(&o.first, &o.second),
        Some(statement::Kind::Sided(o)) => both(&o.via, &o.other),
        _ => false,
    }) || graph
        .orders
        .iter()
        .any(|o| o.items.iter().any(|i| i == a) && o.items.iter().any(|i| i == b))
}

/// The id of a family's item whose name a construction gives it: an item of
/// the lower join's is `vl`, `el`, `al`, `jl` or `sl`, any other the upper
/// one's or both joins'.
fn lower_own(id: &str) -> bool {
    matches!(id, "vl" | "el" | "al" | "jl" | "sl")
}

/// What a construction's item `id` is, in the diagram's words.
fn item_words(id: &str) -> &'static str {
    match id {
        "v" => "the via that both joins share",
        "vu" => "the upper join's via",
        "vl" => "the lower join's via",
        "eu" => "the upper join's escape",
        "el" => "the lower join's escape",
        "au" => "the upper join's access",
        "al" => "the lower join's access",
        "turn" => "the turn of the reaching join's escape",
        "piece" => "the piece along the track",
        "group" => "the copper of the joins on the escapes' metal",
        "su" => "the upper foot's stub on the plates' metal",
        "sl" => "the lower foot's stub on the plates' metal",
        "w" => "the escapes' metal between the two joins",
        "ju" => "the turn of the upper join's escape",
        "jl" => "the turn of the lower join's escape",
        "bridge" => "the bridge on the wire's layer",
        _ => "an item",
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
    /// `left_of` or an `above` that names the wire or its track, or a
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
            StatementKind::LeftOf { a, b, .. } | StatementKind::Above { a, b, .. } => {
                names(*a) || names(*b)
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
        let n = opposing.len();
        let index: BTreeMap<&str, usize> = opposing
            .iter()
            .enumerate()
            .map(|(i, o)| (o.site.as_str(), i))
            .collect();
        // The orbits: the pairs that the links make each other's images.
        let mut parent: Vec<usize> = (0..n).collect();
        fn root(parent: &mut [usize], mut i: usize) -> usize {
            while parent[i] != i {
                parent[i] = parent[parent[i]];
                i = parent[i];
            }
            i
        }
        let mut mismatched = vec![false; n];
        // Of each two pairs that a correspondence links, the lesser first,
        // its transform and which of the lesser's joins maps onto which of
        // the other's, each by whether it is the upper one.
        type Ends = BTreeSet<(bool, bool)>;
        // Of two pairs of different families that a correspondence links,
        // the two and the statement's place.
        let mut mixed: Vec<((String, usize, usize), Span)> = Vec::new();
        // Of a `DIRECT` pair that a correspondence links onto a plain join's
        // node: the correspondence, pair, plain node, whether the upper join
        // was mapped, and the statement's place.
        struct DirectPlain {
            correspondence: String,
            pair: usize,
            plain: String,
            upper: bool,
            range: Span,
        }
        let mut direct_plain: Vec<DirectPlain> = Vec::new();
        let mut linked: BTreeMap<(String, usize, usize), (Transform, Ends)> = BTreeMap::new();
        let place = |p: &Mapped| {
            p.site
                .as_ref()
                .and_then(|e| index.get(e.site.as_str()).map(|&i| (i, e.upper)))
        };
        for link in &self.site_links {
            match (place(&link.a), place(&link.b)) {
                (Some((i, iu)), Some((j, ju))) => {
                    let (ri, rj) = (root(&mut parent, i), root(&mut parent, j));
                    parent[ri] = rj;
                    if opposing[i].family != opposing[j].family {
                        mismatched[i] = true;
                        mismatched[j] = true;
                        let key = (link.correspondence.clone(), i.min(j), i.max(j));
                        if !mixed.iter().any(|(k, _)| *k == key) {
                            mixed.push((key, link.range));
                        }
                    }
                    let ((i, iu), (j, ju)) = if i <= j {
                        ((i, iu), (j, ju))
                    } else {
                        ((j, ju), (i, iu))
                    };
                    let (_, ends) = linked
                        .entry((link.correspondence.clone(), i, j))
                        .or_insert_with(|| (link.transform, Ends::new()));
                    ends.insert((iu, ju));
                    if i == j {
                        ends.insert((ju, iu));
                    }
                }
                (Some((i, iu)), None) | (None, Some((i, iu))) => {
                    mismatched[i] = true;
                    let other = if place(&link.a).is_some() {
                        &link.b
                    } else {
                        &link.a
                    };
                    if opposing[i].family == constructions::DIRECT
                        && let Some(plain) = &other.node
                    {
                        let seen = direct_plain.iter().any(|d| {
                            d.correspondence == link.correspondence
                                && d.pair == i
                                && d.plain == *plain
                        });
                        if !seen {
                            direct_plain.push(DirectPlain {
                                correspondence: link.correspondence.clone(),
                                pair: i,
                                plain: plain.clone(),
                                upper: iu,
                                range: link.range,
                            });
                        }
                    }
                }
                (None, None) => {}
            }
        }
        // Each image once, by its correspondence and its two pairs, the
        // lesser first, with the transform: two pairs whose joins the
        // correspondence maps each onto the other's, both, as the transform
        // maps the rows. Of two that it links by one join alone, or against
        // the rows, neither is a site: what the statement maps of them is
        // their joins' vias, which their fallbacks pair (below).
        let mut images: BTreeMap<(String, usize, usize), Transform> = BTreeMap::new();
        for ((c, i, j), (t, ends)) in linked {
            let kept = !constructions::swaps_rows(t);
            let whole: Ends = [(true, kept), (false, !kept)].into();
            if ends == whole {
                images.insert((c, i, j), t);
            } else {
                mismatched[i] = true;
                mismatched[j] = true;
            }
        }
        let mut refused_correspondences: BTreeSet<String> = BTreeSet::new();
        // A wire that keeps its run and one that is its two joins'
        // construction whole join their pairs' joins by vias of which
        // neither can be the other's image: the one's land on the run, which
        // stands past them as far as the lowering chooses, and the other's
        // are a bridge's ends.
        for ((c, i, j), range) in &mixed {
            let (on_track, direct) = if opposing[*i].family == constructions::ON_TRACK {
                (&opposing[*i], &opposing[*j])
            } else {
                (&opposing[*j], &opposing[*i])
            };
            let message = format!(
                "{c} maps one of {} and one of {}, which {} joins, onto one of {} and one of \
                 {}, which {} joins, but {} keeps a run of its own on its track, as a \
                 statement names a via of its joins or an order holds it, where {} is the two \
                 joins alone and their construction whole: no via of the one is the image of \
                 one of the other, so state of both alike what keeps the one's run",
                on_track.upper.set,
                on_track.lower.set,
                on_track.words,
                direct.upper.set,
                direct.lower.set,
                direct.words,
                on_track.words,
                direct.words,
            );
            refused_correspondences.insert(c.clone());
            self.fail(*range, message);
        }
        // A two-join construction whole (`DIRECT`) taking its fallback joins
        // its vias by a bridge whose wire stands past both ends, whereas a
        // plain join's via (such as an aligned shared via) carries no such
        // overhang, so the lowering refuses pairing them.
        for d in &direct_plain {
            let o = &opposing[d.pair];
            let (mapped_set, other_set) = if d.upper {
                (&o.upper.set, &o.lower.set)
            } else {
                (&o.lower.set, &o.upper.set)
            };
            let message = format!(
                "{} maps one of {mapped_set}, which {} joins with one of {other_set}, onto \
                 {}, a plain join's via, where {} is the two joins alone and their \
                 construction whole (its fallback vias are a bridge's ends, whose wire stands \
                 past them): no via of {} is the image of {}, so keep a run on {} (for \
                 example with a `cuts` or an order on its track) or align both pairs alike",
                d.correspondence, o.words, d.plain, o.words, o.words, d.plain, o.words,
            );
            refused_correspondences.insert(d.correspondence.clone());
            self.fail(d.range, message);
        }
        // A correspondence gives a pair one image: two are no symmetry that
        // a site can state.
        let mut onto: BTreeMap<(String, usize), BTreeSet<usize>> = BTreeMap::new();
        for (c, i, j) in images.keys() {
            onto.entry((c.clone(), *i)).or_default().insert(*j);
            onto.entry((c.clone(), *j)).or_default().insert(*i);
        }
        for ((_, i), them) in &onto {
            if them.len() > 1 {
                mismatched[*i] = true;
            }
        }
        let roots: Vec<usize> = (0..n).map(|i| root(&mut parent, i)).collect();
        let mut orbit_mismatched: BTreeSet<usize> = BTreeSet::new();
        let mut orbit_opens: BTreeSet<usize> = BTreeSet::new();
        for (i, o) in opposing.iter().enumerate() {
            if mismatched[i] {
                orbit_mismatched.insert(roots[i]);
            }
            let opens = constructions::family(o.family)
                .is_ok_and(|f| constructions::opens(f, o.pitch, o.offset));
            if opens {
                orbit_opens.insert(roots[i]);
            }
        }
        let open = |i: usize| -> bool {
            orbit_opens.contains(&roots[i]) && !orbit_mismatched.contains(&roots[i])
        };
        // An aligned pair opened from its shared via opens with its whole
        // orbit or not at all: an aligned pair that a statement maps it onto,
        // which shares its via as no trigger of its own opens it, opens in
        // another pass; else, where its orbit can't open, it keeps its one
        // via in another pass, as its fallback's two vias would overlap.
        // The pass's other work is discarded (expand.rs, `expand_freeing`).
        let known = |site: &String| {
            self.aligned.promote.contains(site) || self.aligned.demote.contains(site)
        };
        let mut more = Aligned::default();
        for link in &self.site_links {
            for (p, q) in [(&link.a, &link.b), (&link.b, &link.a)] {
                let Some((i, _)) = place(p) else { continue };
                if !opposing[i].promoted || q.site.is_some() {
                    continue;
                }
                if let Some(Some(site)) = q.node.as_ref().and_then(|n| self.aligned_plain.get(n))
                    && !known(site)
                {
                    more.promote.insert(site.clone());
                }
            }
        }
        if more.promote.is_empty() {
            more.demote = (0..n)
                .filter(|&i| opposing[i].promoted && !open(i))
                .map(|i| opposing[i].site.clone())
                .filter(|site| !self.aligned.demote.contains(site))
                .collect();
        }
        if !more.is_empty() {
            self.aligned_more.extend(more);
            return;
        }
        // Two `DIRECT` fallbacks linked by one join alone (or against the
        // transform) can have bridge overhangs that do not map onto each
        // other under the correspondence's transform (`graph_rows.rs`).
        let direct_compatible = |i: usize, iu: bool, j: usize, ju: bool, t: Transform| -> bool {
            let reflects_x = matches!(t, Transform::MIRROR_X | Transform::HALF_TURN);
            let high = |k: usize, upper: bool| (opposing[k].offset > 0) == upper;
            opposing[i].wire == opposing[j].wire && high(j, ju) == (reflects_x ^ high(i, iu))
        };
        let mut direct_overhang: Vec<((String, usize, usize), Span)> = Vec::new();
        for link in &self.site_links {
            if let (Some((i, iu)), Some((j, ju))) = (place(&link.a), place(&link.b))
                && !open(i)
                && opposing[i].family == constructions::DIRECT
                && opposing[j].family == constructions::DIRECT
                && !direct_compatible(i, iu, j, ju, link.transform)
            {
                let key = (link.correspondence.clone(), i.min(j), i.max(j));
                if !direct_overhang.iter().any(|(k, _)| *k == key) {
                    direct_overhang.push((key, link.range));
                }
            }
        }
        for ((c, i, j), range) in &direct_overhang {
            let (a, b) = (&opposing[*i], &opposing[*j]);
            let message = format!(
                "{c} maps one of {} and one of {}, which {} joins, onto one of {} and one of \
                 {}, which {} joins, where both are two-join constructions whole taking their \
                 bridges, whose ends stand past their vias in directions that {c} does not map \
                 onto each other: keep a run on both (for example with a `cuts` or an order) or \
                 mirror both joins of the pairs alike",
                a.upper.set, a.lower.set, a.words, b.upper.set, b.lower.set, b.words,
            );
            refused_correspondences.insert(c.clone());
            self.fail(*range, message);
        }
        // What the statements ask of each pair's via slots, and the intents
        // that its orbit allows alike: each pair's, and its images' as the
        // transforms map them, until none changes.
        let named: BTreeSet<&str> = {
            let g = &self.graph;
            g.orders
                .iter()
                .flat_map(|o| o.items.iter())
                .chain(g.withins.iter().map(|w| &w.item))
                .chain(g.distances.iter().flat_map(|d| [&d.first, &d.second]))
                .map(String::as_str)
                .collect()
        };
        let mut vias_named = vec![false; n];
        let mut vias_distinct = vec![false; n];
        for (i, o) in opposing.iter().enumerate() {
            if !lands_on_track(o.family) {
                continue;
            }
            let (up, low) = (
                constructions::slot_name(&o.site, "upper_via"),
                constructions::slot_name(&o.site, "lower_via"),
            );
            let stack = self.stack_layers(&o.escape, &o.wire);
            let (u, l) = (
                asked(statements, &named, &up, &o.net, &stack),
                asked(statements, &named, &low, &o.net, &stack),
            );
            vias_named[i] = u.named || l.named;
            vias_distinct[i] = u.cuts.iter().any(|a| l.cuts.iter().any(|b| a != b))
                || u.no_end_pads != l.no_end_pads
                || ordered_apart(statements, &self.graph, &up, &low);
        }
        let mut allowed: Vec<Vec<Intent>> = opposing.iter().map(|o| o.allowed.clone()).collect();
        loop {
            let mut changed = false;
            for (&(_, i, j), &t) in &images {
                for (a, b) in [(i, j), (j, i)] {
                    let mapped: Vec<Intent> = allowed[b]
                        .iter()
                        .map(|&x| constructions::intent_under(t, x))
                        .collect();
                    let before = allowed[a].len();
                    allowed[a].retain(|x| mapped.contains(x));
                    changed |= allowed[a].len() != before;
                    for flags in [&mut vias_named, &mut vias_distinct] {
                        if flags[b] && !flags[a] {
                            flags[a] = true;
                            changed = true;
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }
        let mut sites: Vec<Option<graph::Site>> = vec![None; n];
        // Of each pair that takes its fallback, the via of its upper join
        // and of its lower one: each the via that its join's escape ends at.
        let mut fallbacks: Vec<Option<(String, String)>> = vec![None; n];
        for (i, o) in opposing.iter().enumerate() {
            let family = match constructions::family(o.family) {
                Ok(f) => f,
                Err(e) => {
                    self.fail(o.upper.range(), e);
                    continue;
                }
            };
            // The feet's family names the stubs' layer, the bottom plates'
            // metal, `plate`.
            let lower_layer = if o.family == constructions::FEET_ON_TRACK {
                "plate"
            } else {
                "escape"
            };
            let mut slots: Vec<(&str, &str)> = vec![
                ("upper_pin", &o.upper.pin),
                ("lower_pin", &o.lower.pin),
                (lower_layer, &o.escape),
                ("wire", &o.wire),
            ];
            if let Some((left, right)) = &o.track {
                slots.extend([
                    ("track_left", left.as_str()),
                    ("track_right", right.as_str()),
                ]);
            }
            let mut bindings = Bindings::new(&o.site, &o.net, &slots);
            bindings.accesses = o.accesses.clone();
            bindings.allowed = allowed[i].clone();
            bindings.vias_named = vias_named[i];
            bindings.vias_distinct = vias_distinct[i];
            self.constructions_made.push(o.site.clone());
            if open(i) {
                match constructions::site(family, &bindings) {
                    Ok(site) => {
                        self.site_origins(o, &site);
                        sites[i] = Some(site);
                    }
                    Err(e) => self.fail(o.upper.range(), e),
                }
                continue;
            }
            let upper_right = o.offset > 0;
            let items = match constructions::fallback(family, &bindings, upper_right) {
                Ok(items) => items,
                Err(e) => {
                    self.fail(o.upper.range(), e);
                    continue;
                }
            };
            let named_fallback = family
                .envelope
                .as_option()
                .map(|e| e.fallback_alternative.clone())
                .unwrap_or_default();
            let chosen = if upper_right {
                constructions::mapped(family, Transform::MIRROR_X, &named_fallback)
                    .map(|m| m.to.clone())
                    .unwrap_or(named_fallback)
            } else {
                named_fallback
            };
            self.fallback_origins(o, &chosen, &items);
            let mut vias: BTreeSet<&str> = BTreeSet::new();
            for node in &items.nodes {
                if let Some(node::Kind::Via(v)) = &node.kind {
                    self.vias.insert(v.name.clone());
                    vias.insert(&v.name);
                }
            }
            let escaped = |pin: &str| {
                items
                    .segments
                    .iter()
                    .find(|s| s.start == pin && vias.contains(s.end.as_str()))
                    .map(|s| s.end.clone())
            };
            let ends = escaped(&o.upper.pin).zip(escaped(&o.lower.pin));
            self.graph.nodes.extend(items.nodes);
            self.graph.segments.extend(items.segments);
            self.graph.accesses.extend(items.accesses);
            self.graph.copper_groups.extend(items.copper_groups);
            fallbacks[i] = ends;
        }
        for ((c, i, j), t) in images {
            let o = &opposing[i];
            let Ok(family) = constructions::family(o.family) else {
                continue;
            };
            if !open(i) {
                continue;
            }
            let done = if i == j {
                match sites[i].as_mut() {
                    Some(s) => constructions::self_image(family, t, &c, s),
                    None => continue,
                }
            } else {
                let (head, tail) = sites.split_at_mut(j);
                match (head[i].as_mut(), tail[0].as_mut()) {
                    (Some(a), Some(b)) => constructions::images(family, t, &c, a, b),
                    _ => continue,
                }
            };
            if let Err(e) = done {
                self.fail(o.upper.range(), e);
            }
        }
        // Fallbacks: each join that the correspondence maps paired by its
        // via with its image's, a pair's join's via or a plain join's node,
        // and nothing that it doesn't map. An `ON_TRACK` pair's via is its
        // slot, which the correspondence pairs already. Links refused above
        // for incompatible bridge overhangs emit no impossible pair.
        let links = std::mem::take(&mut self.site_links);
        for link in &links {
            match (place(&link.a), place(&link.b)) {
                (Some((i, iu)), Some((j, ju)))
                    if opposing[i].family != opposing[j].family
                        || (!open(i)
                            && opposing[i].family == constructions::DIRECT
                            && !direct_compatible(i, iu, j, ju, link.transform)) =>
                {
                    continue;
                }
                (Some((i, _)), None) | (None, Some((i, _)))
                    if opposing[i].family == constructions::DIRECT =>
                {
                    continue;
                }
                _ => {}
            }
            let via = |p: &Mapped| -> Option<Option<String>> {
                let Some(end) = &p.site else {
                    return Some(p.node.clone());
                };
                let &i = index.get(end.site.as_str())?;
                if open(i) {
                    return None;
                }
                let (upper, lower) = fallbacks[i].clone()?;
                Some(Some(if end.upper { upper } else { lower }))
            };
            let (Some(Some(first)), Some(Some(second))) = (via(&link.a), via(&link.b)) else {
                continue;
            };
            let Some(correspondence) = self
                .graph
                .correspondences
                .iter_mut()
                .find(|x| x.name == link.correspondence)
            else {
                continue;
            };
            let paired = correspondence.pairs.iter().any(|q| {
                (q.first == first && q.second == second) || (q.first == second && q.second == first)
            });
            if !paired {
                correspondence.pairs.push(Pair {
                    first,
                    second,
                    ..Default::default()
                });
            }
        }
        // A correspondence that pairs no node, nor any site with its image:
        // what it maps is joins of no node, on their contacts' own metal.
        let mut refused: BTreeSet<&str> =
            refused_correspondences.iter().map(String::as_str).collect();
        for link in &links {
            let imaged = sites.iter().flatten().any(|s| {
                s.images
                    .iter()
                    .any(|x| x.correspondence == link.correspondence)
            });
            let empty = self
                .graph
                .correspondences
                .iter()
                .any(|x| x.name == link.correspondence && x.pairs.is_empty());
            if empty && !imaged && refused.insert(&link.correspondence) {
                let message = format!(
                    "{} maps joins of two rows' pairs, but of none of them a node that the graph \
                     pairs with its image: a join that it maps onto one of no via, on its \
                     contact's own metal, pairs nothing",
                    link.correspondence
                );
                self.fail(link.range, message);
            }
        }
        self.graph.sites.extend(sites.into_iter().flatten());
    }

    /// The provenance of `site`, of pair `o`: its name and its slots, and
    /// each item of each of its alternatives, each at the join whose it is.
    fn site_origins(&mut self, o: &Opposing, site: &graph::Site) {
        let what = |words: &str| {
            format!(
                "{words} of {}'s construction of one of {} and one of {}",
                o.words, o.upper.set, o.lower.set
            )
        };
        let mut found: Vec<Origin> = vec![origin(
            &site.name,
            o.upper.range(),
            what("the choice of how the two joins join"),
        )];
        for slot in &site.slots {
            let lower = slot.ends_with(".lower_via");
            let range = if lower {
                o.lower.range()
            } else {
                o.upper.range()
            };
            let pin = if lower {
                o.lower.origin_pin.clone()
            } else {
                o.upper.origin_pin.clone()
            };
            let words = if lower {
                "the via that the lower join lands on"
            } else {
                "the via that the upper join lands on"
            };
            found.push(origin_on_pin(slot, range, what(words), pin));
        }
        for alternative in &site.alternatives {
            let prefix = format!("{}.{}.", site.name, alternative.name);
            let names = alternative
                .nodes
                .iter()
                .map(|n| match &n.kind {
                    Some(node::Kind::Via(v)) => (v.name.as_str(), true),
                    Some(node::Kind::Junction(j)) => (j.name.as_str(), false),
                    Some(node::Kind::Pin(p)) => (p.name.as_str(), false),
                    Some(node::Kind::Boundary(b)) => (b.name.as_str(), false),
                    None => ("", false),
                })
                .chain(
                    alternative
                        .segments
                        .iter()
                        .map(|s| (s.name.as_str(), false)),
                )
                .chain(
                    alternative
                        .accesses
                        .iter()
                        .map(|a| (a.name.as_str(), false)),
                )
                .chain(
                    alternative
                        .copper_groups
                        .iter()
                        .map(|g| (g.name.as_str(), false)),
                );
            for (name, is_via) in names {
                let id = name.strip_prefix(&prefix).unwrap_or(name);
                let is_lower = lower_own(id);
                let range = if is_lower {
                    o.lower.range()
                } else {
                    o.upper.range()
                };
                let pin = if !is_via {
                    OriginPin::default()
                } else if is_lower {
                    o.lower.origin_pin.clone()
                } else {
                    o.upper.origin_pin.clone()
                };
                let words = format!(
                    "{}, if the lowering joins them {}",
                    item_words(id),
                    alternative.name
                );
                found.push(origin_on_pin(name, range, what(&words), pin));
            }
        }
        self.site_provenance.extend(found);
    }

    /// The provenance of the fallback `chosen` of pair `o`, its `items`.
    fn fallback_origins(&mut self, o: &Opposing, chosen: &str, items: &constructions::Items) {
        let site = &o.site;
        let names = items
            .nodes
            .iter()
            .map(|n| match &n.kind {
                Some(node::Kind::Via(v)) => (v.name.clone(), true),
                Some(node::Kind::Junction(j)) => (j.name.clone(), false),
                Some(node::Kind::Pin(p)) => (p.name.clone(), false),
                Some(node::Kind::Boundary(b)) => (b.name.clone(), false),
                None => (String::new(), false),
            })
            .chain(items.segments.iter().map(|s| (s.name.clone(), false)))
            .chain(items.accesses.iter().map(|a| (a.name.clone(), false)))
            .chain(items.copper_groups.iter().map(|g| (g.name.clone(), false)))
            .collect::<Vec<_>>();
        for (name, is_via) in names {
            let rest = name.strip_prefix(&format!("{site}.")).unwrap_or(&name);
            let id = match rest {
                "upper_via" => "vu",
                "lower_via" => "vl",
                other => other,
            };
            let is_lower = lower_own(id);
            let range = if is_lower {
                o.lower.range()
            } else {
                o.upper.range()
            };
            let pin = if !is_via {
                OriginPin::default()
            } else if is_lower {
                o.lower.origin_pin.clone()
            } else {
                o.upper.origin_pin.clone()
            };
            let what = format!(
                "{} of {}'s construction {chosen} of one of {} and one of {}, as they stand too \
                 far apart across for another",
                item_words(id),
                o.words,
                o.upper.set,
                o.lower.set
            );
            self.site_provenance
                .push(origin_on_pin(&name, range, what, pin));
        }
    }
}

#[cfg(test)]
#[path = "opposing_tests.rs"]
mod tests;
