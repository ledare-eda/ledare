// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Two rows' gate straps, or two rows' contacts, of one net on one wire
//! that stand too near across for a via each, or a space past it, and too
//! far off for one via over both, joined on one via, which stays at one of
//! them, by the other's escape turned along the track to it: a joint
//! (graph.proto's `Junction.joint`; decisions/routing.md, "Two rows'
//! contacts, or two rows' gate straps, that face each other on one wire
//! share one via, ..."; proposals/shared_via_any_offset.md, steps 3 to 5).
//!
//! The rule finds its pairs in two passes (run.rs), each after the aligned
//! sharing, among the joins that share no via. The first takes candidates
//! of two joins of one group of the wire, of the row above escaping down
//! and of the row below up, of one kind and on one layer, whose vias can't
//! stand on both and can't stand as far apart as two vias need
//! ([`facing`]'s `Facing::TooNear`). The second takes, among the joins that
//! the first leaves sharing no via, candidates too near for the hand-off,
//! what two vias need and the escapes' metal's space more
//! ([`facing::hand_off`]), which drew with a via each before it: in one pass
//! with the hand-off a join could have a second candidate within it, and a
//! pair that the first takes would keep its refusal.
//!
//! In either pass a pair of candidates reaches ([`Expander::reaching_pairs`])
//! where both are gate straps, or both are sources' or drains' contacts of
//! which neither is excepted ([`Expander::excepted`]: its net stated
//! resistance-critical, or a MOSFET of its row with a source or drain on
//! its net a member of a matched group); each is the other's only
//! candidate; the wire is one metal above their escapes and each window is
//! one escape wide, so that each via has one place across; no other stop of
//! the wire stands between the two across, nor at either's place; the wire
//! keeps two stops at least once the two are one; no column stands in
//! brackets with either; and their `cuts` agree, of every written join that
//! takes either's terminal: none states one, or all that do state the same.
//! The second takes no pair of a wire that exports a pin, `pin = True`, an
//! edge or two columns: it holds the run's stops across, and the lowering
//! chooses the run's height, which one stack for two can move, where a
//! parent lands on the pin as drawn. Any other pair keeps today's rule: of
//! the first pass the refusal, of the second a via each. Of a pair of the
//! first pass, the join that is the
//! wire's first or last stop keeps its via, as the stops stand before the
//! reaching pairs share theirs, so that the wire's run spans what its text
//! lists; where neither is, the upper one keeps it, as an aligned via is
//! the upper one's. Of a pair of the second, the join whose own via the
//! shared one is drawn as keeps it ([`Expander::kept`]): its mark's, its
//! `cuts`' or its `no_end_pads`', where the other's would be other, and a
//! via each where they ask for both; else as the first pass.
//!
//! The keeping join keeps its via, its escape and its access; the reaching
//! join's escape ends at a turn, a junction marked as a joint's,
//! `<wire>/<contact>.turn`, from which a piece, `<wire>/<contact>.piece`, runs
//! along the track on the escapes' metal to the kept via, and it has no
//! access: the graph that a script's `reach` writes. Of the first pass, an
//! order holds the wire's next stop beyond the reaching join beyond the
//! turn, as the wire lists them, where that stop is no edge of the cell. Of
//! the second, the run keeps its stops, the reaching join's a junction on
//! the wire's metal, `<wire>/<contact>.stop`, which a distance of 0 holds at
//! the turn's place across, so that its pieces are those that it has with a
//! via each, holding the stops beyond across as they would: an order of the
//! turn's would keep the next stop the turn's shapes' space beyond it,
//! which the piece to the reaching join's via doesn't. The run's height is
//! the lowering's to choose, as any wire's.
//!
//! Two things are judged once every run is made. A symmetry statement maps
//! the two joins of a pair to the two of another pair that reaches, the
//! keeping one's to the keeping one's, or to none of either: where it
//! doesn't, every pair that the statements link to it keeps today's rule
//! ([`unlike`], symmetry.rs). And another net's escape on the escapes'
//! metal that crosses the wire's track within the two joins' windows meets
//! the piece, which is refused, naming the piece, with what to write
//! ([`Expander::crossings`]). A pair of the second pass that either undoes
//! keeps a via each, which the expansion makes by running again without it
//! (expand.rs, `expand_freeing`), and is refused nothing.

