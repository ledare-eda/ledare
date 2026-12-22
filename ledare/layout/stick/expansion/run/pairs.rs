// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Which of a wire's joins that face each other across it pair in a
//! construction of the catalogue's (opposing.rs), the lowering choosing how
//! it joins them ([`Pairs`]):
//!
//! - of two rows' contacts, or two rows' gate straps (facing.rs, `face`), two
//!   that stand aligned for one via over both share it, but where the pair of
//!   them opens as a site ([`Pairing::opened`]); else, each the other's nearest
//!   of its row, on one layer below the wire's and in the same brackets with
//!   a column (or neither in such brackets), they pair;
//! - of two rows of capacitor units' feet (facing.rs, `feet_face`;
//!   decisions/routing.md, "Two rows of capacitor units' feet that face each
//!   other on one wire are joined as the construction catalogue offers, ..."),
//!   two feet in the same brackets with a column (or neither in such
//!   brackets), under no column, below the wire's layer and in no group that
//!   holds a terminal on the wire's own metal may pair. Two whose windows
//!   overlap, each with the other alone, share one plain via, the first
//!   written's (feet.rs), but where neither is in brackets with a column and
//!   the pair of them opens, when they pair as any two do; else, each the
//!   other's nearest across, they pair within the family's envelope, a site of
//!   `facing_feet_on_track`, and beyond it each keeps a via of its own, a stop
//!   of the run, as it did before the catalogue.

use std::collections::{BTreeMap, BTreeSet};

use stick_frontend::variant::{Id, Side};

use super::super::opposing;
use super::accesses::site_access;
use super::ends::Ends;
use super::facing::{Facing, face, feet_face};
use super::spines::{Rises, Spines};
use super::takes::Takes;
use super::{Construction, Expander, Made, Part, Plan, Taken, middle};
use crate::contacts::{layer_of, window};

/// Two of a run's joins that a construction joins, by their indices among
/// what the run takes.
pub(super) struct Pair {
    pub lower: usize,
    pub upper: usize,
    /// Its family: the feet's, else of a wire of the two alone the direct
    /// one, else the on-track one.
    pub family: &'static str,
    /// Its construction's name, or `None` where it is refused.
    pub site: Option<String>,
    /// Whether the two stand aligned, and a trigger opened them.
    pub opened: bool,
}

/// The run's pairs, which share no join.
#[derive(Default)]
pub(super) struct Pairs {
    pub all: Vec<Pair>,
}

/// The aligned pairs of a wire's, each two joins that stand aligned, each with
/// the other alone.
#[derive(Default)]
struct Opened {
    /// Those that open as sites: the lower join, then the upper one.
    pairs: Vec<(usize, usize)>,
    /// The one via of each of the others, and of an aligned upper join that
    /// several of the row below share, by its name, with its construction's
    /// name where it could open as a site (`Expander::aligned_plain`).
    plain: Vec<(String, Option<String>)>,
}

/// What the pairing of the joins of `wire` reads.
struct Pairing<'p, 'a> {
    expander: &'p Expander<'a>,
    wire: Id,
    takes: &'p Takes<'p, 'a>,
    rises: &'p Rises,
    facing: &'p Facing,
    /// The contacts of [`Spines::zero_gaps`].
    zero_gaps: BTreeSet<usize>,
    /// The places of [`outside_brackets`].
    outside: BTreeMap<usize, Vec<i64>>,
}

/// Of each item of the run that is brackets with a column, the places across
/// of the joins of its group that are written outside those brackets, each
/// once, left to right; none where there is none.
///
/// A pair inside brackets with a column must not straddle such a join:
/// otherwise `brackets::stand` could keep only one of the pair as eligible
/// (`first == last`), leaving a landing with a single junction end. Found
/// once, so that the check of a pair is O(1) where a bracket has no outside
/// joins in its group and O(log K) otherwise.
fn outside_brackets(takes: &Takes) -> BTreeMap<usize, Vec<i64>> {
    let mut found = BTreeMap::new();
    for (item, (bracket, parts)) in takes.run.items.iter().enumerate() {
        if !(*bracket && parts.iter().any(|p| matches!(p, Part::Column(_)))) {
            continue;
        }
        let Some((inside, _)) = takes.occurrences().find(|(t, _)| t.item == item) else {
            continue;
        };
        let group = takes.group_of(inside);
        let mut xs: Vec<i64> = takes
            .occurrences()
            .filter(|(t, _)| t.item != item && takes.group_of(t) == group)
            .map(|(_, k)| middle(&takes.taken[k]))
            .collect();
        xs.sort_unstable();
        xs.dedup();
        if !xs.is_empty() {
            found.insert(item, xs);
        }
    }
    found
}

