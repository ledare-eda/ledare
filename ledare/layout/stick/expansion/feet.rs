// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A row of capacitor units' feet, the ends of its units' legs, that a wire
//! of a track in the channel on the row's legs' side takes (stick_format.md,
//! "Passive rows"; proposals/frame_fill.md, "Joining it"): the one wire of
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
//! script states `above(bound(row), track)` of each piece. It holds a via
//! on a track farther out in the channel too. So does every other via on
//! the wire's metal, a column's where it joins the wire, whose pad may stand
//! on the plates' metal, as a column of it does on SKY130, beside the row's
//! end, where the column's order against the row's end, by its piece alone,
//! holds the pad no more than the track's does, and a script's order of the
//! piece that ends at the via holds it. The graph is then held to the
//! rule that a script's is held to after its run, the crate `unit_feet`'s
//! ([`Expander::hold_feet`]), which none of these should fail.

use std::collections::BTreeMap;

use graph_rust_proto::ledare::routing::segment;
use graph_rust_proto::ledare::routing::spatial_order::Direction;
use placed_rust_proto::ledare::rows::contact::Kind;
use placed_rust_proto::ledare::rows::object::Role;
use stick_frontend::Span;
use stick_frontend::variant::{Def, Id, Side};

use super::run::Run;
use super::{Expander, Taken};
use crate::contacts::layer_of;

/// A foot's via that a run made beyond its row's bound: the via, the row's
/// band, the run's track and its wire, the side that the row's legs leave
/// from, the join's place and the foot's set in the diagram's words.
pub(crate) struct Made {
    via: String,
    band: Id,
    track: Id,
    wire: Option<Id>,
    legs: Side,
    range: Span,
    set: String,
}

/// Where a via stands from a row of units' bound, whose legs leave on
/// `legs`' side.
fn beyond(legs: Side) -> &'static str {
    match legs {
        Side::Down => "below",
        Side::Up => "above",
    }
}

impl Expander<'_> {
    /// Leaves `t`, a foot that `run`, a wire, takes, its row's legs leaving
    /// on `legs`' side, by a stub on its own metal from the foot to a via
    /// up to the wire's layer, named after `base`, the join's name of the
    /// contact: the via, the run's stop there; `None` where it is refused,
    /// as where the wire isn't above the plates' metal.
    pub(super) fn foot(&mut self, run: &Run, t: &Taken, base: &str, legs: Side) -> Option<String> {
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
        let via = format!("{base}.via");
        let stub = format!("{base}.stub");
        if !self.claim(&via, t.range) || !self.claim(&stub, t.range) {
            return None;
        }
        let kind = self.via(&via, &layer, &run.layer, None);
        self.node(
            kind,
            &via,
            t.range,
            format!(
                "the via of {} beyond {}'s bound, at the end of the stub from one of {}",
                run.words,
                self.variant.name(t.band),
                t.set
            ),
        );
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
            legs,
            range: t.range,
            set: t.set.clone(),
        });
        Some(via)
    }

    /// Of each foot's via that a wire made, an order of two items, the
    /// row's bound and the via, the via below the bound where the legs
    /// leave down and above it where they leave up, next to each other,
    /// with their pads, on every layer, labelled by the statement that would
    /// state the track's side of the row, `above(row, track)` or
    /// `above(track, row)`; and so of every other via on the metal of a
    /// wire that takes feet, a column's where it joins the wire among them,
    /// once for each row whose feet the wire takes.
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
            self.via_beyond(foot, &foot.via, what);
        }
        // Each wire's other vias, once for each row whose feet it takes.
        let mut seen: Vec<(Id, Id)> = Vec::new();
        for foot in &made {
            let Some(wire) = foot.wire else { continue };
            if seen.contains(&(wire, foot.band)) {
                continue;
            }
            seen.push((wire, foot.band));
            let feet: Vec<&str> = made.iter().map(|f| f.via.as_str()).collect();
            let others: Vec<String> = self
                .wires_made
                .get(&wire)
                .map(|run| {
                    run.metal
                        .iter()
                        .filter(|n| self.vias.contains(*n) && !feet.contains(&n.as_str()))
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            for via in others {
                let w = self.variant.wire(wire);
                let what = format!(
                    "the order of the via {via} of the wire of {:?} on {}, which takes {}'s \
                     feet, {} its bound, next to it, which holds the via's pad the plate's space \
                     from the plate, as the track's order holds the wire's pieces alone",
                    w.net,
                    self.variant.name(w.track),
                    self.variant.name(foot.band),
                    beyond(foot.legs)
                );
                self.via_beyond(foot, &via, what);
            }
        }
        self.feet = made;
    }

    /// The order of `via` beyond the bound of `foot`'s row, on its legs'
    /// side, next to it, with their pads, on every layer, which `what` says.
    fn via_beyond(&mut self, foot: &Made, via: &str, what: String) {
        let Some(bound) = self.row_object(foot.band, Role::BOUND, foot.range, "a foot's order")
        else {
            return;
        };
        let (row, track) = (self.label(foot.band), self.label(foot.track));
        let (label, items) = match foot.legs {
            Side::Down => (format!("above({row}, {track})"), [bound, via.to_string()]),
            Side::Up => (format!("above({track}, {row})"), [via.to_string(), bound]),
        };
        self.order(
            Direction::TOP_TO_BOTTOM,
            &label,
            items,
            &[],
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
                for contact in self.placed.select(row, &[Kind::TERMINAL], net, None) {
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
