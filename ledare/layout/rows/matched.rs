// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The records that a row of cells keeps of the blocks that it places, for
//! the lowering that routes over them (placed.proto's `Rows.matched_groups`
//! and `Rows.placed_channels`; decisions/routing.md, "A row of cells
//! records the matched groups of the blocks that it places, ..."): of each
//! block that a cell of the row places, at any depth, and of each block that
//! a subcell's cell places, read as [`crate::instances`] flattens the cell.
//!
//! - Its channels by provenance ([`Records::channels`]): every diffusion
//!   shape of no net that its own drawing drew, as a channel is drawn,
//!   before any device is recognised, so a dummy's and the fingers of
//!   parallel devices that can't be told apart among them, by the cell of
//!   the row that holds it, its reservation owner ([`Block::owner`]).
//! - Its module's matched groups that ask for no unrelated conductors or
//!   for equal metal coverage and have two MOSFET members or more
//!   ([`Records::groups`]), each MOSFET member with its fingers' channels,
//!   recognised among its own drawing's shapes, in its own nets, against
//!   its module's MOSFETs and the dummies that its cell reports, as
//!   fingers.py recognises a placed cell's fingers (`fingers::finger`): no
//!   name of the layout's enters, so that no finger of a block is taken for
//!   another's. A member whose channels number other than its fingers
//!   times its multiplier is refused.
//!
//! Each channel is where the flattening's transforms put it, and each net
//! in the layout's names, as the flattening names the block's shapes'
//! nets. A subcell's own drawing is the layout's own, and gives no record.

use std::collections::BTreeMap;

use buffa::EnumValue;
use cell_rust_proto::ledare::Geometry;
use circuit_rust_proto::ledare::{Device, Module, Mosfet, device, intent, match_group, module};
use geometry::Rect;
use placed::{MatchedGroup, MatchedMember, PlacedChannels};

/// A block that the flattening reads: its path in the layout's names, "XC",
/// "XC/X3", "X1" for one that a subcell places; and the cell of the row of
/// cells that holds it, as `Object.cells` names that cell: the block that
/// the row places, for every block inside it, and the block that a subcell
/// places, for every block inside that one, as a subcell's box reserves
/// nothing of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub path: String,
    pub owner: String,
}

impl Block {
    /// The block that a row of cells places as its cell `name`.
    pub fn placed(name: &str) -> Block {
        Block {
            path: name.to_string(),
            owner: name.to_string(),
        }
    }

    /// The block that the cell read inside `within` places as `name`: one
    /// level below `within`, held by `within`'s owner; or, where `within`
    /// is none, a subcell's own drawing, a block that holds itself, at its
    /// own path, as a subcell is transparent.
    pub fn inside(within: Option<&Block>, name: &str) -> Block {
        match within {
            Some(b) => Block {
                path: format!("{}/{name}", b.path),
                owner: b.owner.clone(),
            },
            None => Block::placed(name),
        }
    }
}

/// What the flattening records of a cell of a row: its blocks' matched
/// groups, in the order that it reads them, their members' channels where
/// it puts them, each member's row unnamed, as the row names it
/// (`native::instance_row`); and the channels of each block, by its owner.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Records {
    pub groups: Vec<MatchedGroup>,
    pub channels: BTreeMap<String, Vec<Rect>>,
}

impl Records {
    /// Its channels as the row gives them, each owner's, its row unnamed.
    pub fn placed_channels(&self) -> Vec<PlacedChannels> {
        self.channels
            .iter()
            .map(|(instance, channels)| PlacedChannels {
                instance: instance.clone(),
                row: String::new(),
                channels: channels.clone(),
            })
            .collect()
    }
}

/// A shape of a cell in its own coordinates and on its own net, as the
/// flattening reads it.
pub struct Own<'a> {
    pub layer: &'a str,
    pub rect: Rect,
    pub net: &'a str,
}

/// A part of a name as the matching test orders names (matching_rules.py's
/// `natural`): its letters before its numbers, its numbers by their value.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Text(String),
    // Its digits without their leading zeros, by their count first, so that
    // two numbers are in the order of their values.
    Number(usize, String),
}

/// `name`'s key in the matching test's order of names (`natural`): M9
/// before M10.
fn natural(name: &str) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut run = String::new();
    let mut digits = false;
    let push = |run: &mut String, digits: bool, parts: &mut Vec<Part>| {
        if run.is_empty() {
            return;
        }
        let part = std::mem::take(run);
        parts.push(if digits {
            let value = part.trim_start_matches('0').to_string();
            Part::Number(value.len(), value)
        } else {
            Part::Text(part)
        });
    };
    for c in name.chars() {
        let digit = c.is_ascii_digit();
        if digit != digits {
            push(&mut run, digits, &mut parts);
            digits = digit;
        }
        run.push(c);
    }
    push(&mut run, digits, &mut parts);
    parts
}

/// The MOSFETs of `devices`, by name, in their order.
fn mosfets<'d>(devices: impl IntoIterator<Item = &'d Device>) -> Vec<(String, Mosfet)> {
    devices
        .into_iter()
        .filter_map(|d| match &d.kind {
            Some(device::Kind::Mosfet(m)) => Some((d.name.clone(), (**m).clone())),
            _ => None,
        })
        .collect()
}

/// Whether `geometry`, a matched group's, asks for `what`.
fn asks(geometry: &[EnumValue<match_group::Geometry>], what: match_group::Geometry) -> bool {
    geometry.iter().any(|g| g.to_i32() == what as i32)
}