impl Pair {
    /// The via slot of its upper join, or of its lower one, which the
    /// statements and the symmetry statements name; none of a wire of the two
    /// alone, or of a pair refused.
    fn slot(&self, upper: bool) -> Option<String> {
        let site = self.site.as_ref()?;
        (self.family != constructions::DIRECT)
            .then(|| constructions::slot_name(site, if upper { "upper_via" } else { "lower_via" }))
    }
}

impl Pairs {
    /// The pair that join `k` is of, by its place, and whether `k` is its
    /// upper join.
    pub fn of(&self, k: usize) -> Option<(usize, bool)> {
        self.all.iter().enumerate().find_map(|(p, pair)| {
            (pair.upper == k || pair.lower == k).then_some((p, pair.upper == k))
        })
    }

    /// The via of join `k`, a paired one: its construction's slot.
    pub fn slot_of(&self, k: usize) -> Option<String> {
        let (p, upper) = self.of(k)?;
        self.all[p].slot(upper)
    }
}

impl<'a> Pairing<'_, 'a> {
    fn taken(&self, k: usize) -> &Taken<'a> {
        &self.takes.taken[k]
    }

    /// How far right of join `k` join `u` stands, across.
    fn across(&self, k: usize, u: usize) -> i64 {
        middle(self.taken(u)) - middle(self.taken(k))
    }

    /// The name of the construction of `lower` and `upper`.
    fn site(&self, lower: usize, upper: usize) -> String {
        format!(
            "{}/{}-{}",
            self.takes.run.name,
            self.taken(upper).contact.name,
            self.taken(lower).contact.name
        )
    }

    /// The name of the plain via of join `k`.
    fn via(&self, k: usize) -> String {
        format!("{}/{}.via", self.takes.run.name, self.taken(k).contact.name)
    }

    /// Whether join `k` may pair at all: under no column, neither rising from
    /// it nor standing between it and another at its place, in the same
    /// brackets wherever it is written, below the wire's layer, and in no
    /// group that holds a terminal on the wire's own metal.
    fn may_pair(&self, k: usize) -> bool {
        self.takes.bracket_slot(k).is_some()
            && !self.rises.first.contains_key(&k)
            && !self.zero_gaps.contains(&k)
            && self.expander.below_run(self.takes.run, self.taken(k))
            && !(self.facing.pin_groups).contains(&self.takes.group_of(self.taken(k)))
    }

    /// Whether `lower` and `upper` are the wire's joins alone, with no column,
    /// end, edge, pin or width, no statement that names their vias and no
    /// order that holds its run (`Expander::run_ordered`): the whole
    /// connection is the construction's, and the run makes nothing.
    fn alone(&self, lower: usize, upper: usize) -> bool {
        let (expander, run) = (self.expander, self.takes.run);
        self.takes.taken.len() == 2
            && self.takes.twice.is_empty()
            && run.to.is_empty()
            && !expander.variant.is_interface_exported(self.wire)
            && expander.stated_width(&run.net, &run.layer).is_none()
            && run
                .items
                .iter()
                .all(|(_, parts)| parts.iter().all(|p| matches!(p, Part::Set { .. })))
            && ![lower, upper]
                .iter()
                .any(|&k| expander.names_via(self.wire, self.taken(k).range))
            && !expander.run_ordered(self.wire)
    }

    /// Which aligned pairs open as sites, and which share one plain via.
    fn opened(&self) -> Opened {
        let mut found = Opened::default();
        let windows_differ = |lower: usize, upper: usize| {
            let w = window(self.taken(lower).contact);
            let v = window(self.taken(upper).contact);
            (w.x0, w.x1) != (v.x0, v.x1)
        };
        // Two contacts or gate straps open too where another net's escape
        // crowds the via (`Expander::crowded`) and the windows differ across,
        // so that a via each, or one reached, may stand outside where they
        // overlap, or the wire is the two alone, whose direct construction
        // may join them on their own metal with no via. Uncrowded aligned
        // pairs of one window keep one plain via, which their site's `aligned`
        // would draw as well.
        for (lower, upper) in couples(&self.facing.aligned, |k| {
            self.taken(k).side == Some(Side::Up)
        }) {
            let crowded = || {
                (self.expander).crowded(self.taken(lower), self.taken(upper))
                    && (windows_differ(lower, upper) || self.alone(lower, upper))
            };
            self.open(lower, upper, self.via(upper), crowded, &mut found);
        }
        // A many-to-one aligned upper join's via, which no pair opens.
        for (&u, lower) in &self.facing.aligned {
            if self.taken(u).side == Some(Side::Down) && lower.len() != 1 {
                found.plain.push((self.via(u), None));
            }
        }
        // Two feet open too where their windows differ across, so that the
        // one via may not fit where they overlap.
        for (lower, upper) in couples(&self.facing.overlapping_feet, |k| {
            self.taken(k).foot == Some(Side::Up)
        }) {
            let apart = || windows_differ(lower, upper);
            // The via that the two share is the first written's.
            let via = self.via(lower.min(upper));
            self.open(lower, upper, via, apart, &mut found);
        }
        found
    }

    /// Adds `lower` and `upper`, which stand aligned, each with the other alone,
    /// to `found`, as a pair that opens as a site or by the plain via that they
    /// share, `via` (decisions/routing.md, "Two rows' contacts, or two rows'
    /// gate straps, that face each other on one wire are joined as the
    /// construction catalogue offers, ..."). Two that could pair as any two do,
    /// in no brackets with a column, open where a pass opens them for their
    /// symmetry's sake (`opposing::Aligned`), unless one keeps them plain;
    /// where the statements ask their two vias two ways
    /// (`Expander::asks_apart`); or where they are `triggered`.
    fn open(
        &self,
        lower: usize,
        upper: usize,
        via: String,
        triggered: impl FnOnce() -> bool,
        found: &mut Opened,
    ) {
        let aligned = self.expander.aligned;
        let site = self.site(lower, upper);
        let layer = layer_of(self.taken(lower).contact);
        let could = [lower, upper]
            .iter()
            .all(|&k| self.may_pair(k) && !self.takes.in_brackets(k))
            && layer_of(self.taken(upper).contact) == layer
            && !aligned.demote.contains(&site);
        if !could {
            found.plain.push((via, None));
            return;
        }
        let run = self.takes.run;
        let opens = aligned.promote.contains(&site)
            || self.expander.asks_apart(
                self.wire,
                &self.takes.ranges_of(lower),
                &self.takes.ranges_of(upper),
                &run.net,
                layer,
                &run.layer,
            )
            || triggered();
        if opens {
            found.pairs.push((lower, upper));
        } else {
            found.plain.push((via, Some(site)));
        }
    }

    /// The pairs that [`opposing::nearest`] chooses among, each the lower
    /// join, the upper one and how far apart across they stand.
    fn candidates(&self, opened: &Opened) -> Vec<(usize, usize, i64)> {
        // An opened aligned pair is a candidate of its two joins alone, so
        // that each is the other's nearest.
        let mut found: Vec<(usize, usize, i64)> = (opened.pairs.iter())
            .map(|&(k, u)| (k, u, self.across(k, u).abs()))
            .collect();
        self.apart(&self.facing.aligned, face, &mut found);
        self.apart(&self.facing.overlapping_feet, feet_face, &mut found);
        found
    }

    /// Adds to `found` each two joins that `face` each other apart, both free
    /// to pair, on one layer and in the same brackets with a column or in none:
    /// neither is a key of `aligned`, those that stand aligned with another,
    /// and two in brackets stand at two places with no join of their group
    /// that is written outside them between ([`outside_brackets`]).
    fn apart(
        &self,
        aligned: &BTreeMap<usize, Vec<usize>>,
        face: impl Fn(&Takes, &Taken, &Taken) -> bool,
        found: &mut Vec<(usize, usize, i64)>,
    ) {
        let free: Vec<usize> = (0..self.takes.taken.len())
            .filter(|&k| self.may_pair(k) && !aligned.contains_key(&k))
            .collect();
        for &k in &free {
            for &u in &free {
                let (lower, upper) = (self.taken(k), self.taken(u));
                if !face(self.takes, lower, upper)
                    || self.takes.bracket_slot(k) != self.takes.bracket_slot(u)
                    || layer_of(upper.contact) != layer_of(lower.contact)
                {
                    continue;
                }
                let apart = self.across(k, u).abs();
                if self.takes.in_brackets(k) && (apart == 0 || self.straddles(k, u)) {
                    continue;
                }
                found.push((k, u, apart));
            }
        }
    }

    /// Whether a join written outside the brackets that `k` and `u` are in
    /// stands at or between them ([`outside_brackets`]).
    fn straddles(&self, k: usize, u: usize) -> bool {
        let Some(Some(item)) = self.takes.bracket_slot(k) else {
            return false;
        };
        let Some(outside) = self.outside.get(&item) else {
            return false;
        };
        let (a, b) = (middle(self.taken(k)), middle(self.taken(u)));
        let (lo, hi) = (a.min(b), a.max(b));
        let idx = outside.partition_point(|&x| x < lo);
        outside.get(idx).is_some_and(|&x| x <= hi)
    }

    /// Whether `lower` and `upper` stand near enough to pair. Two feet that
    /// don't open aligned stand within the feet's family's envelope, its pitch
    /// the plates' metal's; beyond it each keeps its own via. Likewise two
    /// contacts or gate straps in brackets with a column: beyond
    /// `opposing_joins_on_track`'s envelope, each keeps its own plain via as a
    /// stop of the run, so distant bracketed joins need neither anchor
    /// junctions nor fallback sites.
    fn near(&self, lower: usize, upper: usize, opened: &Opened) -> bool {
        let family = if self.taken(lower).foot.is_some() {
            if opened.pairs.contains(&(lower, upper)) {
                return true;
            }
            constructions::FEET_ON_TRACK
        } else if self.takes.in_brackets(lower) {
            constructions::ON_TRACK
        } else {
            return true;
        };
        let pitch = self.expander.pitch(layer_of(self.taken(lower).contact));
        constructions::family(family)
            .is_ok_and(|f| constructions::opens(f, pitch, self.across(lower, upper)))
    }

    /// The pair of `lower` and `upper`.
    fn pair(&self, (lower, upper): (usize, usize), opened: &Opened) -> Pair {
        Pair {
            lower,
            upper,
            family: if self.taken(lower).foot.is_some() {
                constructions::FEET_ON_TRACK
            } else if self.alone(lower, upper) {
                constructions::DIRECT
            } else {
                constructions::ON_TRACK
            },
            site: Some(self.site(lower, upper)),
            opened: opened.pairs.contains(&(lower, upper)),
        }
    }
}

