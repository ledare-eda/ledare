// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A run's pieces ([`Pieces`]), each from one stop to the next, and which of
//! them continue a cell's rail pin among the stops (the module `run`'s
//! documentation).

use std::collections::BTreeMap;

use buffa::EnumValue;
use graph_rust_proto::ledare::routing::{Segment, segment};
use stick_frontend::variant::Edge;

use super::super::checked_continuable_strip;
use super::takes::Takes;
use super::{Expander, Plan, Stop, Taken};
use crate::contacts::window;

/// The pieces of a run, as made.
#[derive(Default)]
pub(super) struct Pieces {
    /// Left to right, each with its left node and its right node, whatever
    /// its direction.
    pub pieces: Vec<(String, String, String)>,
    /// Each piece's segment as the lowering sizes it: a continued
    /// piece as wide as its rail is across, which parts its run from
    /// the run's own width (`straight`), and every piece as wide as a
    /// `width` statement of its net makes it on its layer, by the
    /// lowering's own rule (`straight_runs::stated_width`).
    pub sized: Vec<Segment>,
    /// The pins at the ends of the rail pins that the run continues, each
    /// made once, by the rail pin's place among the stops and the end.
    pub ends: BTreeMap<(usize, Edge), String>,
}

/// The continued rail pins nearest a piece, by their places among the stops,
/// each where no pin that no continuation passes stands between: a terminal's,
/// or a rail pin that the run doesn't continue, as one that stands upright,
/// which the lowering would take for the rail's own at the start of a piece
/// that continues one. The piece continues the left one rightward, or where
/// there is none, the right one leftward.
struct Rails {
    /// The nearest at or left of the piece's left stop.
    left: Option<usize>,
    /// The nearest right of it.
    right: Option<usize>,
}

impl Rails {
    /// Those nearest the piece from `stops[i]` to the next, of `rails`, the
    /// places of the continued rail pins among the stops, left to right.
    fn beside(stops: &[Stop], rails: &[usize], i: usize) -> Self {
        let passes = |s: &Stop| !s.pin || s.rail.is_some();
        let (at_or_left, right) = rails.split_at(rails.partition_point(|&r| r <= i));
        Self {
            left: (at_or_left.last().copied()).filter(|&r| stops[r + 1..=i].iter().all(passes)),
            right: (right.first().copied()).filter(|&r| stops[i + 1..r].iter().all(passes)),
        }
    }
}

/// How wide the rail pin that `stop`, a continued rail's stop, continues is
/// across the run.
fn rail_width(takes: &Takes, stop: &Stop) -> i64 {
    stop.rail.map_or(0, |k| {
        let contact = takes.taken[k].contact;
        let rail = match checked_continuable_strip(contact) {
            Some((strip, _)) => strip,
            None => window(contact),
        };
        rail.y1 - rail.y0
    })
}

/// The rail pin that `stop`, a continued rail's stop, continues, in the
/// diagram's words: "one of `stages`'s pins of \"vss\"".
fn rail_words(taken: &[Taken], stop: &Stop) -> String {
    stop.rail
        .map_or_else(String::new, |k| format!("one of {}", taken[k].set))
}

