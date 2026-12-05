// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `finish`'s count of a drawing's MIM capacitors' units, from the top
//! plates among its shapes, not from its rows' patterns or its plan
//! (decisions/layout_library.md, "A layout flattens each subcell of its
//! stick diagram as `finish`'s last step, ..."): the module's capacitors that
//! a top plate can't tell apart, of one class's layers, plates' nets in
//! order and width and length, are counted together ([`Pools`]), as the
//! recognition of the passives' units finds a plate's capacitor by the same
//! (ledare/signoff/passive_units.rs): a plate's size in its capacitor's own
//! frame, its sides swapped where the drawing turns it a quarter. A drawing
//! holds its own plates and what each subcell that it places records of its
//! own (`Geometry.units`), each held to the subcell's part's count, to its
//! own count of each capacitor: the block's multiplier, or a subcell's
//! part's.

use std::collections::{BTreeMap, BTreeSet};

use cell_rust_proto::ledare::Shape;
use circuit_rust_proto::ledare::{Module, device};
use geometry::Rect;
use part_rust_proto::ledare::stick::Part;
use pdk_rust_proto::ledare::LayoutRules;

use crate::devices;

#[cfg(test)]
#[path = "finishing_units_tests.rs"]
mod tests;

/// What tells a top plate's capacitor among a module's: its plate's and its
/// bottom plate's layers, its plates' nets in order, and its width and its
/// length in its own frame, across x and along y where it stands upright,
/// as the recognition reads a plate's size once it has undone the turn that
/// its cell records (ledare/signoff/passive_units.rs, `units`), so that a
/// capacitor 5 um by 8 um and one 8 um by 5 um are told apart.
type Key<'a> = (&'a str, &'a str, &'a str, &'a str, i64, i64);

/// A module's MIM capacitors that a top plate can't tell apart, each set a
/// pool, and what `finish` reads of each capacitor.
pub(crate) struct Pools<'a> {
    /// Each pool's capacitors, sorted, the pools in their first's order.
    pub devices: Vec<Vec<&'a str>>,
    /// Each pool's key.
    keys: BTreeMap<Key<'a>, usize>,
    /// Each capacitor's pool and multiplier.
    of: BTreeMap<&'a str, (usize, i64)>,
    /// The layers of the PDK's capacitor layouts, plate and bottom plate,
    /// each pair once.
    layers: Vec<(&'a str, &'a str)>,
}

impl<'a> Pools<'a> {
    /// The pools of `module`'s capacitors whose class `rules` lays out: a
    /// capacitor of a class without a layout is none's, and `finish`
    /// counts it as its rows drew it.
    pub fn of(module: &'a Module, rules: &'a LayoutRules) -> Pools<'a> {
        let layouts: BTreeMap<&str, (&str, &str)> = (rules.capacitors.iter())
            .map(|c| (c.cell.as_str(), (c.plate.as_str(), c.bottom.as_str())))
            .collect();
        let mut keyed: BTreeMap<Key<'a>, Vec<&'a str>> = BTreeMap::new();
        let mut multipliers: BTreeMap<&'a str, i64> = BTreeMap::new();
        for d in devices(module) {
            let Some(device::Kind::PdkCapacitor(c)) = &d.kind else {
                continue;
            };
            let Some(&(plate, bottom)) = layouts.get(c.cell.as_str()) else {
                continue;
            };
            if multipliers
                .insert(d.name.as_str(), i64::from(c.multiplier))
                .is_some()
            {
                continue;
            }
            keyed
                .entry((
                    plate,
                    bottom,
                    c.a.as_str(),
                    c.b.as_str(),
                    c.width_nm,
                    c.length_nm,
                ))
                .or_default()
                .push(d.name.as_str());
        }
        let mut pools: Vec<(Key<'a>, Vec<&'a str>)> = keyed.into_iter().collect();
        for (_, devices) in &mut pools {
            devices.sort_unstable();
        }
        pools.sort_by(|a, b| a.1.cmp(&b.1));
        let mut layers: Vec<(&str, &str)> = layouts.into_values().collect();
        layers.sort_unstable();
        layers.dedup();
        let mut found = Pools {
            devices: Vec::with_capacity(pools.len()),
            keys: BTreeMap::new(),
            of: BTreeMap::new(),
            layers,
        };
        for (k, (key, devices)) in pools.into_iter().enumerate() {
            found.keys.insert(key, k);
            for device in &devices {
                found.of.insert(device, (k, multipliers[device]));
            }
            found.devices.push(devices);
        }
        found
    }

    /// Whether a pool holds `device`, a capacitor that `finish` counts by
    /// its plates.
    pub fn holds(&self, device: &str) -> bool {
        self.of.contains_key(device)
    }

    /// The pool that holds `device`.
    pub fn pool(&self, device: &str) -> Option<usize> {
        self.of.get(device).map(|&(k, _)| k)
    }

    /// `device`'s multiplier, 0 of one that no pool holds.
    pub fn multiplier(&self, device: &str) -> i64 {
        self.of.get(device).map_or(0, |&(_, m)| m)
    }

    /// Each pool's top plates among `shapes`, a drawing's own: a shape of a
    /// capacitor layout's plate layer, of a net, over one bottom plate's net
    /// (the crate `passive_shapes`' `plates`), whose layers, nets and width
    /// and length are the pool's, the sides of those in `turned`, the plates
    /// that the drawing turns a quarter, swapped; each distinct plate once,
    /// by its layer and rectangle, so that a copy of a plate stands for no
    /// other. A rectangle is taken by the first pool that it matches, under
    /// any of the PDK's pairs of plate and bottom layers, never by a pair
    /// that matches none. A plate of no pool's is no unit of the module's,
    /// which the recognition of the passives' units refuses after the layout.
    /// And a problem for each rectangle that two pools match, and for each
    /// counted plate that overlaps or touches along an edge another plate or
    /// any other shape on its plate layer, matched or not: one plate, which
    /// two shapes would count twice, or one of another size, which a bridge
    /// between two plates would make, as the recognition reads each
    /// rectangle as a plate.
    pub fn plates(&self, shapes: &[Shape], turned: &BTreeSet<Rect>) -> (Vec<i64>, Vec<String>) {
        let mut found = vec![0; self.devices.len()];
        if self.devices.is_empty() {
            return (found, Vec::new());
        }
        let view: Vec<passive_shapes::Shape<'_>> = shapes
            .iter()
            .map(|s| passive_shapes::Shape {
                layer: &s.layer,
                rect: cell_tree::rect(s.rect.as_option()),
                net: &s.net,
            })
            .collect();
        let (plates, _) = passive_shapes::plates(&view, &self.layers);
        let mut taken: BTreeMap<(&str, Rect), usize> = BTreeMap::new();
        let mut problems = Vec::new();
        for plate in plates {
            let (top, bottom) = (&view[plate.top], &view[plate.bottoms[0]]);
            let (across, along) = (top.rect.x1 - top.rect.x0, top.rect.y1 - top.rect.y0);
            let (width, length) = if turned.contains(&top.rect) {
                (along, across)
            } else {
                (across, along)
            };
            let key = (top.layer, bottom.layer, top.net, bottom.net, width, length);
            let Some(&k) = self.keys.get(&key) else {
                continue;
            };
            match taken.get(&(top.layer, top.rect)) {
                None => {
                    taken.insert((top.layer, top.rect), k);
                    found[k] += 1;
                }
                Some(&other) if other != k => problems.push(format!(
                    "top plate on {} at {} is a unit of {} and of {}, over a bottom plate of each \
                     pair of layers: one plate, which `finish` can't give one capacitor",
                    top.layer,
                    top.rect,
                    self.devices[other].join(" and "),
                    self.devices[k].join(" and ")
                )),
                Some(_) => {}
            }
        }
        // Every distinct rectangle on a plate layer, those that no pool took
        // among them, each with whether a pool took it.
        let plate_layers: BTreeSet<&str> = self.layers.iter().map(|&(plate, _)| plate).collect();
        let on_plates: BTreeMap<(&str, Rect), bool> = (view.iter())
            .filter(|s| plate_layers.contains(s.layer))
            .map(|s| ((s.layer, s.rect), taken.contains_key(&(s.layer, s.rect))))
            .collect();
        problems.extend(joined(on_plates.into_iter().collect()));
        (found, problems)
    }
}

