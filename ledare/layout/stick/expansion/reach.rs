// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Two rows' gate straps of one net on one wire that stand too near across
//! for a via each and too far off for one via over both, joined on one via,
//! which stays at one of them, by the other's escape turned along the track
//! to it: a joint (graph.proto's `Junction.joint`; decisions/routing.md,
//! "Two rows' contacts, or two rows' gate straps, that face each other on
//! one wire share one via, ..."; proposals/shared_via_any_offset.md, step
//! 3).
//!
//! The candidates are found after the aligned sharing (run.rs), among the
//! joins that share no via: two joins of one group of the wire, of the row
//! above escaping down and of the row below up, of one kind and on one
//! layer, whose vias can't stand on both and can't stand as far apart as
//! two vias need ([`facing`]'s `Facing::TooNear`). A pair of them reaches
//! ([`Expander::reaching_pairs`]) where both are gate straps; each is the
//! other's only candidate; the wire is one metal above their escapes and
//! each window is one escape wide, so that each via has one place across;
//! no other stop of the wire stands between the two across, nor at either's
//! place; the wire keeps two stops at least once the two are one; no column
//! stands in brackets with either; and their `cuts` agree, of every written
//! join that takes either's strap: none states one, or all that do state
//! the same. Any other pair keeps today's rule, the refusal. Of a pair that
//! reaches, the join that is the wire's first or last stop keeps its via,
//! as the stops stand before the reaching pairs share theirs, so that the
//! wire's run spans what its text lists; where neither is, the upper one
//! keeps it, as an aligned via is the upper one's.
//!
//! The keeping join keeps its via, its escape and its access; the reaching
//! join's escape ends at a turn, a junction marked as a joint's,
//! `<wire>/<strap>.turn`, from which a piece, `<wire>/<strap>.piece`, runs
//! along the track on the escapes' metal to the kept via, and it has no
//! access: the graph that a script's `reach` writes. An order holds the
//! wire's next stop beyond the reaching join beyond the turn, as the wire
//! lists them, where that stop is no edge of the cell.
//!
//! Two things are judged once every run is made. A symmetry statement maps
//! the two joins of a pair to the two of another pair that reaches, the
//! keeping one's to the keeping one's, or to none of either: where it
//! doesn't, every pair that the statements link to it keeps today's rule
//! ([`unlike`], symmetry.rs). And another net's escape on the escapes'
//! metal that crosses the wire's track within the two straps' windows meets
//! the piece, which is refused, naming the piece, with what to write
//! ([`Expander::crossings`]).

use std::collections::{BTreeMap, BTreeSet};

use cell_rust_proto::ledare::Rect;
use stick_frontend::Span;
use stick_frontend::variant::{Cuts, Id, Item, Join};

use super::run::{Part, Run};
use super::{Expander, Taken, facing};
use crate::contacts::{layer_of, window};

/// Two joins of a run, by their indices among what it takes, the lower
/// one's and the upper one's, that face each other too near across for a
/// via each and too far off for one, and their refusal, which they keep
/// where the rule doesn't take them.
pub(super) struct Candidate {
    pub lower: usize,
    pub upper: usize,
    pub refusal: String,
}

/// A stop of a run as it stands before the reaching pairs share their vias:
/// of a contact or gate strap, its index among what the run takes, with
/// the middle of its window as placed; of a column landed between two
/// terminals on the run's own metal, the middle between them; of what the
/// text places, none.
#[derive(Clone, Copy, Debug)]
pub(super) struct Seat {
    pub contact: Option<usize>,
    pub x: Option<i64>,
}

/// A pair that the rule takes: the join that keeps its via and the one
/// that reaches it, by their indices among what the run takes, and the
/// refusal that they keep where a statement's images undo it.
pub(super) struct Pair {
    pub keeping: usize,
    pub reaching: usize,
    pub refusal: String,
}

/// Which of a reach's two joins a symmetry statement's point holds, by the
/// reach's turn, which names it: the keeping one or the reaching one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Role {
    pub turn: String,
    pub keeps: bool,
}

/// A reach that a run made, which the symmetry statements and the other
/// nets' escapes are judged against once every run is made.
pub(super) struct Reach {
    /// Its turn and its piece.
    pub turn: String,
    pub piece: String,
    /// The wire's track, its net and its words, and the escapes' metal.
    pub track: Id,
    pub net: String,
    pub words: String,
    pub layer: String,
    /// From the left edge of the two straps' windows to the right edge of
    /// either, as placed.
    pub span: (i64, i64),
    /// The upper join's place, the lower's and the reaching one's.
    pub upper: Span,
    pub lower: Span,
    pub reaching: Span,
    /// The keeping strap's set and the reaching one's, in the diagram's
    /// words.
    pub keeping_set: String,
    pub reaching_set: String,
    /// What the two keep where the statements undo it: today's refusal.
    pub refusal: String,
}