/// A block as the flattening reads it, for [`record`]: the block, its
/// cell's name and geometry, that geometry's shapes in the cell's own
/// coordinates and nets, in their order, and its module, where the request
/// gives it.
pub struct Read<'a> {
    pub block: &'a Block,
    pub cell: &'a str,
    pub geometry: &'a Geometry,
    pub shapes: &'a [Own<'a>],
    pub module: Option<&'a Module>,
}

/// Records the block that `read` reads: its channels, each where `place`
/// puts it, and its module's groups that a lowering holds, each member's
/// nets named by `net`, the layout's names of the block's own. Refused,
/// with what is wrong, where a member's channels number other than its
/// fingers times its multiplier.
pub fn record(
    records: &mut Records,
    read: &Read<'_>,
    place: &dyn Fn(&Rect) -> Rect,
    net: &dyn Fn(&str) -> String,
) -> Result<(), String> {
    let block = read.block;
    let channels: Vec<Rect> = read
        .shapes
        .iter()
        .filter(|s| s.layer == "diff" && s.net.is_empty())
        .map(|s| s.rect)
        .collect();
    if !channels.is_empty() {
        records
            .channels
            .entry(block.owner.clone())
            .or_default()
            .extend(channels.iter().map(place));
    }
    let Some(Some(module::Body::Netlist(netlist))) = read.module.map(|m| &m.body) else {
        return Ok(());
    };
    let own = mosfets(&netlist.devices);
    let mosfet = |name: &str| own.iter().find(|(n, _)| n == name).map(|(_, m)| m);
    // Each group that a lowering holds: its members in the matching test's
    // order, and what it asks for.
    let mut groups: Vec<(Vec<String>, bool, bool)> = Vec::new();
    for i in &netlist.intents {
        let Some(intent::Kind::Match(group)) = &i.kind else {
            continue;
        };
        let unrelated = asks(
            &group.geometry,
            match_group::Geometry::NO_UNRELATED_CONDUCTORS,
        );
        let equal = asks(&group.geometry, match_group::Geometry::EQUAL_METAL_COVERAGE);
        if !unrelated && !equal {
            continue;
        }
        if group.members.iter().filter(|m| mosfet(m).is_some()).count() < 2 {
            continue;
        }
        let mut members = group.members.clone();
        members.sort_by_cached_key(|m| natural(m));
        groups.push((members, unrelated, equal));
    }
    if groups.is_empty() {
        return Ok(());
    }
    // The fingers of each device, recognised as fingers.py recognises a
    // placed cell's: against the module's MOSFETs and the cell's dummies,
    // a dummy in place of a MOSFET of its name (`mosfets | dummies`).
    let dummies = mosfets(&read.geometry.dummies);
    let mut known = own.clone();
    for (name, m) in &dummies {
        match known.iter_mut().find(|(n, _)| n == name) {
            Some(entry) => entry.1 = m.clone(),
            None => known.push((name.clone(), m.clone())),
        }
    }
    let dummy_names: Vec<&str> = dummies.iter().map(|(n, _)| n.as_str()).collect();
    let of = |layer: &str| -> Vec<spacing::Shape<'_>> {
        read.shapes
            .iter()
            .filter(|s| s.layer == layer && !s.net.is_empty())
            .map(|s| spacing::Shape {
                layer: s.layer,
                rect: s.rect,
                net: s.net,
            })
            .collect()
    };
    let (polys, regions) = (of("poly"), of("diff"));
    // Its implants, which tell candidates of two polarities apart.
    let implants: Vec<spacing::Shape<'_>> = read
        .shapes
        .iter()
        .filter(|s| fingers::is_implant(s.layer))
        .map(|s| spacing::Shape {
            layer: s.layer,
            rect: s.rect,
            net: s.net,
        })
        .collect();
    let mut fingers_of: BTreeMap<String, Vec<Rect>> = BTreeMap::new();
    for c in &channels {
        let found = fingers::finger(c, &polys, &regions, &implants, &known, &dummy_names);
        if let Ok((device, _, _)) = found {
            fingers_of.entry(device).or_default().push(place(c));
        }
    }
    for (members, unrelated, equal) in groups {
        let group =
            circuit_references::join([block.path.as_str(), &circuit_references::group(&members)]);
        let mut held = Vec::new();
        for name in &members {
            let Some(m) = mosfet(name) else {
                continue;
            };
            let found = fingers_of.get(name).cloned().unwrap_or_default();
            let expected = i64::from(m.fingers) * i64::from(m.multiplier);
            let drawn = i64::try_from(found.len()).expect("a count of channels");
            if drawn != expected {
                let what = if expected == 1 { "finger" } else { "fingers" };
                return Err(format!(
                    "the matched group {group} is recorded with its members' gates, for the \
                     lowering that routes over them, but {}/{name} has {expected} {what} in \
                     the schematic and {drawn} in its cell, {}, as fingers.py recognises a \
                     placed cell's fingers",
                    block.path, read.cell
                ));
            }
            let mut nets: Vec<String> = [&m.d, &m.g, &m.s, &m.b]
                .into_iter()
                .filter(|n| !n.is_empty())
                .map(|n| net(n))
                .collect();
            nets.sort();
            nets.dedup();
            held.push(MatchedMember {
                member: format!("{}/{name}", block.path),
                nets,
                instance: block.owner.clone(),
                row: String::new(),
                channels: found,
            });
        }
        records.groups.push(MatchedGroup {
            group,
            members: members
                .iter()
                .map(|m| format!("{}/{m}", block.path))
                .collect(),
            no_unrelated_conductors: unrelated,
            equal_metal_coverage: equal,
            held,
        });
    }
    Ok(())
}

#[cfg(test)]
#[path = "matched_tests.rs"]
mod tests;
