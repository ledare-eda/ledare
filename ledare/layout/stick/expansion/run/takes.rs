// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a run takes ([`Takes`]): the contacts, gate straps and terminals of
//! its joins' sets, as the rows place them, and in which `among` of the text each
//! stands.

use std::collections::BTreeMap;

use stick_frontend::Span;
use stick_frontend::variant::{Id, Of};

use super::super::feet::among_with_column;
use super::super::{DuplicateContact, classify_duplicate_contact};
use super::{Expander, Held, Part, Run, Taken, holds_set, middle};

/// What a run takes, each contact known to the run's later steps by its index
/// in `taken`.
pub(super) struct Takes<'r, 'a> {
    pub run: &'r Run,
    /// Each set's contacts left to right, of its parts too, the sets in
    /// the order in which the run holds them.
    pub taken: Vec<Taken<'a>>,
    /// The second occurrences of contacts on the frame's axis, each with the
    /// index of the first ([`Expander::take_joins`]), whose via is the second's
    /// join's too.
    pub twice: Vec<(Taken<'a>, usize)>,
    /// The group of each set's join, and of each column that lands on the run, by
    /// its item and its part ([`groups`]).
    group: BTreeMap<(usize, usize), usize>,
}

/// The contacts between two columns, by the sets' items and parts: a column on
/// its own, an end or a rail that the run passes through starts another group.
fn groups(run: &Run) -> BTreeMap<(usize, usize), usize> {
    let mut group = BTreeMap::new();
    let mut at = 0;
    for (i, (kind, parts)) in run.items.iter().enumerate() {
        let lands = match kind {
            Held::Alone => false,
            Held::Among => holds_set(parts),
            Held::Open => true,
        };
        for (j, part) in parts.iter().enumerate() {
            match part {
                Part::Set { .. } => {
                    group.insert((i, j), at);
                }
                Part::Column(_) if lands => {
                    group.insert((i, j), at);
                }
                _ => at += 1,
            }
        }
    }
    group
}

/// Whether `a` and `b` are the two halves of one row.
fn halves(a: &Of, b: &Of) -> bool {
    a.band == b.band && a.half.is_some() && b.half.is_some() && a.half != b.half
}

impl<'a> Takes<'_, 'a> {
    /// The group of the run's stops between two columns that `t` is in.
    pub fn group_of(&self, t: &Taken) -> Option<usize> {
        self.group.get(&(t.item, t.part)).copied()
    }

    /// The group that the column of `via`, which lands on the run, stands in.
    pub fn group_of_column(&self, via: Id) -> Option<usize> {
        self.group.iter().find_map(|(&(i, j), &group)| {
            let (_, parts) = self.run.items.get(i)?;
            matches!(parts.get(j)?, Part::Column(v) if *v == via).then_some(group)
        })
    }

    /// Each written occurrence of a contact, with the contact's index: each
    /// contact's first, then the second ones on the frame's axis (`twice`).
    pub fn occurrences(&self) -> impl Iterator<Item = (&Taken<'a>, usize)> {
        let again = self.twice.iter().map(|(t, u)| (t, *u));
        (self.taken.iter().enumerate())
            .map(|(k, t)| (t, k))
            .chain(again)
    }

    /// The written occurrences of contact `k`: the first, and those on the
    /// frame's axis that it is taken by again.
    pub fn occurrences_of(&self, k: usize) -> impl Iterator<Item = &Taken<'a>> {
        let again = self.twice.iter().filter(move |(_, u)| *u == k);
        std::iter::once(&self.taken[k]).chain(again.map(|(t, _)| t))
    }

    /// The places of the joins that take contact `k`, the first's first.
    pub fn ranges_of(&self, k: usize) -> Vec<Span> {
        self.occurrences_of(k).map(|t| t.range).collect()
    }

    /// Whether a join that takes contact `k` is in an `among` with a column.
    pub fn in_among(&self, k: usize) -> bool {
        self.occurrences_of(k)
            .any(|t| among_with_column(self.run, t.item).is_some())
    }

    /// The `among`-with-column item that `k` stands in (`Some(Some(i))`),
    /// `Some(None)` where it stands in no such `among`, or `None` where a
    /// second occurrence on the frame's axis (`twice`) puts it in two
    /// different `among`s (or in an `among` once and outside once), so it
    /// pairs with none.
    pub fn among_slot(&self, k: usize) -> Option<Option<usize>> {
        let mut slots = self
            .occurrences_of(k)
            .map(|t| among_with_column(self.run, t.item));
        let first = slots.next()?;
        slots.all(|slot| slot == first).then_some(first)
    }

    /// Why the run doesn't take `t`, whose contact `earlier` takes already, by
    /// a join that is no other half's in `t`'s group.
    fn repeated(&self, earlier: &Taken, t: &Taken) -> String {
        let words = &self.run.words;
        let (one, other) = (&earlier.set, &t.set);
        if halves(&earlier.of, &t.of) {
            format!(
                "{words} takes the contact on the axis twice, by {one} and by {other}, written \
                 apart: it lands on a contact once, so write the two joins next to each other"
            )
        } else if one == other {
            format!(
                "{words} takes {one} twice: it lands on a contact once, so take them by one join"
            )
        } else {
            format!(
                "{words} takes a contact twice, by {one} and by {other}: it lands on a contact \
                 once, so take each by one join"
            )
        }
    }

    /// The contact that takes `t`'s place already, and whether `t` is its
    /// second occurrence on the frame's axis, taken by the joins of both
    /// halves of its row in one group.
    fn earlier(&self, t: &Taken) -> Option<(usize, bool)> {
        let same = |u: &Taken| u.contact.name == t.contact.name;
        let of_both_halves = self
            .taken
            .iter()
            .position(|u| same(u) && self.group_of(u) == self.group_of(t) && halves(&u.of, &t.of));
        match of_both_halves {
            Some(u) => Some((u, true)),
            None => self.taken.iter().position(same).map(|u| (u, false)),
        }
    }
}