/// Each two of `aligned` that stand aligned each with the other alone, the
/// lower one, as `is_lower` tells, first.
fn couples<'f>(
    aligned: &'f BTreeMap<usize, Vec<usize>>,
    is_lower: impl Fn(usize) -> bool + 'f,
) -> impl Iterator<Item = (usize, usize)> + 'f {
    aligned.iter().filter_map(move |(&k, others)| {
        let &[u] = others.as_slice() else {
            return None;
        };
        (is_lower(k) && aligned.get(&u).is_some_and(|ks| ks.len() == 1)).then_some((k, u))
    })
}

impl Expander<'_> {
    /// The pairs of the joins of a wire, which `takes` them, its columns over
    /// them `spines` and `rises`; none of a strap's. It keeps the plain via of
    /// each aligned pair that doesn't open (`Expander::aligned_plain`).
    pub(super) fn pair_joins(
        &mut self,
        takes: &Takes,
        spines: &Spines,
        rises: &Rises,
        facing: &Facing,
    ) -> Pairs {
        let Some(wire) = takes.run.wire else {
            return Pairs::default();
        };
        self.find_escaping_once();
        let pairing = Pairing {
            expander: self,
            wire,
            takes,
            rises,
            facing,
            zero_gaps: spines.zero_gaps(takes),
            outside: outside_brackets(takes),
        };
        let opened = pairing.opened();
        let mut pairs: Vec<Pair> = opposing::nearest(&pairing.candidates(&opened))
            .into_iter()
            .filter(|&(k, u)| pairing.near(k, u, &opened))
            .map(|pair| pairing.pair(pair, &opened))
            .collect();
        self.aligned_plain.extend(opened.plain);
        for pair in &mut pairs {
            if !self.claim_pair(takes, pair) {
                pair.site = None;
            }
        }
        Pairs { all: pairs }
    }

    /// Takes the names of `pair`'s construction and of its via slots, or
    /// refuses them ([`Expander::claim`]).
    fn claim_pair(&mut self, takes: &Takes, pair: &Pair) -> bool {
        let (upper, lower) = (takes.taken[pair.upper].range, takes.taken[pair.lower].range);
        let slots = [(pair.slot(true), upper), (pair.slot(false), lower)];
        pair.site
            .as_ref()
            .is_some_and(|site| self.claim(site, upper))
            && slots
                .iter()
                .all(|(slot, range)| slot.as_ref().is_none_or(|slot| self.claim(slot, *range)))
    }

    /// Records each pair of the run of `plan`, which the constructions make a
    /// site of the graph or its family's fallback once every statement is
    /// written (opposing.rs): on a track, its vias land between two nodes, of
    /// `ends`, of one straight run of the run as `made`. `envelope` is that of
    /// the wire's other contacts' accesses.
    pub(super) fn write_pairs(
        &mut self,
        plan: &Plan,
        made: &Made,
        ends: &Ends,
        envelope: &[String],
    ) {
        let run = plan.takes.run;
        for (p, pair) in plan.pairs.all.iter().enumerate() {
            let Some(site) = pair.site.clone() else {
                continue;
            };
            let upper = &plan.takes.taken[pair.upper];
            let lower = &plan.takes.taken[pair.lower];
            let track = if pair.family == constructions::DIRECT {
                None
            } else {
                let Some((left, right)) = ends.around(Construction::Pair(p)) else {
                    continue;
                };
                if !made.one_run_holds(&left, &right) {
                    let message = format!(
                        "the vias of one of {} and one of {} land on {} between {left} and \
                         {right}, but no straight run of it holds both, as the lowering finds \
                         them: a fault of the expansion's",
                        upper.set, lower.set, run.words
                    );
                    self.fail(upper.range, message);
                    continue;
                }
                Some((left, right))
            };
            let end = |k: usize| opposing::End {
                pin: plan.takes.taken[k].contact.name.clone(),
                origin_pin: self.origin_pin(&plan.takes.taken[k]),
                joins: plan.takes.ranges_of(k),
                set: plan.takes.taken[k].set.clone(),
            };
            let escape = layer_of(upper.contact).to_string();
            let feet = pair.family == constructions::FEET_ON_TRACK;
            self.opposing.push(opposing::Opposing {
                site,
                family: pair.family,
                net: run.net.clone(),
                upper: end(pair.upper),
                lower: end(pair.lower),
                pitch: self.pitch(&escape),
                escape,
                wire: run.layer.clone(),
                track,
                offset: middle(upper) - middle(lower),
                allowed: if feet {
                    self.feet_allowed(upper, lower)
                } else {
                    self.allowed(upper, lower)
                },
                accesses: if feet {
                    BTreeMap::new()
                } else {
                    [
                        ("upper_pin".to_string(), site_access(upper, envelope)),
                        ("lower_pin".to_string(), site_access(lower, envelope)),
                    ]
                    .into()
                },
                words: run.words.clone(),
                promoted: pair.opened,
            });
        }
    }
}