use std::collections::{BTreeMap, BTreeSet};

use cell_rust_proto::ledare::Rect;
use stick_frontend::variant::{Cuts, Def, Id, Item, Join, Released, StatementKind};
use stick_frontend::{DeviceKind, Span};

use super::run::{Part, Run};
use super::{Expander, Taken, facing};
use crate::contacts::{layer_of, window};

/// Two joins of a run, by their indices among what it takes, the lower
/// one's and the upper one's, that face each other too far off for one
/// via and too near across for a via each, or, in the second pass, for the
/// hand-off, and what they keep where the rule doesn't take them: today's
/// refusal, or of two that two vias can stand on, `None`, a via each.
pub(super) struct Candidate {
    pub lower: usize,
    pub upper: usize,
    pub refusal: Option<String>,
}

/// Which join of a pair of the second pass keeps the via
/// ([`Expander::kept`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kept {
    /// Either, as the first pass chooses.
    Either,
    Lower,
    Upper,
    /// Neither: the two ask for both, so the pair keeps a via each.
    Neither,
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
/// that reaches it, by their indices among what the run takes, and what
/// they keep where a statement's images or another net's escape undo it:
/// the refusal, or of a pair of the second pass, `None`, a via each.
pub(super) struct Pair {
    pub keeping: usize,
    pub reaching: usize,
    pub refusal: Option<String>,
    /// Whether the second pass takes it, which keeps the wire's run as it
    /// was with a via each: a junction at the reaching join's place on the
    /// wire's metal, which its turn's place holds, stands for its via.
    pub margin: bool,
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
    /// From the left edge of the two joins' windows to the right edge of
    /// either, as placed.
    pub span: (i64, i64),
    /// The upper join's place, the lower's and the reaching one's.
    pub upper: Span,
    pub lower: Span,
    pub reaching: Span,
    /// The keeping join's set and the reaching one's, in the diagram's
    /// words.
    pub keeping_set: String,
    pub reaching_set: String,
    /// What the two keep where the statements or another net's escape undo
    /// it: today's refusal, or, of a pair of the second pass, which two vias
    /// can stand on, `None`, a via each, for which the expansion runs again
    /// without the pair ([`Expander::today`]).
    pub refusal: Option<String>,
    /// Whether the two are gate straps, else contacts.
    pub gate: bool,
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
    /// on the metal `top` (the module's documentation); in the second pass,
    /// where `margin`, none of a wire that exports a pin, and the join that
    /// keeps the via as [`Self::kept`] says.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn reaching_pairs(
        &self,
        run: &Run,
        taken: &[Taken],
        twice: &[(Taken, usize)],
        candidates: &[Candidate],
        seats: &[Seat],
        top: Option<usize>,
        margin: bool,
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
        // The written joins that take the terminal `k`: its own, and another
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
        // A wire that exports a pin keeps a via each in the second pass: the
        // expansion holds the run's stops across, and the lowering chooses
        // its height, which one stack for two can move, and a parent lands
        // on the pin as drawn.
        let pinned = run.wire.is_some_and(|w| self.variant.wire(w).pin.is_some());
        if margin && pinned {
            return Vec::new();
        }
        let mut found = Vec::new();
        for c in candidates {
            let (lower, upper) = (&taken[c.lower], &taken[c.upper]);
            let kind = (lower.gate && upper.gate)
                || (lower.sd && upper.sd && !self.excepted(lower) && !self.excepted(upper));
            if !kind {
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
            let by_stops = if outer(l) {
                (c.lower, c.upper)
            } else {
                (c.upper, c.lower)
            };
            let (keeping, reaching) = if margin {
                match self.kept(run, &joins(c.lower), &joins(c.upper), &cuts) {
                    Kept::Either => by_stops,
                    Kept::Lower => (c.lower, c.upper),
                    Kept::Upper => (c.upper, c.lower),
                    Kept::Neither => continue,
                }
            } else {
                by_stops
            };
            // A pair of the second pass that a statement's images or another
            // net's escape undid keeps a via each ([`Expander::today`]).
            let turn = format!("{}/{}.turn", run.name, taken[reaching].contact.name);
            if margin && self.today.contains(&turn) {
                continue;
            }
            found.push(Pair {
                keeping,
                reaching,
                refusal: c.refusal.clone(),
                margin,
            });
        }
        found
    }

