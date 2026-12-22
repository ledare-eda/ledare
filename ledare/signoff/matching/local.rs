// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A cell's devices read by themselves, in the cell's own coordinates
//! (proposals/done/hierarchical_matching.md, step 4): what a parent's report reads
//! of a placed block whose surroundings reach a rule of its groups, instead
//! of reading the parent whole. Each finger and unit is recognised as the
//! parent's reading recognises it, from its own cell's shapes and module,
//! and converted alike (cell.rs), so that moved into the parent's
//! coordinates (frame.rs's `placed`) it is the parent's reading's device.
//! Its n-wells' facts are the cell's alone until `rewell` gives it those of
//! every n-well of the parent's, which a well that the parent draws beside
//! the block changes. A report builds the parent's `Wells`, their outline
//! and connected parts, once, and lends them to every frame that it moves.

use std::collections::HashMap;

use cell_tree::Tree;
use circuit_rust_proto::ledare::Module;
use matching_measures::{Finger, Unit};
use pdk_rust_proto::ledare::LayoutRules;

use crate::{Failure, crossed_fingers, crossed_units, dummies_of, edge, fingers_of, units_of};

/// The n-wells as the recognition holds them: their outline's pieces and
/// their connected parts, numbered as `Tree::flat` gives the rectangles.
pub use fingers::Wells;

#[cfg(test)]
#[path = "local_tests.rs"]
mod tests;

/// A cell's fingers and units, as the measures' crate has them, each with
/// its n-wells' edges.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Devices {
    pub fingers: Vec<Finger>,
    pub units: Vec<Unit>,
}

/// The devices of `tree`'s top cell and of the cells placed in it, in its
/// coordinates, by its paths, whose circuit's modules `modules` holds by
/// name, by the PDK's layout `rules`; its passives' units where `passives`.
/// Refused as `read_with_modules` refuses the same tree's,
/// the fingers first.
pub fn devices(
    tree: &Tree,
    modules: &HashMap<&str, &Module>,
    rules: &LayoutRules,
    passives: bool,
) -> Result<Devices, Failure> {
    let fingers = fingers_of(tree, modules, rules)?;
    let units = units_of(tree, modules, rules, passives)?;
    let dummies = dummies_of(&fingers, modules);
    Ok(Devices {
        fingers: crossed_fingers(&fingers, &dummies, true),
        units: crossed_units(&units),
    })
}

/// `devices` with the n-wells' facts of `wells`, made of every n-well's
/// rectangle in the devices' coordinates, in the order that `Tree::flat`
/// gives them, as the recognition gives them (`Wells::new`): how each
/// channel and unit lies against them and in which connected one, and a
/// channel's edges within reach, nearest first.
pub fn rewell(devices: &mut Devices, wells: &Wells) {
    for f in &mut devices.fingers {
        let (well, region) = wells.lying(&f.channel);
        f.well = well;
        f.region = region.map(|r| r as i64);
        f.wells = wells.near(&f.channel).iter().map(edge).collect();
    }
    for u in &mut devices.units {
        let (well, region) = wells.lying(&u.body);
        u.well = well;
        u.region = region.map(|r| r as i64);
    }
}
