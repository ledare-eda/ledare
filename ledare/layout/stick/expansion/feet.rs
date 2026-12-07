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
//! on a track farther out in the channel too. The graph is then held to the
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
/// band, the run's track, the side that the row's legs leave from, the
/// join's place and the foot's set in the diagram's words.
pub(crate) struct Made {
    via: String,
    band: Id,
    track: Id,
    legs: Side,
    range: Span,
    set: String,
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
    /// `above(track, row)`.
    pub(super) fn feet_orders(&mut self) {
        let made = std::mem::take(&mut self.feet);
        for foot in &made {
            let Some(bound) = self.row_object(foot.band, Role::BOUND, foot.range, "a foot's order")
            else {
                continue;
            };
            let (row, track) = (self.label(foot.band), self.label(foot.track));
            let (label, items, side) = match foot.legs {
                Side::Down => (
                    format!("above({row}, {track})"),
                    [bound, foot.via.clone()],
                    "below",
                ),
                Side::Up => (
                    format!("above({track}, {row})"),
                    [foot.via.clone(), bound],
                    "above",
                ),
            };
            let what = format!(
                "the order of the via of one of {} {side} {}'s bound, next to it, which holds the \
                 via's pad the plate's space from its plate",
                foot.set,
                self.variant.name(foot.band)
            );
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
        self.feet = made;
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
        let found = unit_feet::check(&self.graph, self.metals, |source| {
            feet.get(source).cloned()
        });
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