/// An escape that a wire made, from a row's contact or gate strap to the
/// wire's track, which a reach's piece may meet.
pub(super) struct Escape {
    pub net: String,
    pub layer: String,
    /// The contact's band and the wire's track.
    pub band: Id,
    pub track: Id,
    pub window: Rect,
    /// The contact's set and the wire, in the diagram's words, and the
    /// join's place.
    pub set: String,
    pub words: String,
    pub range: Span,
}

/// The middle of `t`'s window, as placed.
fn middle(t: &Taken) -> i64 {
    let w = window(t.contact);
    (w.x0 + w.x1) / 2
}

impl Expander<'_> {
    /// The pairs among `candidates` that the rule takes, of `run`, whose
    /// joins `taken` takes and `twice` takes again on the axis, its stops
    /// standing as `seats` say before the reaching pairs share their vias,
    /// on the metal `top` (the module's documentation).
    pub(super) fn reaching_pairs(
        &self,
        run: &Run,
        taken: &[Taken],
        twice: &[(Taken, usize)],
        candidates: &[Candidate],
        seats: &[Seat],
        top: Option<usize>,
    ) -> Vec<Pair> {
        let count = |k: usize| {
            candidates
                .iter()
                .filter(|c| c.lower == k || c.upper == k)
                .count()
        };
        // Each of the wire's set joins' own `cuts`, by its place.
        let cuts: BTreeMap<Span, Option<Cuts>> = run
            .wire
            .map(|w| {
                self.variant
                    .wire(w)
                    .joins
                    .iter()
                    .flat_map(Item::joins)
                    .filter_map(|j| match j {
                        Join::Gate(g) => Some((g.range, g.cuts)),
                        Join::Contacts(c) => Some((c.range, c.cuts)),
                        Join::Via(_) | Join::End(_) => None,
                    })
                    .collect()
            })
            .unwrap_or_default();
        // The written joins that take the strap `k`: its own, and another
        // half's that takes it on the axis.
        let joins = |k: usize| -> Vec<&Taken> {
            std::iter::once(&taken[k])
                .chain(twice.iter().filter(|(_, u)| *u == k).map(|(t, _)| t))
                .collect()
        };
        let bracketed = |t: &Taken| {
            let (bracket, parts) = &run.items[t.item];
            *bracket && parts.iter().any(|p| matches!(p, Part::Column(_)))
        };
        let seat = |k: usize| seats.iter().position(|s| s.contact == Some(k));
        let mut found = Vec::new();
        for c in candidates {
            let (lower, upper) = (&taken[c.lower], &taken[c.upper]);
            if !(lower.gate && upper.gate) {
                continue;
            }
            let layer = layer_of(lower.contact);
            if top.is_none() || self.metal(layer).map(|m| m + 1) != top {
                continue;
            }
            let one = |t: &Taken| facing::one_place(self.pdk, layer, &window(t.contact));
            if !(one(lower) && one(upper)) {
                continue;
            }
            if count(c.lower) != 1 || count(c.upper) != 1 {
                continue;
            }
            let written: Vec<&Taken> = [c.lower, c.upper].into_iter().flat_map(joins).collect();
            if written.iter().any(|t| bracketed(t)) {
                continue;
            }
            let stated: BTreeSet<Cuts> = written
                .iter()
                .filter_map(|t| cuts.get(&t.range).copied().flatten())
                .collect();
            if stated.len() > 1 {
                continue;
            }
            // Next to each other among the stops, with no other at either's
            // place across.
            let (Some(l), Some(u)) = (seat(c.lower), seat(c.upper)) else {
                continue;
            };
            let places = [middle(lower), middle(upper)];
            let tied = seats
                .iter()
                .enumerate()
                .any(|(i, s)| i != l && i != u && s.x.is_some_and(|x| places.contains(&x)));
            if l.abs_diff(u) != 1 || tied {
                continue;
            }
            // Two stops at least once the two are one.
            if seats.len() < 3 {
                continue;
            }
            let outer = |i: usize| i == 0 || i == seats.len() - 1;
            let (keeping, reaching) = if outer(l) {
                (c.lower, c.upper)
            } else {
                (c.upper, c.lower)
            };
            found.push(Pair {
                keeping,
                reaching,
                refusal: c.refusal.clone(),
            });
        }
        found
    }

    /// Refuses each reach whose piece another net's escape on the escapes'
    /// metal meets: one from a contact of a band on one side of the reach's
    /// track to a track on its other side, in the same frame, whose window
    /// stands within the two straps' windows across. It crosses the track
    /// where the piece runs, as it would cross a `strap` there; the refusal
    /// names the piece, at the reaching join and at the escape's join, and
    /// says to order the tracks so that the escape's track is on its own
    /// row's side, or to give each row's gate straps a track of their own.
    pub(super) fn crossings(&mut self) {
        let at = |lines: &crate::lines::Lines, id: Id| lines.at.get(&id).copied();
        let mut found: Vec<(Span, String)> = Vec::new();
        for reach in &self.reaches {
            let Some((frame, track)) = at(&self.lines, reach.track) else {
                continue;
            };
            for escape in &self.escapes {
                if escape.net == reach.net || escape.layer != reach.layer {
                    continue;
                }
                let (Some((f, from)), Some((g, to))) = (
                    at(&self.lines, self.lines.band(escape.band)),
                    at(&self.lines, escape.track),
                ) else {
                    continue;
                };
                let crosses = f == frame
                    && g == frame
                    && ((from < track && track < to) || (to < track && track < from));
                let within = escape.window.x1 > reach.span.0 && escape.window.x0 < reach.span.1;
                if !(crosses && within) {
                    continue;
                }
                let message = format!(
                    "the escape from one of {} to {}, on {}, crosses {} between one of {} and one \
                     of {}, which {} joins on one via by a piece along the track on {}, {}, and \
                     so meets the piece: order the tracks so that {} is on {}'s side of {}, or \
                     put each row's gate straps on a track of its own, and join the two tracks' \
                     wires of {:?} by the net's column",
                    escape.set,
                    escape.words,
                    escape.layer,
                    self.variant.name(reach.track),
                    reach.keeping_set,
                    reach.reaching_set,
                    reach.words,
                    reach.layer,
                    reach.piece,
                    self.variant.name(escape.track),
                    self.variant.name(self.lines.band(escape.band)),
                    self.variant.name(reach.track),
                    reach.net,
                );
                found.push((reach.reaching, message.clone()));
                found.push((escape.range, message));
            }
        }
        for (range, message) in found {
            self.fail(range, message);
        }
    }

    /// Refuses, with today's refusal at both joins, every reach of a
    /// component of `linked`, the turns that the symmetry statements make
    /// each other's images, that holds a turn of `unlike`, a reach whose
    /// images don't reach the same way: all of them keep today's rule.
    pub(super) fn refuse_unlike(&mut self, unlike: &BTreeSet<String>, linked: &[(String, String)]) {
        if unlike.is_empty() {
            return;
        }
        let mut refused: BTreeSet<String> = unlike.clone();
        loop {
            let before = refused.len();
            for (a, b) in linked {
                if refused.contains(a) || refused.contains(b) {
                    refused.insert(a.clone());
                    refused.insert(b.clone());
                }
            }
            if refused.len() == before {
                break;
            }
        }
        // Once at each two joins, as their refusal is said today.
        let mut found: Vec<(Span, Span, String)> = self
            .reaches
            .iter()
            .filter(|r| refused.contains(&r.turn))
            .map(|r| (r.upper, r.lower, r.refusal.clone()))
            .collect();
        let mut said: BTreeSet<(u32, u32, String)> = BTreeSet::new();
        found.retain(|(upper, lower, message)| {
            said.insert((upper.start, lower.start, message.clone()))
        });
        for (upper, lower, message) in found {
            self.fail(upper, message.clone());
            self.fail(lower, message);
        }
    }
}

