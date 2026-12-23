// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A row of capacitor units' feet, the ends of its units' legs, that a wire
//! of a track in the channel on the row's legs' side takes (stick_format.md,
//! "Passive rows"; proposals/done/frame_fill.md, "Joining it"): the one wire of
//! a passive row's own frame that takes the row's terminals, as the front
//! end holds it.
//!
//! The run leaves each foot by a stub on its own metal, the bottom plates',
//! from the foot to a via onto the wire's layer, which is the run's stop
//! there, as a script's stub is drawn ([`Expander::foot`]); never by a via
//! at the foot, whose pad would stand within the plate's space of its own
//! plate. The channel's order holds the track by its first piece with its
//! pads left out (`own`), which holds nothing of where a via's pad stands,
//! so each foot's via gets an order of its own, of two items, the row's
//! bound and the via, the via below the bound where the legs leave down
//! and above it where they leave up, with their pads, on every layer
//! ([`Expander::feet_orders`]), beside the channel's ordinary order, as a
//! script states `top_to_bottom(bound(row), track)` of each piece. It holds a via
//! on a track farther out in the channel too. So does every other via on
//! the wire's metal whose stack takes the plates' metal, a column's where it
//! joins the wire, beside the row's end, on that metal alone, where nothing
//! holds it across: the column's order against the row's end, by its piece
//! alone, holds its pad no more than the track's does, and a script's order
//! of the piece that ends at the via holds it. Two rows' feet that one wire
//! takes, each facing the other across the channel, aligned, share one via,
//! each with its stub and its order. The graph is then held to the
//! rule that a script's is held to after its run, the crate `unit_feet`'s
//! ([`Expander::hold_feet`]), which none of these should fail.
//!
//! Two that the run pairs instead, facing each other apart within the
//! envelope or aligned where a trigger opens them (run/pairs.rs), are a
//! construction of the catalogue's `facing_feet_on_track` (opposing.rs),
//! whose stubs and vias the lowering chooses: each foot's via is its slot,
//! which its order holds beyond its row's bound as a via of its own
//! ([`Expander::foot_sited`]), a reach's stub turning along the row only
//! where the foot's capacitor and net allow ([`Expander::feet_allowed`]).

use std::collections::{BTreeMap, BTreeSet};

use constructions_rust_proto::ledare::routing::construction::Intent;

use graph_rust_proto::ledare::routing::spatial_order::Direction;
use graph_rust_proto::ledare::routing::{node, segment};
use placed_rust_proto::ledare::rows::contact::Kind;
use placed_rust_proto::ledare::rows::object::Role;
use stick_frontend::Span;
use stick_frontend::variant::{Def, Id, Side};

use super::run::{Part, Run};
use super::{Expander, Taken};
use crate::contacts::{layer_of, window};

/// A foot's via that a run made beyond its row's bound, or shares with an
/// aligned foot of another row that the same wire takes between the same
/// two columns: the via, the row's band, the run's track and its wire, the
/// group of the run's stops between two columns that the foot stands in,
/// and the run's item, brackets that hold a column, that it stands in, if
/// it does, the side that the row's legs leave from, the join's place, the foot's
/// set in the diagram's words, and the foot's window across and its metal,
/// the plates'.
pub(crate) struct Made {
    via: String,
    band: Id,
    track: Id,
    wire: Option<Id>,
    group: Option<usize>,
    bracket: Option<usize>,
    legs: Side,
    range: Span,
    set: String,
    window: (i64, i64),
    layer: String,
    /// Whether its via is a slot of a construction of two facing feet,
    /// which no other foot shares.
    sited: bool,
}

/// Where a via stands from a row of units' bound, whose legs leave on
/// `legs`' side.
fn beyond(legs: Side) -> &'static str {
    match legs {
        Side::Down => "below",
        Side::Up => "above",
    }
}

/// The item `item` of `run` where it is brackets that hold a column; `None`
/// of a join written alone or of brackets of sets alone.
pub(super) fn bracket_with_column(run: &Run, item: usize) -> Option<usize> {
    let (bracket, parts) = run.items.get(item)?;
    (*bracket && parts.iter().any(|p| matches!(p, Part::Column(_)))).then_some(item)
}

/// A foot's node on its wire's run: its via, a stop of the run, or the via
/// of an aligned foot of another row that it shares, which is none.
pub(super) enum FootVia {
    New(String),
    Shared(String),
}

