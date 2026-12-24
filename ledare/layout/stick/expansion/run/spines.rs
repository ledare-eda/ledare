// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The columns that stand over a set of the run's, in an `among` with it
//! ([`Spines`]), as a collector's spine does, and the contacts that they rise
//! from ([`Rises`]).

use std::collections::{BTreeMap, BTreeSet};

use stick_frontend::variant::{ContactSet, Def, Id};

use super::takes::Takes;
use super::{Expander, Held, Part, middle};

/// A column over a set of the run: its via, and its middle contact, or its
/// middle two, by their indices among what the run takes.
enum Spine {
    Contact(Id, usize),
    Gap(Id, usize, usize),
}

/// The columns over a set of the run, in an `among` with it.
#[derive(Default)]
pub(super) struct Spines {
    spines: Vec<Spine>,
    /// Their vias, a refused column's too.
    spined: BTreeSet<Id>,
    /// Of a column that rises from a contact on the axis that another
    /// half's join takes, the set that its `centred_on` names, in the
    /// diagram's words.
    axis: BTreeMap<Id, String>,
}

/// The columns that rise from a run's contacts, by the contacts' indices
/// among what the run takes.
pub(super) struct Rises {
    /// The column that rises from each contact, the first over it.
    pub first: BTreeMap<usize, Id>,
    /// The others over it too, each of which stands on its pin where all
    /// of them are on its layer.
    pub also: BTreeMap<usize, Vec<Id>>,
    /// The contacts that a column stands over a part of a set of.
    pub parted: BTreeSet<usize>,
}

impl Spines {
    /// Whether the column of `via` is over a set, or refused there.
    pub fn holds(&self, via: Id) -> bool {
        self.spined.contains(&via)
    }

    /// What the column of `via` stands on: the contact that its `centred_on`
    /// names, or the middle two that it stands between.
    pub fn stands_on(&self, via: Id) -> Vec<usize> {
        self.spines
            .iter()
            .filter_map(|s| match s {
                Spine::Contact(v, k) if *v == via => Some(vec![*k]),
                Spine::Gap(v, l, r) if *v == via => Some(vec![*l, *r]),
                _ => None,
            })
            .flatten()
            .collect()
    }

    /// The middle two contacts that the column of `via` stands between, if
    /// it stands between two.
    pub fn gap(&self, via: Id) -> Option<(usize, usize)> {
        self.spines.iter().find_map(|s| match s {
            Spine::Gap(v, l, r) if *v == via => Some((*l, *r)),
            _ => None,
        })
    }

    /// The set that the column of `via` stands over, in the diagram's words,
    /// where another half's join takes its contact on the axis.
    pub fn axis_set(&self, via: Id) -> Option<&String> {
        self.axis.get(&via)
    }

    /// The left one of each degenerate `Spine::Gap` whose two contacts stand
    /// at the same x (for example one axis contact taken twice by
    /// `centred_on`): its join is kept plain so no landing collapses onto a
    /// single junction.
    pub fn zero_gaps(&self, takes: &Takes) -> BTreeSet<usize> {
        let taken = &takes.taken;
        self.spines
            .iter()
            .filter_map(|s| match s {
                Spine::Gap(_, l, r) if *l == *r || middle(&taken[*l]) == middle(&taken[*r]) => {
                    Some(*l)
                }
                _ => None,
            })
            .collect()
    }
}

impl Rises {
    /// These, once each contact that is a key of `shared` shares the via of
    /// the one facing it: a column that rises from such a contact rises from
    /// that via, the upper contact's.
    pub fn on_shared_vias(self, shared: &BTreeMap<usize, usize>) -> Self {
        let from = |k: usize| shared.get(&k).copied().unwrap_or(k);
        Self {
            first: (self.first.into_iter())
                .map(|(k, via)| (from(k), via))
                .collect(),
            also: (self.also.into_iter())
                .map(|(k, vias)| (from(k), vias))
                .collect(),
            parted: self.parted.into_iter().map(from).collect(),
        }
    }
}