    /// Which join of a pair of the second pass keeps the via, of `run`, the
    /// pair whose lower join's terminal the written joins `lower` take and
    /// whose upper one's `upper` take, the first of each its own, each one's
    /// own `cuts` by its place in `cuts`. Two vias can stand on the pair, and
    /// the run keeps its stops across, the reaching join's a junction at its
    /// place (run.rs), so the shared via is drawn as the keeping join's own
    /// would be, where it keeps:
    ///
    /// - a matched device's, where that join's contact is a matched device's
    ///   metal and the other's isn't, and the descriptor gives a figure of
    ///   the escapes' metal or the wire's around their cut: gf180mcuD's via1
    ///   takes 120 nm of m1 and of m2 on every side, which the other's own
    ///   via didn't, beside metal whose place that via's pad held; sky130A's
    ///   none, as its figure is of li;
    /// - with the `cuts` that that join's written joins state and the
    ///   other's don't, which the text asked of its own via;
    /// - named by the `no_end_pads` statements whose `at` names that join,
    ///   where they are other than those that name the other.
    ///
    /// Each of these that holds asks for its join; where they ask for both,
    /// [`Kept::Neither`], and the pair keeps a via each; where none holds,
    /// [`Kept::Either`], the first pass's rule.
    fn kept(
        &self,
        run: &Run,
        lower: &[&Taken],
        upper: &[&Taken],
        cuts: &BTreeMap<Span, Option<Cuts>>,
    ) -> Kept {
        // Of each, whether it asks for the upper join.
        let mut asked: BTreeSet<bool> = BTreeSet::new();
        let (l, u) = (lower[0], upper[0]);
        let layer = layer_of(l.contact);
        let widens = self.pdk.cuts.get(layer).is_some_and(|(cut, ..)| {
            self.pdk.matched_enclosure(layer, cut) > 0
                || self.pdk.matched_enclosure(&run.layer, cut) > 0
        });
        if widens && l.contact.matched != u.contact.matched {
            asked.insert(u.contact.matched);
        }
        let stated = |joins: &[&Taken]| -> BTreeSet<Cuts> {
            joins
                .iter()
                .filter_map(|t| cuts.get(&t.range).copied().flatten())
                .collect()
        };
        // The first pass's condition holds: the two state the same or one
        // states none.
        let (by_lower, by_upper) = (stated(lower), stated(upper));
        if by_lower != by_upper {
            asked.insert(!by_upper.is_empty());
        }
        // The `no_end_pads` statements that name each, by their places.
        let naming = |joins: &[&Taken]| -> BTreeSet<u32> {
            self.variant
                .statements
                .iter()
                .filter(|s| match &s.kind {
                    StatementKind::NoEndPads { at, .. } => at.iter().any(|j| match j {
                        Released::Join { range, .. } => joins.iter().any(|t| t.range == *range),
                        Released::Via(_) => false,
                    }),
                    _ => false,
                })
                .map(|s| s.range.start)
                .collect()
        };
        let (of_lower, of_upper) = (naming(lower), naming(upper));
        if of_lower != of_upper {
            if of_lower.is_empty() {
                asked.insert(true);
            } else if of_upper.is_empty() {
                asked.insert(false);
            } else {
                return Kept::Neither;
            }
        }
        match (asked.contains(&false), asked.contains(&true)) {
            (false, false) => Kept::Either,
            (true, false) => Kept::Lower,
            (false, true) => Kept::Upper,
            (true, true) => Kept::Neither,
        }
    }

