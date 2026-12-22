// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A placed cell's record of the units that it draws, each with its device,
//! as its recognised units are joined to it ([`Record`]): each entry by its
//! kind of unit and its rectangle, which the unit recognised there takes,
//! once, and the entries that no unit took. The kinds are the caller's
//! ([`Kind`]): a resistor's strip and a capacitor's top plate, of the
//! passives' units (signoff/passive_units.rs) and the matched cuts
//! (signoff/cells/matched.rs's `recorded_heads`), whose record is cell.proto's
//! `Geometry.passives`; and a MOSFET's finger, of the fingers' recognition
//! (devices/fingers.rs), whose record is `Geometry.fingers`, a record of its
//! own with the one kind, where an entry of no name is a dummy's. A crate of
//! its own below the layout's devices and sign-off, so that each reader of a
//! cell's record may join its units to it.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::hash::Hash;

use geometry::Rect;

/// A kind of unit that a record names.
pub trait Kind: Copy + Eq + Hash + 'static {
    /// Every kind, in the order in which a unit that its record lacks is
    /// told what the record has at its rectangle instead.
    const ALL: &'static [Self];

    /// Its unit in words, "strip".
    fn unit(self) -> &'static str;
}

/// A placed cell's record of the units that it draws, as its units are
/// joined to it: each entry by its device's kind and its rectangle, with its
/// device, which the unit recognised there takes, once.
pub struct Record<'a, K> {
    entries: HashMap<(K, Rect), Owner<'a>>,
}

/// A record's entry's device in words: "a dummy" of no name.
fn named(device: &str) -> &str {
    if device.is_empty() { "a dummy" } else { device }
}

/// A record's entry: its device, and whether a unit has taken it.
struct Owner<'a> {
    device: &'a str,
    taken: bool,
}

impl<'a, K: Kind> Record<'a, K> {
    /// The record `units` of a cell whose module's devices are `kinds`, each
    /// by its name with the kind of its units, none of a device that draws
    /// none of the kinds, which `kinds_in_words` names ("resistor or
    /// capacitor"); and what is wrong with it, in words to follow the cell's
    /// place, in the record's order: an entry of a device of a placed block,
    /// of none of the module's, or of one that draws none of the kinds, which
    /// it leaves out; and a unit recorded twice, even of one device, whose
    /// first entry it keeps.
    pub fn of<D: AsRef<str>>(
        units: &'a [(Rect, D)],
        kinds: &HashMap<&str, Option<K>>,
        kinds_in_words: &str,
    ) -> (Record<'a, K>, Vec<String>) {
        let mut entries = HashMap::with_capacity(units.len());
        let mut problems = Vec::new();
        for (rect, device) in units {
            let device = device.as_ref();
            if device.contains('/') {
                problems.push(format!(
                    ": the cell records a unit at {rect} of {device}, a placed block's device, \
                     not its module's"
                ));
                continue;
            }
            let kind = match kinds.get(device) {
                Some(Some(kind)) => *kind,
                Some(None) => {
                    problems.push(format!(
                        ": the cell records a unit at {rect} of {device}, which is no \
                         {kinds_in_words}"
                    ));
                    continue;
                }
                None => {
                    problems.push(format!(
                        ": the cell records a unit at {rect} of {device}, which its module hasn't"
                    ));
                    continue;
                }
            };
            match entries.entry((kind, *rect)) {
                Entry::Occupied(first) => {
                    let first: &Owner = first.get();
                    problems.push(format!(
                        ": the cell records the {} at {rect} twice, of {} and of {}",
                        kind.unit(),
                        named(first.device),
                        named(device)
                    ));
                }
                Entry::Vacant(entry) => {
                    entry.insert(Owner {
                        device,
                        taken: false,
                    });
                }
            }
        }
        (Record { entries }, problems)
    }

    /// The device of the unit of `kind` at `rect`, whose entry it takes; or
    /// what is wrong with it, in words to follow its place: no entry of its
    /// kind there, saying what the record has there of another kind, the
    /// first in [`Kind::ALL`], or one that another unit at the same place
    /// took.
    pub fn take(&mut self, kind: K, rect: Rect) -> Result<&'a str, String> {
        if let Some(owner) = self.entries.get_mut(&(kind, rect)) {
            if owner.taken {
                return Err(format!(
                    " is drawn twice over, where the cell records one {} of {}",
                    kind.unit(),
                    named(owner.device)
                ));
            }
            owner.taken = true;
            return Ok(owner.device);
        }
        let other = (K::ALL.iter())
            .filter(|&&other| other != kind)
            .find_map(|&other| Some((other, self.entries.get(&(other, rect))?)));
        Err(match other {
            Some((other, owner)) => format!(
                " is no {} that the cell records, which records a {} of {} there",
                kind.unit(),
                other.unit(),
                owner.device
            ),
            None => format!(" is no {} that the cell records", kind.unit()),
        })
    }

    /// The entries of `kind` that no unit took, each in words to follow the
    /// cell's place, by their rectangles and then their devices.
    pub fn untaken(&self, kind: K) -> Vec<String> {
        let mut left: Vec<(Rect, &str)> = (self.entries.iter())
            .filter(|&(&(of, _), owner)| of == kind && !owner.taken)
            .map(|(&(_, rect), owner)| (rect, owner.device))
            .collect();
        left.sort_unstable();
        let unit = kind.unit();
        (left.into_iter())
            .map(|(rect, device)| {
                format!(
                    ": the cell records a {unit} of {} at {rect}, where it draws no {unit}",
                    named(device)
                )
            })
            .collect()
    }
}