impl Expander<'_> {
    /// Makes the pieces of the run of `plan`, each from one of `stops` to the
    /// next.
    pub(super) fn pieces(&mut self, plan: &Plan, stops: &[Stop]) -> Pieces {
        let takes = &plan.takes;
        let run = takes.run;
        let rails: Vec<usize> = (0..stops.len())
            .filter(|&i| stops[i].rail.is_some())
            .collect();
        let stated = self.stated_width(&run.net, &run.layer);
        let mut made = Pieces::default();
        for i in 0..stops.len().saturating_sub(1) {
            let near = Rails::beside(stops, &rails, i);
            self.piece(takes, stops, i, &near, stated, &mut made);
        }
        for (at, stop) in stops.iter().enumerate() {
            if let Some(k) = stop.rail
                && takes.taken[k].continues
                && !made.ends.contains_key(&(at, Edge::Left))
                && !made.ends.contains_key(&(at, Edge::Right))
            {
                let t = &takes.taken[k];
                self.fail(
                    t.range,
                    format!(
                        "{} requests `continues = True` on {}, but {} emits no outward segment \
                         from it: add another stop or an edge in `to`",
                        t.set, t.contact.name, run.words
                    ),
                );
            }
        }
        made
    }

    /// Makes the piece from `stops[i]` to the next, whose nearest continued rail
    /// pins are `near`, its net sized `stated` by a `width` statement, if any.
    fn piece(
        &mut self,
        takes: &Takes,
        stops: &[Stop],
        i: usize,
        near: &Rails,
        stated: Option<i64>,
        made: &mut Pieces,
    ) {
        let run = takes.run;
        let words = &run.words;
        let left = self.continued_end(takes, stops, i, Edge::Right, &mut made.ends);
        let right = self.continued_end(takes, stops, i + 1, Edge::Left, &mut made.ends);
        // A piece that continues a rail runs from the rail's end, or
        // from the end of the piece before it that continues it.
        let (start, end, direction, what) = match (near.left, near.right) {
            (Some(r), _) => (
                &left,
                &right,
                segment::Direction::RIGHT,
                format!(
                    "a piece of {words}, which continues {} rightward",
                    rail_words(&takes.taken, &stops[r])
                ),
            ),
            (None, Some(r)) => (
                &right,
                &left,
                segment::Direction::LEFT,
                format!(
                    "a piece of {words}, which continues {} leftward",
                    rail_words(&takes.taken, &stops[r])
                ),
            ),
            (None, None) => (
                &left,
                &right,
                segment::Direction::RIGHT,
                format!("a piece of {words}"),
            ),
        };
        let rail = near.left.or(near.right).map(|r| &stops[r]);
        // A rail whose join asks for `continues = True` is continued from pins
        // that say so (`Pin.continues`), its pieces' segments not.
        let explicit = [near.left, near.right]
            .iter()
            .flatten()
            .filter_map(|&r| stops[r].rail)
            .any(|k| takes.taken[k].continues);
        let continues = rail.is_some() && !explicit;
        let (start, start_key) = start;
        let (end, end_key) = end;
        let piece = format!("{}/{start_key}-{end_key}", run.name);
        if !self.claim(&piece, run.range) {
            return;
        }
        self.segment(
            &piece, &run.layer, start, end, direction, continues, run.range, what,
        );
        if rail.is_some() {
            self.continued_segments.insert(piece.clone());
        }
        // A strap's own width sizes its piece, but one that continues
        // a cell's rail pin, which is as wide as the rail is across.
        match run.width {
            Some(width) if rail.is_some() => {
                let message = format!(
                    "{words} is {width} nm wide by its own width, but its piece {piece} \
                     continues a cell's rail pin, which it takes on as wide as the rail is \
                     across: leave the width out, or join the rail by a column"
                );
                self.fail(run.range, message);
            }
            Some(width) => self.size_last(width),
            None => {}
        }
        // The net's width overrides the rail's, as the lowering sizes
        // the segments by the width statements after the
        // continuations (`widths`), and refuses a continuation that it
        // would size otherwise than its rail; a strap's own width, with
        // which the front end holds the net's to agree, sizes the rest.
        let own = match rail {
            Some(rail) => rail_width(takes, rail),
            None => run.width.unwrap_or(0),
        };
        made.sized.push(Segment {
            name: piece.clone(),
            layer: run.layer.clone(),
            start: start.clone(),
            end: end.clone(),
            direction: EnumValue::from(direction),
            width: stated.unwrap_or(own),
            continues,
            ..Default::default()
        });
        made.pieces.push((piece, left.0.clone(), right.0.clone()));
    }

    /// The node and the key of `stops[at]`, on the side `edge` of it: where it
    /// is a cell's rail pin that the run continues, the pin at that end of the
    /// rail, its source the rail's contact, made once (`ends`), named after
    /// the run, the contact and the end, as a rail's metal taken on beyond its
    /// ends starts at a pin at that end (`super::super::joins`); else its own
    /// node and key.
    fn continued_end(
        &mut self,
        takes: &Takes,
        stops: &[Stop],
        at: usize,
        edge: Edge,
        ends: &mut BTreeMap<(usize, Edge), String>,
    ) -> (String, String) {
        let stop = &stops[at];
        let Some(k) = stop.rail else {
            return (stop.node.clone(), stop.key.clone());
        };
        let run = takes.run;
        let t = &takes.taken[k];
        let key = format!("{}.{edge}_end", t.contact.name);
        if let Some(pin) = ends.get(&(at, edge)) {
            return (pin.clone(), key);
        }
        let pin = format!("{}/{key}", run.name);
        let what = format!(
            "the pin at the {edge} end of one of {}, a cell's rail pin, which {} continues",
            t.set, run.words
        );
        // A name that another thing has is refused at both places, and the
        // pieces from it would name no node: refused with them.
        self.rail_pin_with_continues(&pin, &t.contact.name, t.continues, t.range, what);
        ends.insert((at, edge), pin.clone());
        (pin, key)
    }
}
