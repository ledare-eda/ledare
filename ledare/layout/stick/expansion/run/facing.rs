// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Which of a wire's joins face each other across it ([`Facing`]), one of the
//! row below with one of the row above, and which of those share one via
//! ([`Facing::shared_vias`]). Which pair in a construction is pairs.rs's.

use std::collections::{BTreeMap, BTreeSet};

use stick_frontend::variant::Side;

use super::super::opposing;
use super::pairs::Pairs;
use super::spines::Rises;
use super::takes::Takes;
use super::{Expander, Run, Taken};
use crate::contacts::{layer_of, window};

/// How the joins of a run stand to each other across it, by their indices
/// among what the run takes.
pub(super) struct Facing {
    /// Of each contact or gate strap that stands aligned with one that faces
    /// it, for one via over both (`opposing::aligned`), those that it stands
    /// aligned with.
    pub aligned: BTreeMap<usize, Vec<usize>>,
    /// Of each foot whose window overlaps that of one that faces it, those
    /// that it overlaps.
    pub overlapping_feet: BTreeMap<usize, Vec<usize>>,
    /// The groups that hold a terminal on the wire's own metal (which enters
    /// the run as a `Pin` stop, not a via, junction or boundary): `Via.on`
    /// cannot name a `Pin` endpoint (`proofs::checked`), so pairs in such a
    /// group keep ordinary vias rather than landing via a construction site.
    pub pin_groups: BTreeSet<Option<usize>>,
}

/// Whether `lower` and `upper`, of two rows, face each other across the wire,
/// of one kind (a contact with a contact, a gate strap with a gate strap,
/// never one with the other) and in one group.
pub(super) fn face(takes: &Takes, lower: &Taken, upper: &Taken) -> bool {
    lower.side == Some(Side::Up)
        && upper.side == Some(Side::Down)
        && (lower.sd || lower.gate)
        && upper.sd == lower.sd
        && upper.gate == lower.gate
        && upper.band != lower.band
        && takes.group_of(upper) == takes.group_of(lower)
}

/// Whether `lower` and `upper`, feet of two rows of capacitor units, face
/// each other across the wire, the upper row's legs leaving down and the lower
/// one's up, on one metal and in one group.
pub(super) fn feet_face(takes: &Takes, lower: &Taken, upper: &Taken) -> bool {
    lower.foot == Some(Side::Up)
        && upper.foot == Some(Side::Down)
        && upper.band != lower.band
        && takes.group_of(upper) == takes.group_of(lower)
        && layer_of(upper.contact) == layer_of(lower.contact)
}

/// Whether the windows of `a` and `b` overlap across.
fn overlap(a: &Taken, b: &Taken) -> bool {
    let (w, v) = (window(a.contact), window(b.contact));
    w.x0 < v.x1 && v.x0 < w.x1
}

/// Of each of `taken` that `partner` with another, those that it does with.
fn partners(
    taken: &[Taken],
    partner: impl Fn(&Taken, &Taken) -> bool,
) -> BTreeMap<usize, Vec<usize>> {
    let mut found: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (k, lower) in taken.iter().enumerate() {
        for (u, upper) in taken.iter().enumerate() {
            if partner(lower, upper) {
                found.entry(k).or_default().push(u);
                found.entry(u).or_default().push(k);
            }
        }
    }
    found
}

impl Facing {
    /// Each of the row below that faces one of the row above aligned for one
    /// via over both shares the upper one's, but where either pairs in `pairs`:
    /// several of the row below may share one of the row above's. By the lower
    /// one's index, the upper one's.
    pub fn shared_vias(&self, takes: &Takes, pairs: &Pairs) -> BTreeMap<usize, usize> {
        let plain = |k: usize| pairs.of(k).is_none();
        self.aligned
            .iter()
            .filter(|&(&k, _)| takes.taken[k].side == Some(Side::Up) && plain(k))
            .filter_map(|(&k, uppers)| Some((k, uppers.iter().copied().find(|&u| plain(u))?)))
            .collect()
    }
}

impl Expander<'_> {
    /// How the joins of what a run takes, `takes`, stand to each other across
    /// it, columns rising from its contacts as `rises` says.
    pub(super) fn find_facing(&self, takes: &Takes, rises: &Rises) -> Facing {
        let top = self.metal(&takes.run.layer);
        let on_own_metal = |k: usize, t: &Taken| {
            if t.side.is_some() || t.foot.is_some() {
                return false;
            }
            let bottom = self.metal(layer_of(t.contact));
            match rises.first.get(&k) {
                None => top.is_some() && top == bottom,
                Some(&via) => {
                    let column = self.variant.via(via).column;
                    bottom.is_some() && self.metal(&self.variant.column(column).layer) == bottom
                }
            }
        };
        Facing {
            aligned: partners(&takes.taken, |lower, upper| {
                face(takes, lower, upper)
                    && opposing::aligned(self.pdk, lower.contact, upper.contact)
            }),
            overlapping_feet: partners(&takes.taken, |lower, upper| {
                feet_face(takes, lower, upper) && overlap(lower, upper)
            }),
            pin_groups: (takes.taken.iter().enumerate())
                .filter(|&(k, t)| on_own_metal(k, t))
                .map(|(_, t)| takes.group_of(t))
                .collect(),
        }
    }

    /// Whether `t`'s contact is on a metal below that of `run`.
    pub(super) fn below_run(&self, run: &Run, t: &Taken) -> bool {
        self.metal(layer_of(t.contact))
            .is_some_and(|bottom| self.metal(&run.layer).is_some_and(|top| top > bottom))
    }
}