impl Expander<'_> {
    /// Leaves `t`, a foot that `run`, a wire, takes, its row's legs leaving
    /// on `legs`' side, by a stub on its own metal from the foot to a via
    /// up to the wire's layer, named after `base`, the join's name of the
    /// contact: a via of its own, a stop of the run, or, where a foot of
    /// another row that the wire takes first, in `group`, between the same
    /// two columns of the run, stands over or under it, its window across
    /// overlapping this one's on the same metal, that foot's via, shared, as
    /// two feet facing each other across the channel stand too near across
    /// for a via each and too far off for no piece between two, and where
    /// nothing written stands between them: both in the same brackets that
    /// hold a column, or neither in such brackets and no column written
    /// between them, as brackets of feet alone read as the feet without
    /// them. Two feet that a column written between them parts take a via
    /// each, each a stop of the run on its side of the column, as a shared
    /// via would stand on one side of the column alone, against the order
    /// written; and so do two of which a column stands in brackets with one
    /// and not the other, where the rows place the later right of the
    /// earlier, and else the later one's join is refused, naming the column,
    /// as the run refuses a set that the rows place at or left of one
    /// written before it with a column between: two vias at one x leave no
    /// piece between them, wherever the column lands among its brackets'
    /// other feet (brackets.rs holds it against the feet outside them).
    /// `None` where it is refused, as where the wire isn't above the plates'
    /// metal.
    pub(super) fn foot(
        &mut self,
        run: &Run,
        t: &Taken,
        base: &str,
        legs: Side,
        group: Option<usize>,
    ) -> Option<FootVia> {
        let layer = layer_of(t.contact).to_string();
        let Some(track) = run.track else {
            // The front end refuses a strap that takes feet.
            self.fail(
                t.range,
                format!(
                    "{} takes {}, which a wire of a track in the row's channel alone takes",
                    run.words, t.set
                ),
            );
            return None;
        };
        match (self.metal(&run.layer), self.metal(&layer)) {
            (Some(top), Some(bottom)) if top > bottom => {}
            _ => {
                self.fail(
                    t.range,
                    format!(
                        "{} are on {layer}, the bottom plates' metal, which {} takes by a stub \
                         to a via up to its own layer, {}, which isn't above it: stand the wire \
                         on the metal above the plates, or on one whose via's stack takes theirs",
                        t.set, run.words, run.layer
                    ),
                );
                return None;
            }
        }
        let contact = &t.contact.name;
        let w = window(t.contact);
        let across = (w.x0, w.x1);
        // An aligned foot of another row on this wire, whose via it shares.
        // The brackets that the foot's join stands in with a column, if it
        // does: a column there lands among the brackets' sets, so it parts
        // their feet from a foot outside them, as one written between two
        // groups does.
        let bracket = bracket_with_column(run, t.item);
        // An aligned foot of another row on this wire, between the same
        // columns as written.
        let facing = self.feet.iter().find(|f| {
            !f.sited
                && f.wire.is_some()
                && f.wire == run.wire
                && f.group == group
                && f.band != t.band
                && f.layer == layer
                && f.window.0 < across.1
                && across.0 < f.window.1
        });
        let shared = match facing {
            Some(f) if f.bracket == bracket => Some(f.via.clone()),
            // A column in brackets with the one and not the other stands
            // between them as written, which no via that they share keeps,
            // and which the rows leave no room for where they place this
            // foot at or left of that one.
            Some(f) if across.0 + across.1 <= f.window.0 + f.window.1 => {
                let columns = bracket
                    .or(f.bracket)
                    .map_or_else(String::new, |item| self.bracket_columns(run, item));
                self.fail(
                    t.range,
                    format!(
                        "the rows place {} at or left of {}, facing it across the channel, where \
                         the two would share one via, but {words} writes {columns} in brackets \
                         with one of them and not the other, between them: write the column in \
                         brackets with both, or out of the brackets beyond them",
                        t.set,
                        f.set,
                        words = run.words,
                    ),
                );
                return None;
            }
            _ => None,
        };
        let stub = format!("{base}.stub");
        if !self.claim(&stub, t.range) {
            return None;
        }
        let via = match &shared {
            Some(via) => {
                // The via is this join's too, which its `cuts` names.
                self.join_vias.entry(t.range).or_default().push(via.clone());
                via.clone()
            }
            None => {
                let via = format!("{base}.via");
                if !self.claim(&via, t.range) {
                    return None;
                }
                let kind = self.via(&via, &layer, &run.layer, None);
                let pin = self.origin_pin(t);
                self.node_on_pin(
                    kind,
                    &via,
                    t.range,
                    format!(
                        "the via of {} beyond {}'s bound, at the end of the stub from one of {}",
                        run.words,
                        self.variant.name(t.band),
                        t.set
                    ),
                    pin,
                );
                via
            }
        };
        let direction = match legs {
            Side::Down => segment::Direction::DOWN,
            Side::Up => segment::Direction::UP,
        };
        self.segment(
            &stub,
            &layer,
            contact,
            &via,
            direction,
            false,
            t.range,
            format!(
                "the stub on {layer} from one of {} to the via of {} beyond the row's bound",
                t.set, run.words
            ),
        );
        self.feet.push(Made {
            via: via.clone(),
            band: t.band,
            track,
            wire: run.wire,
            group,
            bracket,
            legs,
            range: t.range,
            set: t.set.clone(),
            window: across,
            layer,
            sited: false,
        });
        Some(match shared {
            Some(_) => FootVia::Shared(via),
            None => FootVia::New(via),
        })
    }

    /// Records `t`, a foot that `run`, a wire, pairs with a foot of another
    /// row facing it across the channel, a construction of
    /// `facing_feet_on_track` (opposing.rs) whose stubs and vias are the
    /// construction's: its via is the slot `slot`, which its order holds
    /// beyond its row's bound as it holds a via of its own
    /// ([`Expander::feet_orders`]), whichever alternative the lowering
    /// chooses, and which no other foot shares. Its row's legs leave on
    /// `legs`' side; `group` is its group of the run's stops.
    pub(super) fn foot_sited(
        &mut self,
        run: &Run,
        t: &Taken,
        slot: &str,
        legs: Side,
        group: Option<usize>,
    ) {
        let Some(track) = run.track else { return };
        let w = window(t.contact);
        self.feet.push(Made {
            via: slot.to_string(),
            band: t.band,
            track,
            wire: run.wire,
            group,
            bracket: bracket_with_column(run, t.item),
            legs,
            range: t.range,
            set: t.set.clone(),
            window: (w.x0, w.x1),
            layer: layer_of(t.contact).to_string(),
            sited: true,
        });
    }

    /// Whether `t`, a row of capacitor units' foot, keeps a stub of its own
    /// straight to its via whatever its pair, never one turned along the row
    /// to the other foot's via: where its net is one that the block states
    /// resistance-critical, or where a capacitor of its row whose bottom
    /// plate is on its net is a member of one of the block's matched groups,
    /// whose units an asymmetric stub on the plate's net would leave unalike
    /// (decisions/routing.md, "Two rows of capacitor units' feet that face
    /// each other on one wire are joined as the construction catalogue
    /// offers, ..."). The placed rows don't say which capacitor a foot is
    /// of, so every capacitor of the row that could own it is read. Of a
    /// band that is no row of capacitor units, true.
    pub(super) fn foot_excepted(&self, t: &Taken) -> bool {
        if self.facts.resistance_critical.contains(&t.net) {
            return true;
        }
        let Def::CapacitorUnits(units) = &self.variant.thing(t.band).def else {
            return true;
        };
        units.pattern.devices().any(|name| {
            let carries =
                (self.facts.devices.get(name)).is_some_and(|d| d.net("b") == Some(t.net.as_str()));
            carries && self.facts.groups.iter().any(|g| g.members.contains(name))
        })
    }

    /// The intents that the design allows of a pair of facing feet `upper`
    /// and `lower`: one via that both share always, and the turn of a foot's
    /// stub along the row to the other's via where it isn't
    /// [`excepted`](Expander::foot_excepted).
    pub(super) fn feet_allowed(&self, upper: &Taken, lower: &Taken) -> Vec<Intent> {
        let mut allowed = vec![Intent::SHARED_VIA_ALLOWED];
        if !self.foot_excepted(upper) {
            allowed.push(Intent::REACH_FROM_UPPER_ALLOWED);
        }
        if !self.foot_excepted(lower) {
            allowed.push(Intent::REACH_FROM_LOWER_ALLOWED);
        }
        allowed
    }

    /// Of each foot's via that a wire made, an order of two items, the
    /// row's bound and the via, the via below the bound where the legs
    /// leave down and above it where they leave up, next to each other,
    /// with their pads, on every layer, labelled by the statement that would
    /// state the track's side of the row, `top_to_bottom(row, track)` or
    /// `top_to_bottom(track, row)`: a via that two rows' feet share, of each. And of
    /// every other via on the metal of a wire that takes feet, of each row
    /// whose feet the wire takes, a via of no foot of that row's, a column's
    /// where it joins the wire and another row's foot's among them, whose
    /// stack takes the plates' metal, which nothing else holds the plates'
    /// space from the row across, the same order on the plates' metal alone:
    /// the track's order against the row and the column's against the row's
    /// end are of their pieces without their pads, so such a via's pad on
    /// the plates' metal beside the row's end, as an `m3` column's on
    /// SKY130, or under the row, as the other row's foot's that stands
    /// staggered from this row's on a track that takes both rows' feet, is
    /// held by neither; and one whose stack doesn't reach the plates' metal
    /// keeps none, as an order of its every layer can leave no room for a
    /// tall via in a pinned channel.
    ///
    /// Held across is conservative: no order that Stick writes holds a via
    /// across from a row's bound with its pads, as a column's order against
    /// a row's end is of its piece alone (`own`, orders.rs) and an authored
    /// `left_to_right` names no band, so every via here whose stack reaches the
    /// plates' metal takes the order, which a producer of such an order
    /// across would spare ([`Expander::held_across`]).
    pub(super) fn feet_orders(&mut self) {
        let made = std::mem::take(&mut self.feet);
        for foot in &made {
            let what = format!(
                "the order of the via of one of {} {} {}'s bound, next to it, which holds the \
                 via's pad the plate's space from its plate",
                foot.set,
                beyond(foot.legs),
                self.variant.name(foot.band)
            );
            self.via_beyond(foot, &foot.via, &[], what);
        }
        // Each wire's other vias, once for each row whose feet it takes,
        // but that row's own feet's, which their orders hold on every layer.
        let mut seen: Vec<(Id, Id)> = Vec::new();
        for foot in &made {
            let Some(wire) = foot.wire else { continue };
            if seen.contains(&(wire, foot.band)) {
                continue;
            }
            seen.push((wire, foot.band));
            let Some(plate) = self.metal(&foot.layer) else {
                continue;
            };
            let own: BTreeSet<&str> = (made.iter())
                .filter(|f| f.wire == Some(wire) && f.band == foot.band)
                .map(|f| f.via.as_str())
                .collect();
            let others: Vec<String> = self
                .wires_made
                .get(&wire)
                .map(|run| {
                    run.metal
                        .iter()
                        .filter(|n| self.vias.contains(*n) && !own.contains(n.as_str()))
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            let Some(bound) = self.row_object(foot.band, Role::BOUND, foot.range, "a foot's order")
            else {
                continue;
            };
            for via in others {
                let reaches = self.via_stack(&via).is_some_and(|(bottom, top)| {
                    self.metal(&bottom).is_some_and(|b| b <= plate)
                        && self.metal(&top).is_some_and(|t| plate <= t)
                });
                if !reaches || self.held_across(&bound, &via, &foot.layer) {
                    continue;
                }
                let w = self.variant.wire(wire);
                let what = format!(
                    "the order of the via {via} of the wire of {:?} on {}, which takes {}'s \
                     feet, {} its bound, next to it, on {}, the plates' metal, which its stack \
                     takes: it holds the via's pad there the plate's space from the plate, as \
                     the track's order and a column's against the row's end hold pieces alone",
                    w.net,
                    self.variant.name(w.track),
                    self.variant.name(foot.band),
                    beyond(foot.legs),
                    foot.layer
                );
                self.via_beyond(foot, &via, std::slice::from_ref(&foot.layer), what);
            }
        }
        self.feet = made;
    }

    /// The columns in the brackets that are `run`'s item `item`, in the
    /// diagram's words.
    fn bracket_columns(&self, run: &Run, item: usize) -> String {
        let names: Vec<String> = run.items[item]
            .1
            .iter()
            .filter_map(|p| match p {
                Part::Column(via) => Some(self.variant.name(self.variant.via(*via).column)),
                _ => None,
            })
            .collect();
        names.join(" and ")
    }

    /// The bottom and the top metal of the via named `name` of the graph, or
    /// of an `ON_TRACK` pair's via slot before its site or fallback is built.
    fn via_stack(&self, name: &str) -> Option<(String, String)> {
        self.graph
            .nodes
            .iter()
            .find_map(|n| match &n.kind {
                Some(node::Kind::Via(v)) if v.name == name => {
                    Some((v.bottom.clone(), v.top.clone()))
                }
                _ => None,
            })
            .or_else(|| self.slot_stack(name))
    }

    /// Whether an order of the graph's holds `via`, or a segment that ends
    /// at it, next to `bound` left to right with their pads, on every layer
    /// or on `layer`: the via's clearance from the row across. No order that
    /// Stick writes now is one, so this spares nothing yet, conservatively
    /// ([`Expander::feet_orders`]).
    fn held_across(&self, bound: &str, via: &str, layer: &str) -> bool {
        let held: BTreeSet<&str> = std::iter::once(via)
            .chain(
                (self.graph.segments.iter())
                    .filter(|s| s.start == via || s.end == via)
                    .map(|s| s.name.as_str()),
            )
            .collect();
        self.graph.orders.iter().any(|o| {
            !o.own
                && o.direction.as_known() == Some(Direction::LEFT_TO_RIGHT)
                && (o.layers.is_empty() || o.layers.iter().any(|l| l == layer))
                && o.items.windows(2).any(|pair| {
                    (pair[0] == bound && held.contains(pair[1].as_str()))
                        || (pair[1] == bound && held.contains(pair[0].as_str()))
                })
        })
    }

    /// The order of `via` beyond the bound of `foot`'s row, on its legs'
    /// side, next to it, with their pads, on `layers`, every layer where it
    /// is empty, which `what` says.
    fn via_beyond(&mut self, foot: &Made, via: &str, layers: &[String], what: String) {
        let Some(bound) = self.row_object(foot.band, Role::BOUND, foot.range, "a foot's order")
        else {
            return;
        };
        let (row, track) = (self.label(foot.band), self.label(foot.track));
        let (label, items) = match foot.legs {
            Side::Down => (
                format!("top_to_bottom({row}, {track})"),
                [bound, via.to_string()],
            ),
            Side::Up => (
                format!("top_to_bottom({track}, {row})"),
                [via.to_string(), bound],
            ),
        };
        self.order(
            Direction::TOP_TO_BOTTOM,
            &label,
            items,
            layers,
            false,
            foot.range,
            what,
        );
    }

    /// Holds the graph made to the rule that a script's graph is held to
    /// (the crate `unit_feet`): each stub from a foot of a row of capacitor
    /// units ends at a via that an order holds beyond the row's bound, on
    /// its legs' side. Each foot is a contact of a placed row of units'
    /// terminals on a net of its feet, found by row, kind and net, never by
    /// its name; refused at the stub's place.
    pub(super) fn hold_feet(&mut self) {
        let variant = self.variant;
        let mut feet: BTreeMap<String, unit_feet::Foot> = BTreeMap::new();
        for thing in &variant.things {
            let (Def::CapacitorUnits(units), Some(label)) = (&thing.def, &thing.label) else {
                continue;
            };
            let Some(row) = self.placed.row(label) else {
                continue;
            };
            for net in &units.feet {
                for contact in self.placed.select(row, &[Kind::TERMINAL], net, None, None) {
                    feet.insert(
                        contact.name.clone(),
                        unit_feet::Foot {
                            row: label.clone(),
                            down: units.legs == Side::Down,
                            layer: layer_of(contact).to_string(),
                        },
                    );
                }
            }
        }
        if feet.is_empty() {
            return;
        }
        let found = unit_feet::check(&self.graph, self.metals, |source| feet.get(source).cloned());
        for unheld in found {
            let range = self
                .segments
                .iter()
                .find(|o| o.name == unheld.stub)
                .map_or(Span::default(), |o| Span::new(o.start, o.end));
            self.fail(
                range,
                format!(
                    "{}, which the expansion wrote of the wire that takes the feet, a fault of \
                     Ledare's",
                    unheld.message
                ),
            );
        }
    }
}