/// Each two of `rectangles`, each its layer and rectangle, distinct, and
/// whether it is a counted plate, at least one of them counted, that
/// overlap on one layer or touch along an edge of a length more than none,
/// in words: one plate, which two shapes would count as two, or, a counted
/// plate joined to a shape that no pool took, one plate of another size, as
/// the recognition reads each rectangle as a plate. Rectangles that meet
/// at a corner alone are two. Swept along x, so that an array's plates cost
/// their count, not its square.
fn joined(mut rectangles: Vec<((&str, Rect), bool)>) -> Vec<String> {
    rectangles.sort_by_key(|((_, r), _)| (r.x0, r.y0, r.x1, r.y1));
    let mut found = Vec::new();
    for (i, ((layer, a), a_counted)) in rectangles.iter().enumerate() {
        for ((other, b), b_counted) in &rectangles[i + 1..] {
            if b.x0 > a.x1 {
                break;
            }
            if layer != other || !(*a_counted || *b_counted) {
                continue;
            }
            let across = a.x0.max(b.x0) < a.x1.min(b.x1);
            let along = a.y0.max(b.y0) < a.y1.min(b.y1);
            let how = if across && along {
                "overlap"
            } else if (across && (a.y1 == b.y0 || b.y1 == a.y0))
                || (along && (a.x1 == b.x0 || b.x1 == a.x0))
            {
                "touch along an edge"
            } else {
                continue;
            };
            found.push(if *a_counted && *b_counted {
                format!(
                    "top plates on {layer} at {a} and {b} {how}: one plate, which `finish` \
                     would count as two"
                )
            } else {
                let (plate, shape) = if *a_counted { (a, b) } else { (b, a) };
                format!(
                    "top plate on {layer} at {plate} and a shape of no unit's on that layer at \
                     {shape} {how}: one plate of another size, which `finish` would count as a \
                     unit"
                )
            });
        }
    }
    found
}

/// What `part` counts of `device`, a capacitor of `multiplier` units: its
/// units where it draws it in part (`Part.units`), every one where it names
/// it whole, or none.
pub(crate) fn counted(part: &Part, device: &str, multiplier: i64) -> i64 {
    match part.units.iter().find(|u| u.device == device) {
        Some(units) => units.count,
        None if part.devices.iter().any(|d| d == device) => multiplier,
        None => 0,
    }
}

/// `count` top plates, in words.
pub(crate) fn plates_word(count: i64) -> &'static str {
    if count == 1 {
        "top plate"
    } else {
        "top plates"
    }
}
