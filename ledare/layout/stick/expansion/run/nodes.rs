// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a run makes at each contact that it takes ([`ContactNode`]): of one
//! that escapes to the wire's track, its via there; of one that the run lands
//! on where it stands, its pin or a via at it; of a foot, the via beyond its
//! row's bound; and what a symmetry statement's points are of them.

use std::collections::{BTreeMap, BTreeSet};

use placed_rust_proto::ledare::rows::contact::Kind;
use stick_frontend::Span;
use stick_frontend::variant::{Id, Line, Place, Point, Set, Side};

use super::super::feet::FootVia;
use super::super::opposing::SiteEnd;
use super::super::{checked_continuable_strip, symmetry, taken_window};
use super::{Expander, Flush, Plan, Run, Stop, Taken};
use crate::contacts::layer_of;

/// What a run makes at a contact that it takes: nothing of one that is
/// refused.
#[derive(Clone, Default)]
pub(super) struct ContactNode {
    /// The run's stop there, unless its node is another's or a construction's.
    pub stop: Option<Stop>,
    /// Of a contact that escapes to a track, the via that its escape ends at:
    /// its stop, the one that it shares, or its construction's slot; and of a
    /// foot, the one that it shares or its construction's slot.
    pub via: Option<String>,
}

impl ContactNode {
    /// The contact's node on the run: its stop, or its via, a paired join's
    /// its construction's slot.
    pub fn node(&self) -> Option<&String> {
        self.stop.as_ref().map(|s| &s.node).or(self.via.as_ref())
    }

    /// That of a contact with no escape, whose node is the run's stop `stop`.
    fn of_stop(stop: Stop) -> Self {
        Self {
            stop: Some(stop),
            via: None,
        }
    }

    /// That of a contact whose via, `via`, is no stop of its own.
    fn of_via(via: Option<String>) -> Self {
        Self { stop: None, via }
    }
}

/// The joins that share a stop's node, beside the one that made it, by the
/// node (`Stop::node`): the names of their contacts and their places (aligned
/// opposite-row vias, shared capacitor-foot vias, duplicate axis-contact
/// joins, and strap rail-landing join spans).
#[derive(Default)]
pub(super) struct Sharers {
    by_node: BTreeMap<String, (Vec<String>, Vec<Span>)>,
}

impl Sharers {
    /// Adds the join of `t`, a contact, to those of `node`.
    fn add(&mut self, node: &str, t: &Taken) {
        let (keys, ranges) = self.by_node.entry(node.to_string()).or_default();
        keys.push(t.contact.name.clone());
        ranges.push(t.range);
    }

    /// Adds the join at `range`, of no contact, to those of `node`.
    pub fn add_place(&mut self, node: &str, range: Span) {
        let (_, ranges) = self.by_node.entry(node.to_string()).or_default();
        ranges.push(range);
    }

    /// The place of every join that `stop` is of (`Made::stop_ranges`).
    pub fn ranges(&self, stop: &Stop) -> Vec<Span> {
        let mut ranges = vec![stop.range];
        if let Some((_, extra)) = self.by_node.get(&stop.node) {
            for &r in extra {
                if !ranges.contains(&r) {
                    ranges.push(r);
                }
            }
        }
        ranges
    }

    /// The key of every join that `stop` is of (`Made::stop_keys`).
    pub fn keys(&self, stop: &Stop) -> Vec<String> {
        let mut keys = vec![stop.key.clone()];
        if let Some((extra, _)) = self.by_node.get(&stop.node) {
            for k in extra {
                if !k.is_empty() && !keys.contains(k) {
                    keys.push(k.clone());
                }
            }
        }
        keys
    }
}

/// The column that rises from a contact.
struct Rise {
    column: Id,
    /// Its station there.
    station: String,
    /// The layer it rises to.
    layer: String,
    /// It, in the diagram's words.
    words: String,
    /// Whether it is on the pin's own layer, so that it stands on the pin: its
    /// station is the pin, which the contact's own would be.
    flush: bool,
}