impl<'a> Expander<'a> {
    /// What `run` takes. A contact or gate strap on the frame's axis, which
    /// is in both halves of its row (stick_format.md, "Halves"), that the
    /// joins of both halves take in one group, is taken once, by the first:
    /// its via is the other join's too, provided both joins agree on
    /// `continues`. Conflicting `continues` requests and other duplicate
    /// contacts across joins of one wire or strap are refused, those that a
    /// join repeats together.
    pub(super) fn take_joins<'r>(&mut self, run: &'r Run) -> Takes<'r, 'a> {
        let mut takes = Takes {
            run,
            taken: Vec::new(),
            twice: Vec::new(),
            group: groups(run),
        };
        let mut repeats: Vec<Span> = Vec::new();
        for t in self.take_sets(run) {
            let Some((u, opposite_halves)) = takes.earlier(&t) else {
                takes.taken.push(t);
                continue;
            };
            let earlier = &takes.taken[u];
            match classify_duplicate_contact(
                &run.words,
                t.contact,
                earlier.range,
                &earlier.set,
                earlier.filtered,
                earlier.contact.checked_pin,
                earlier.continues,
                t.range,
                &t.set,
                t.filtered,
                t.continues,
                opposite_halves,
            ) {
                DuplicateContact::DeduplicateAxis => takes.twice.push((t, u)),
                DuplicateContact::ConflictingContinues { span, message }
                | DuplicateContact::Overlapping { span, message } => self.fail(span, message),
                DuplicateContact::Repeated if repeats.contains(&t.range) => {}
                DuplicateContact::Repeated => {
                    repeats.push(t.range);
                    self.fail(t.range, takes.repeated(earlier, &t));
                }
            }
        }
        takes
    }

    /// The contacts that the sets of `run` hold, each occurrence of one:
    /// each set's left to right, of its parts too, the sets in the order
    /// in which the run holds them.
    fn take_sets(&mut self, run: &Run) -> Vec<Taken<'a>> {
        let mut taken: Vec<Taken<'a>> = Vec::new();
        // What asks for its joins' contacts, as a refusal of a region drawn
        // without a contact names it.
        let by = if run.wire.is_some() {
            "the wire"
        } else {
            "the strap"
        };
        // The first join of each set as the run holds them, which its parts'
        // contacts make one point of.
        let mut keys: BTreeMap<(Of, &str, bool), Span> = BTreeMap::new();
        let mut order: Vec<Span> = Vec::new();
        for (i, (_, parts)) in run.items.iter().enumerate() {
            for (j, part) in parts.iter().enumerate() {
                if let Part::Set {
                    of,
                    net,
                    gate,
                    parts,
                    pins,
                    continues,
                    range,
                } = part
                {
                    let key = *keys.entry((*of, net.as_str(), *gate)).or_insert(*range);
                    if key == *range {
                        order.push(key);
                    }
                    let found = self.take(
                        run.track,
                        of,
                        net,
                        *gate,
                        parts,
                        pins.as_ref(),
                        *continues,
                        *range,
                        (i, j),
                        by,
                    );
                    taken.extend(found.into_iter().map(|t| Taken { key, ..t }));
                }
            }
        }
        let place = |key: Span| order.iter().position(|&k| k == key);
        taken.sort_by_key(|t| (place(t.key), middle(t)));
        taken
    }
}