/// Of the links that one symmetry statement makes, each a join's role in a
/// reach and its image's, where either has one: the turns of the reaches
/// whose images don't reach the same way, and the turns that it makes each
/// other's images. A reach's images reach the same way where the statement
/// maps each of its two joins to one of one reach, the keeping one's to the
/// keeping one's; a reach one of whose joins it maps to a join of none, or
/// to the other role, or whose two joins it maps to two reaches, or one of
/// whose joins alone it maps, doesn't.
pub(super) fn unlike(
    links: &[(Option<Role>, Option<Role>)],
) -> (BTreeSet<String>, Vec<(String, String)>) {
    let mut bad: BTreeSet<String> = BTreeSet::new();
    let mut roles: BTreeMap<&str, BTreeSet<bool>> = BTreeMap::new();
    let mut partners: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for link in links {
        match link {
            (None, None) => {}
            (Some(a), None) | (None, Some(a)) => {
                bad.insert(a.turn.clone());
            }
            (Some(a), Some(b)) => {
                roles.entry(&a.turn).or_default().insert(a.keeps);
                roles.entry(&b.turn).or_default().insert(b.keeps);
                partners.entry(&a.turn).or_default().insert(&b.turn);
                partners.entry(&b.turn).or_default().insert(&a.turn);
                if a.keeps != b.keeps {
                    bad.insert(a.turn.clone());
                    bad.insert(b.turn.clone());
                }
            }
        }
    }
    for (turn, held) in &roles {
        if held.len() != 2 {
            bad.insert((*turn).to_string());
        }
    }
    let mut linked = Vec::new();
    for (turn, images) in &partners {
        if images.len() != 1 {
            bad.insert((*turn).to_string());
        }
        for image in images {
            linked.push(((*turn).to_string(), (*image).to_string()));
        }
    }
    (bad, linked)
}