/// A join refused, with what is wrong with it, unless that is said already.
struct Refused(Option<String>);

impl From<String> for Refused {
    fn from(message: String) -> Self {
        Self(Some(message))
    }
}

impl Expander<'_> {
    /// What the run of `plan` makes at each contact that it takes, by the
    /// contact's index, with the joins that share a node of another in
    /// `sharers`; `None` where the run is refused.
    pub(super) fn contact_nodes(
        &mut self,
        plan: &Plan,
        sharers: &mut Sharers,
    ) -> Option<Vec<ContactNode>> {
        let count = plan.takes.taken.len();
        let mut nodes = vec![ContactNode::default(); count];
        // The joins refused, by their places' starts, so that each is refused
        // once.
        let mut refused: BTreeSet<u32> = BTreeSet::new();
        // Each contact that shares the via of one facing it comes after it.
        let order: Vec<usize> = (0..count)
            .filter(|k| !plan.shared.contains_key(k))
            .chain(plan.shared.keys().copied())
            .collect();
        for k in order {
            nodes[k] = self.contact_node(plan, k, &nodes, &mut refused, sharers)?;
        }
        // The second occurrence of a contact on the frame's axis shares the
        // first's node.
        for (t, u) in &plan.takes.twice {
            if let Some(node) = nodes[*u].node() {
                sharers.add(node, t);
            }
        }
        Some(nodes)
    }

    /// What the run makes at contact `k`, `nodes` those of the contacts before
    /// it; `None` where the run is refused.
    fn contact_node(
        &mut self,
        plan: &Plan,
        k: usize,
        nodes: &[ContactNode],
        refused: &mut BTreeSet<u32>,
        sharers: &mut Sharers,
    ) -> Option<ContactNode> {
        let run = plan.takes.run;
        let t = &plan.takes.taken[k];
        let rise = match plan.rises.first.get(&k) {
            Some(&via) => Some(self.rise(run, t, via)?),
            None => None,
        };
        let rise = rise.as_ref();
        let continued = match self.continued(run, t, rise) {
            Ok(continued) => continued,
            Err(message) => {
                refused.insert(t.range.start);
                self.fail(t.range, message);
                return Some(ContactNode::default());
            }
        };
        if !continued && !rise.is_some_and(|r| r.flush) {
            self.pin(t);
        }
        self.rise_too(plan, k, rise);
        let made = if t.side.is_some() {
            self.escaping_node(plan, k, nodes, rise, sharers)
        } else if refused.contains(&t.range.start) {
            Ok(ContactNode::default())
        } else {
            self.standing_node(plan, k, rise, continued, sharers)
        };
        Some(made.unwrap_or_else(|Refused(message)| {
            if refused.insert(t.range.start)
                && let Some(message) = message
            {
                self.fail(t.range, message);
            }
            ContactNode::default()
        }))
    }

    /// The column that rises from `t`, a contact of `run`, through `via`.
    /// `resolve` refuses a column over a set that is below its run's
    /// layer, and on it but over a row of cells' pins.
    fn rise(&mut self, run: &Run, t: &Taken, via: Id) -> Option<Rise> {
        let (column, _, layer) = self.column_of(via);
        let station = self.station_name(column, run.line)?;
        self.made.insert(station.clone());
        Some(Rise {
            column,
            station,
            words: self.variant.name(column),
            flush: self.metal(&layer) == self.metal(layer_of(t.contact)),
            layer,
        })
    }

    /// Whether `run` continues the rail pin that `t` is, a column rising from
    /// it as `rise` says; or why it doesn't as `t`'s join asks. Explicit
    /// `continues = True` validates against checked `continuable` offers (or
    /// legacy rail pins); checked sites never auto-continue without
    /// `continues = True`, while unmigrated legacy horizontal rail pins
    /// preserve existing automatic continuation until retirement.
    fn continued(&self, run: &Run, t: &Taken, rise: Option<&Rise>) -> Result<bool, String> {
        let contact = &t.contact.name;
        let layer = layer_of(t.contact);
        let words = &run.words;
        let top = self.metal(&run.layer);
        let same_layer = top.is_some() && top == self.metal(layer);
        let legacy_rail = !t.contact.checked_site && t.contact.kind.as_known() == Some(Kind::RAIL);
        if !t.continues {
            return Ok(t.side.is_none()
                && legacy_rail
                && !t.contact.upright
                && rise.is_none()
                && same_layer);
        }
        let offer_upright = if t.contact.checked_site {
            let Some((_, upright)) = checked_continuable_strip(t.contact) else {
                return Err(format!(
                    "{} requests `continues = True` on {contact}, which does not offer a \
                     `continuable` strip",
                    t.set
                ));
            };
            upright
        } else if legacy_rail {
            t.contact.upright
        } else {
            return Err(format!(
                "{} requests `continues = True` on {contact}, which is not a continuable rail pin",
                t.set
            ));
        };
        if t.side.is_some() || !same_layer {
            return Err(format!(
                "{} requests `continues = True` on {contact} (layer {layer}), which does not \
                 match {words}'s layer {}",
                t.set, run.layer
            ));
        }
        match (offer_upright, rise) {
            (true, Some(rise)) if rise.flush => Ok(false),
            (true, Some(_)) => Err(format!(
                "{} requests `continues = True` on {contact}, which offers a vertical \
                 continuation on {layer}, but the rising column is not on {layer}",
                t.set
            )),
            (true, None) => Err(format!(
                "{} requests `continues = True` on {contact}, which offers a vertical \
                 continuation on {layer}, not a horizontal one on {words}: use a flush column on \
                 {layer} in brackets with it or a vertical strap between rows",
                t.set
            )),
            (false, Some(_)) => Err(format!(
                "{} requests `continues = True` on {contact}, which offers a horizontal \
                 continuation on {layer}, so a column cannot rise directly from the pin: \
                 continue it horizontally on {words} and join the column at another stop",
                t.set
            )),
            (false, None) => Ok(true),
        }
    }

    /// Stands every other column over contact `k` than `rise` on its pin too,
    /// its station a pin of its own on the contact, joined to the others by
    /// the pin's metal, where it and `rise` are on the pin's layer: a via at
    /// the pin rises to one column alone.
    fn rise_too(&mut self, plan: &Plan, k: usize, rise: Option<&Rise>) {
        let t = &plan.takes.taken[k];
        let layer = layer_of(t.contact);
        for &via in plan.rises.also.get(&k).into_iter().flatten() {
            let (column, _, column_layer) = self.column_of(via);
            let Some(station) = self.station_name(column, plan.takes.run.line) else {
                continue;
            };
            self.made.insert(station.clone());
            if rise.is_some_and(|r| r.flush) && self.metal(&column_layer) == self.metal(layer) {
                self.flush_station(column, &station, t);
                continue;
            }
            let first = rise.map_or("", |r| &r.words);
            self.fail(
                self.variant.thing(via).range,
                format!(
                    "{} stands over {}, one of {}, as {first} does, but a via at a contact rises \
                     to one column alone, and only on the pin's own layer, {layer}, does each of \
                     two stand on the pin: join it to {first}, or put both on {layer}",
                    self.variant.name(column),
                    t.contact.name,
                    t.set
                ),
            );
        }
    }

    /// Makes `station`, where `column` stands on `t`'s pin on its own metal,
    /// a pin of the graph's on the contact ([`Expander::station_pin`]), and
    /// keeps it among the columns' stations on pins ([`Flush`]). Whether it
    /// made it.
    fn flush_station(&mut self, column: Id, station: &str, t: &Taken) -> bool {
        let layer = self.variant.column(column).layer.clone();
        let what = format!(
            "the pin of {} on one of {}, which it stands on on its own metal, {layer}",
            self.variant.name(column),
            t.set
        );
        if !self.station_pin(station, t.contact, t.range, what) {
            return false;
        }
        self.flush_stations
            .insert(station.to_string(), t.contact.name.clone());
        let checked_offer = checked_continuable_strip(t.contact);
        let (upright, checked_strip) = if t.contact.checked_site {
            if t.continues {
                match checked_offer {
                    Some((strip, true)) => (true, Some(strip)),
                    _ => (false, None),
                }
            } else {
                (false, None)
            }
        } else {
            (
                t.contact.kind.as_known() == Some(Kind::RAIL) && t.contact.upright,
                None,
            )
        };
        self.flush.push(Flush {
            column,
            station: station.to_string(),
            contact: t.contact.name.clone(),
            window: taken_window(t),
            set: t.set.clone(),
            upright,
            explicit_continues: t.continues,
            checked_strip,
            range: t.range,
        });
        true
    }

    /// Makes `slots`, a construction's that join `t`, vias of the join's,
    /// which its `cuts` names, whatever the lowering chooses.
    fn take_slots(&mut self, t: &Taken, slots: impl IntoIterator<Item = String>) {
        for slot in slots {
            self.vias.insert(slot.clone());
            self.join_vias.entry(t.range).or_default().push(slot);
        }
    }

    /// What the run makes at contact `k`, which escapes from its row to the
    /// wire's track: its via there, up to the wire's layer or to that of the
    /// column that rises from it, `rise`; the one that it shares; or its
    /// construction's.
    fn escaping_node(
        &mut self,
        plan: &Plan,
        k: usize,
        nodes: &[ContactNode],
        rise: Option<&Rise>,
        sharers: &mut Sharers,
    ) -> Result<ContactNode, Refused> {
        let run = plan.takes.run;
        let t = &plan.takes.taken[k];
        let layer = layer_of(t.contact);
        let top = self.metal(&run.layer);
        if top.is_none_or(|top| Some(top) <= self.metal(layer)) {
            return Err(Refused::from(format!(
                "{} escape on {layer} to a via up to the wire's layer, which {} isn't above",
                t.set, run.layer
            )));
        }
        if let Some(&u) = plan.shared.get(&k) {
            // The via that it shares is its join's too, which the
            // join's `cuts` names.
            let via = nodes[u].via.clone();
            if let Some(via) = &via {
                self.join_vias.entry(t.range).or_default().push(via.clone());
                sharers.add(via, t);
            }
            return Ok(ContactNode::of_via(via));
        }
        // A stepped via stack's join lands on its upper via, its
        // construction's, which the join's `cuts` names with its
        // lower one.
        if let Some(s) = plan.stack_of(k) {
            let (low, high) = (plan.stacks[s].low_via(), plan.stacks[s].high_via());
            self.take_slots(t, [low, high.clone()]);
            return Ok(ContactNode::of_via(Some(high)));
        }
        // A paired join's via is its construction's, whatever the
        // lowering chooses: its slot, which the join's `cuts` names.
        if plan.pairs.of(k).is_some() {
            let slot = plan.pairs.slot_of(k);
            self.take_slots(t, slot.clone());
            return Ok(ContactNode::of_via(slot));
        }
        let (via, via_top) = match rise {
            Some(rise) => (rise.station.clone(), &rise.layer),
            None => (format!("{}/{}.via", run.name, t.contact.name), &run.layer),
        };
        if !self.claim(&via, t.range) {
            return Ok(ContactNode::default());
        }
        let what = escaping_via_words(plan, k, rise);
        let kind = self.via(&via, layer, via_top, None);
        let pin = self.origin_pin(t);
        self.node_on_pin(kind, &via, t.range, what, pin);
        Ok(ContactNode {
            stop: Some(Stop::at(via.clone(), t)),
            via: Some(via),
        })
    }

    /// What the run makes at contact `k`, a terminal or a pin that it lands on
    /// where it stands, `continued` where it continues it, a rail pin: on the
    /// run's own metal, the contact's pin, or under a column that rises from
    /// it, `rise`, on the pin's layer, the column's station; else a via up
    /// from its metal; and of a foot, what [`Expander::foot_node`] makes.
    fn standing_node(
        &mut self,
        plan: &Plan,
        k: usize,
        rise: Option<&Rise>,
        continued: bool,
        sharers: &mut Sharers,
    ) -> Result<ContactNode, Refused> {
        let run = plan.takes.run;
        let words = &run.words;
        let t = &plan.takes.taken[k];
        let contact = &t.contact.name;
        let layer = layer_of(t.contact);
        let (Some(top), Some(bottom)) = (self.metal(&run.layer), self.metal(layer)) else {
            return Err(format!("{} are on {layer}, no metal", t.set).into());
        };
        // `resolve` refuses a strap above m1 over a transistor's contacts.
        // A column over an odd number of them rises from a via on the
        // middle one, which the placed fingers decide.
        if t.transistor && rise.is_some() {
            return Err(Refused::from(format!(
                "a column stands over {}, which {words} takes on {layer}, and they are odd in \
                 number as placed, so it would rise from a via on the middle one, and no via \
                 stands on a transistor's contact, as its pad is wider than its window: a wire \
                 on a track takes them, with the column in brackets with them",
                t.set
            )));
        }
        // Up from the pin's metal, never down to it (the module `run`'s
        // documentation): the front end reads a landing so.
        if top < bottom {
            return Err(Refused::from(format!(
                "{} are on {layer}, above the layer of {words}, {}, which a via from their metal \
                 up to it can't reach",
                t.set, run.layer
            )));
        }
        if let Some(legs) = t.foot {
            return self.foot_node(plan, k, legs, sharers);
        }
        if top == bottom && rise.is_none() {
            return Ok(ContactNode::of_stop(Stop {
                rail: continued.then_some(k),
                lands: Some(t.band),
                pin: true,
                ..Stop::at(contact.clone(), t)
            }));
        }
        // A column on the pin's own layer, the run's, stands on the
        // pin, its station the pin itself, which the run stops on.
        if let Some(rise) = rise.filter(|r| r.flush) {
            if !self.flush_station(rise.column, &rise.station, t) {
                return Ok(ContactNode::default());
            }
            return Ok(ContactNode::of_stop(Stop {
                lands: Some(t.band),
                pin: true,
                ..Stop::at(rise.station.clone(), t)
            }));
        }
        let (via, via_top, what) = match rise {
            Some(rise) => (
                rise.station.clone(),
                &rise.layer,
                format!(
                    "the via of {words} on the middle one of {}, which {} rises from",
                    t.set, rise.words
                ),
            ),
            None => (
                format!("{}/{contact}.via", run.name),
                &run.layer,
                format!("the via of {words} on one of {}", t.set),
            ),
        };
        if !self.claim(&via, t.range) {
            return Ok(ContactNode::default());
        }
        let kind = self.via(&via, layer, via_top, Some(contact));
        let pin = self.origin_pin(t);
        self.node_on_pin(kind, &via, t.range, what, pin);
        Ok(ContactNode::of_stop(Stop {
            lands: (top == bottom).then_some(t.band),
            ..Stop::at(via, t)
        }))
    }

    /// What the run makes at contact `k`, a row of capacitor units' foot, its
    /// row's legs leaving on `legs`' side: a stub on its metal to a via beyond
    /// the row's bound, which an order holds there, never a via at the foot
    /// ([`Expander::foot`]).
    fn foot_node(
        &mut self,
        plan: &Plan,
        k: usize,
        legs: Side,
        sharers: &mut Sharers,
    ) -> Result<ContactNode, Refused> {
        let run = plan.takes.run;
        let t = &plan.takes.taken[k];
        let group = plan.takes.group_of(t);
        // A paired foot's via is its construction's, whatever
        // the lowering chooses: its slot, which an order holds
        // beyond the row's bound and the join's `cuts` names.
        if plan.pairs.of(k).is_some() {
            let slot = plan.pairs.slot_of(k);
            if let Some(slot) = &slot {
                self.foot_sited(run, t, slot, legs, group);
            }
            self.take_slots(t, slot.clone());
            return Ok(ContactNode::of_via(slot));
        }
        let base = format!("{}/{}", run.name, t.contact.name);
        match self.foot(run, t, &base, legs, group) {
            None => Err(Refused(None)),
            // An aligned foot of another row's via, which is no
            // stop of its own, as a shared contact's isn't.
            Some(FootVia::Shared(via)) => {
                sharers.add(&via, t);
                Ok(ContactNode::of_via(Some(via)))
            }
            Some(FootVia::New(via)) => Ok(ContactNode::of_stop(Stop::at(via, t))),
        }
    }

    /// Records what each join makes of each contact of its set, a point of the
    /// symmetry statements: its via, of `nodes`, or none where its node is its
    /// pin on its own metal, which the rows place. A wire's join is a point of
    /// its track; a strap's, which takes no track, is its row's own, and where
    /// it names a whole row with halves, each half's.
    pub(super) fn make_points(&mut self, plan: &Plan, nodes: &[ContactNode]) {
        for (t, k) in plan.takes.occurrences() {
            let node = nodes[k].node().filter(|n| self.vias.contains(*n)).cloned();
            if let Some(via) = &node
                && t.range != plan.takes.taken[k].range
            {
                // The via of a contact that another join takes too is its
                // join's, which the join's `cuts` names.
                self.join_vias.entry(t.range).or_default().push(via.clone());
            }
            for (line, of) in self.points_of(plan.takes.run.track, t) {
                let point = Point {
                    line: Line::Line(line),
                    place: Place::Set(Set {
                        of,
                        net: t.net.clone(),
                        gate: t.gate,
                    }),
                };
                let mut landed = symmetry::landed(node.clone(), t.contact);
                landed.site = site_end(plan, k);
                self.made_point(point, landed, t.key, t.filtered);
            }
        }
    }
}