    /// Whether `t`, a row's source or drain contact, keeps today's rule
    /// whatever its pair: where its net is one that the block states
    /// resistance-critical, or where a MOSFET of its row with a source or a
    /// drain on its net is a member of one of the block's matched groups
    /// (decisions/routing.md, "Two rows' contacts, or two rows' gate
    /// straps, that face each other on one wire share one via, ...";
    /// proposals/shared_via_any_offset.md, "Decided", 2). By those intents,
    /// not by `Contact.matched`, which follows the enclosure that a
    /// `no_matched_enclosures` statement clears and that a device's other
    /// end on a resistance-critical net sets. The placed rows don't say
    /// which device a contact is of, so every device of the row that could
    /// own it is read: a matched group's member beside a device of none, on
    /// one net in one row, keeps every contact of that net in that row on
    /// today's rule. Of a band that is no row of transistors, true.
    fn excepted(&self, t: &Taken) -> bool {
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

    /// Refuses each reach whose piece another net's escape on the escapes'
    /// metal meets: one from a contact of a band on one side of the reach's
    /// track to a track on its other side, in the same frame, whose window
    /// stands within the two joins' windows across. It crosses the track
    /// where the piece runs, as it would cross a `strap` there; the refusal
    /// names the piece, at the reaching join and at the escape's join, and
    /// says to order the tracks so that the escape's track is on its own
    /// row's side, or to give each row's gate straps, or contacts, a track
    /// of their own. A reach of the second pass is refused nothing: its pair
    /// keeps a via each, as today, which the expansion runs again for
    /// ([`Expander::undone`]).
    pub(super) fn crossings(&mut self) {
        let at = |lines: &crate::lines::Lines, id: Id| lines.at.get(&id).copied();
        let mut found: Vec<(Span, String)> = Vec::new();
        let mut undone: BTreeSet<String> = BTreeSet::new();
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
                // A pair of the second pass keeps a via each, as today.
                if reach.refusal.is_none() {
                    undone.insert(reach.turn.clone());
                    continue;
                }
                let message = format!(
                    "the escape from one of {} to {}, on {}, crosses {} between one of {} and one \
                     of {}, which {} joins on one via by a piece along the track on {}, {}, and \
                     so meets the piece: order the tracks so that {} is on {}'s side of {}, or \
                     put each row's {} on a track of its own, and join the two tracks' wires of \
                     {:?} by the net's column",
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
                    if reach.gate {
                        "gate straps"
                    } else {
                        "contacts"
                    },
                    reach.net,
                );
                found.push((reach.reaching, message.clone()));
                found.push((escape.range, message));
            }
        }
        for (range, message) in found {
            self.fail(range, message);
        }
        self.undone.extend(undone);
    }

    /// Refuses, with today's refusal at both joins, every reach of a
    /// component of `linked`, the turns that the symmetry statements make
    /// each other's images, that holds a turn of `unlike`, a reach whose
    /// images don't reach the same way: all of them keep today's rule,
    /// which of a reach of the second pass is a via each, which the
    /// expansion runs again for ([`Expander::undone`]).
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
        let undone: Vec<String> = self
            .reaches
            .iter()
            .filter(|r| refused.contains(&r.turn) && r.refusal.is_none())
            .map(|r| r.turn.clone())
            .collect();
        self.undone.extend(undone);
        // Once at each two joins, as their refusal is said today.
        let mut found: Vec<(Span, Span, String)> = self
            .reaches
            .iter()
            .filter(|r| refused.contains(&r.turn))
            .filter_map(|r| Some((r.upper, r.lower, r.refusal.clone()?)))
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