impl Expander<'_> {
    /// The columns over a set of what a run takes, `takes`.
    pub(super) fn find_spines(&mut self, takes: &Takes) -> Spines {
        let mut found = Spines::default();
        for (item, (kind, parts)) in takes.run.items.iter().enumerate() {
            if *kind != Held::Among {
                continue;
            }
            for part in parts {
                if let Part::Column(via) = part {
                    self.find_spine(takes, item, *via, &mut found);
                }
            }
        }
        found
    }

    /// The column of `via`, in the `among` of the run's item `item`, where
    /// it stands over a set in them.
    fn find_spine(&mut self, takes: &Takes, item: usize, via: Id, found: &mut Spines) {
        let run = takes.run;
        let variant = self.variant;
        let column = variant.via(via).column;
        // A column on the run's own layer, which `resolve` allows on
        // a row of cells' pins alone, stands on one of the pins in
        // its `among`, on its metal, or rises from the via at it
        // where the pin is below: of the set that its `centred_on` names,
        // or with none, of every set in its `among`.
        let flush = self.metal(&variant.column(column).layer) == self.metal(&run.layer);
        let over = variant.column(column).centred_on.as_ref();
        if over.is_none() && !flush {
            return;
        }
        let Some(members) = self.members_over(takes, item, column, over) else {
            return;
        };
        let n = members.len();
        // On its run's own layer it stands on one pin, as no metal of
        // the run's joins it between two.
        if flush && n != 1 {
            found.spined.insert(via);
            let how = if self.filterable(takes, &members) {
                "by `only`/`without` or a part of its set"
            } else {
                "by a part of its set"
            };
            self.fail(
                variant.thing(via).range,
                format!(
                    "{} is on {}, the layer of {}, so it stands on one of the pins in its \
                     `among`, on its metal, but they are {n} as placed: name the one that it \
                     stands on {how} in `centred_on`",
                    variant.name(column),
                    run.layer,
                    run.words,
                ),
            );
            return;
        }
        found.spines.push(if n % 2 == 1 {
            let (k, set) = members[n / 2];
            if set != takes.taken[k].set {
                found.axis.insert(via, set.to_string());
            }
            Spine::Contact(via, k)
        } else {
            Spine::Gap(via, members[n / 2 - 1].0, members[n / 2].0)
        });
        found.spined.insert(via);
    }

    /// The contacts that `column`, in the `among` of the run's item `item`,
    /// stands over, left to right, each by its index among what the run takes
    /// and with its set in the diagram's words: those that the joins in the
    /// `among` take of the set `over`, its `centred_on`, or with none, of
    /// every set in them. `None` where there is none, or where it is refused.
    fn members_over<'t>(
        &mut self,
        takes: &'t Takes,
        item: usize,
        column: Id,
        over: Option<&ContactSet>,
    ) -> Option<Vec<(usize, &'t str)>> {
        let taken = &takes.taken;
        let parts = &takes.run.items[item].1;
        // The joins in the `among` of the set, or of parts of it.
        let sets: Vec<usize> = (0..parts.len())
            .filter(|&j| match (&parts[j], over) {
                (
                    Part::Set {
                        of,
                        net,
                        gate: false,
                        ..
                    },
                    Some(over),
                ) => *of == over.of && *net == over.net,
                (Part::Set { gate: false, .. }, None) => true,
                _ => false,
            })
            .collect();
        if sets.is_empty() {
            return None;
        }
        // Resolve the complete contact set named by `centred_on` (including
        // unfiltered default-pin sets when an `among`'s joins use pin
        // filters) so expansion checks exact membership and places the
        // spine over the requested contacts alone.
        let chosen = match over {
            Some(over) => Some((over, self.contact_set(over, "the column")?)),
            None => None,
        };
        // The set's contacts that the joins in the `among` take,
        // left to right, each with its set in the diagram's words: a
        // contact on the axis that the other half's join takes first
        // is these joins' too, by the via that the two share.
        let mut members: Vec<(usize, &str)> = (0..taken.len())
            .filter(|&k| taken[k].item == item && sets.contains(&taken[k].part))
            .map(|k| (k, taken[k].set.as_str()))
            .chain(
                (takes.twice.iter())
                    .filter(|(t, _)| t.item == item && sets.contains(&t.part))
                    .map(|(t, u)| (*u, t.set.as_str())),
            )
            .collect();
        members.sort_by_key(|&(k, _)| middle(&taken[k]));
        // A part's contacts that the joins in the `among` don't take, as
        // another of the set's joins does, where the column can't
        // stand: `resolve` refuses a whole set's on the text.
        if let Some((over, chosen)) = chosen {
            let outside: Vec<&str> = chosen
                .iter()
                .filter(|c| {
                    !members
                        .iter()
                        .any(|&(k, _)| taken[k].contact.name == c.name)
                })
                .map(|c| c.name.as_str())
                .collect();
            if !outside.is_empty() {
                self.fail(
                    over.range,
                    format!(
                        "{}'s `centred_on` names {}, which the joins in its `among` \
                         don't take: a column stands over contacts that its `among` \
                         holds, so list it with the part's join that takes them, or \
                         name in `centred_on` contacts of the joins in its `among`",
                        self.variant.name(column),
                        outside.join(", ")
                    ),
                );
                return None;
            }
            members.retain(|&(k, _)| chosen.iter().any(|c| c.name == taken[k].contact.name));
        }
        (!members.is_empty()).then_some(members)
    }

    /// Whether `only` or `without` can name one of `members`, pins of a row
    /// of cells: of several pins, none of them a subcell's.
    fn filterable(&self, takes: &Takes, members: &[(usize, &str)]) -> bool {
        let distinct_pins: BTreeSet<(&str, &str)> = members
            .iter()
            .map(|&(k, _)| {
                let c = takes.taken[k].contact;
                (c.device.as_str(), c.terminal.as_str())
            })
            .filter(|(d, t)| !d.is_empty() && !t.is_empty())
            .collect();
        distinct_pins.len() > 1
            && members.iter().all(|&(k, _)| {
                !matches!(
                    &self.variant.thing(takes.taken[k].band).def,
                    Def::Cells(c) if c.subcell.is_some()
                )
            })
    }

    /// The columns of `spines` that rise from a contact each.
    pub(super) fn rises(&self, spines: &Spines) -> Rises {
        let mut found = Rises {
            first: BTreeMap::new(),
            also: BTreeMap::new(),
            parted: BTreeSet::new(),
        };
        for spine in &spines.spines {
            let Spine::Contact(via, k) = spine else {
                continue;
            };
            let column = self.variant.via(*via).column;
            let over = self.variant.column(column).centred_on.as_ref();
            if over.is_some_and(|over| !over.parts.is_empty() || over.pins.is_some()) {
                found.parted.insert(*k);
            }
            if found.first.contains_key(k) {
                found.also.entry(*k).or_default().push(*via);
            } else {
                found.first.insert(*k, *via);
            }
        }
        found
    }
}