/// What the via of contact `k` is, which escapes to its wire's track, a column
/// rising from it as `rise` says.
fn escaping_via_words(plan: &Plan, k: usize, rise: Option<&Rise>) -> String {
    let words = &plan.takes.run.words;
    let set = &plan.takes.taken[k].set;
    if let Some(rise) = rise {
        let part = if plan.rises.parted.contains(&k) {
            "the part of "
        } else {
            ""
        };
        let over = (plan.rises.first)
            .get(&k)
            .and_then(|&via| plan.spines.axis_set(via))
            .unwrap_or(set);
        return format!(
            "the via of {words} over the middle one of {part}{over}, which {} rises from",
            rise.words
        );
    }
    match plan.shared.iter().find(|&(_, &u)| u == k) {
        Some((&lower, _)) => format!(
            "the via of {words} over one of {set} and the one of {} that faces it",
            plan.takes.taken[lower].set
        ),
        None => format!("the via of {words} over one of {set}"),
    }
}

/// Which of a construction's joins contact `k` is, if one joins it, which a
/// symmetry statement's images make an orbit of (opposing.rs).
fn site_end(plan: &Plan, k: usize) -> Option<SiteEnd> {
    if let Some(s) = plan.stack_of(k) {
        return Some(SiteEnd {
            site: plan.stacks[s].site.clone(),
            upper: plan.takes.taken[k].side == Some(Side::Down),
        });
    }
    let (p, upper) = plan.pairs.of(k)?;
    Some(SiteEnd {
        site: plan.pairs.all[p].site.clone()?,
        upper,
    })
}
