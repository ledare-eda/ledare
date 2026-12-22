// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The matched groups of the blocks that a layout places, each MOSFET
//! member with its gates where the layout puts them and its terminals' nets
//! in the layout's names, of placed_gates.py, which calls it through
//! ledare.layout._core for `Layout.finish` (proposals/done/layout_in_rust.md,
//! step 3): `finish` checks a statement of the same metal by its members'
//! paths against them and G13 keeps its metal off them (decisions/
//! routing.md, "A statement of the same metal over a matched group's gates,
//! ..." and "A row of cells records the matched groups of the blocks that
//! it places, ...").
//!
//! A block that a row of cells places, at any depth, and those that a
//! subcell's cell places, have the rows' records (`NativeRows.
//! matched_groups`, rows/matched.rs), as the rows finally stand. A block
//! that a layout places by `Cell.place` has none: its groups are recognised
//! here, by the rule that the rows' step applies, in the block's own cell,
//! among the shapes that its own drawing drew, in its own nets, against its
//! own module's MOSFETs and the dummies that its cell reports, as its cell
//! records its fingers (`fingers::channels_at`), moved by the transforms that
//! place it, so that no finger of the layout's, nor another block's, is taken
//! for one of its own. The groups are those that the rows record: of a module
//! that asks for no unrelated conductors or for the same metal, with two MOSFET
//! members or more; groups are module-local, so none spans a block's
//! boundary.
//!
//! The walk reads the layout's cells and the schematic's blocks through
//! the caller (`Hierarchy`), each when the Python read it, in its order, as
//! the statements' checks read Python's objects (`statements::Given`).

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use circuit_rust_proto::ledare::{Module, Mosfet, device, intent, match_group, module};
use geometry::{Rect, Transform};
use placed::{MatchedGroup, MatchedMember};
use spacing::Shape;

/// A shape of a cell's own, as the walk reads it: its layer, rectangle and
/// net.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawn {
    pub layer: String,
    pub rect: Rect,
    pub net: String,
}

/// An instance that a cell places: its name, the transform that places it
/// in the cell, and the cell placed.
#[derive(Clone, Debug)]
pub struct Placement<C> {
    pub name: String,
    pub transform: Transform,
    pub cell: C,
}

/// What the walk reads of a layout's cells (`Cell`) and its schematic's
/// blocks (`Block`), each asked when placed_gates.py read it, its error
/// `Error`. A module is given decoded, the same for every read of one
/// block.
pub trait Hierarchy {
    type Cell;
    type Block: Clone;
    type Error;
    /// `cell.instances`, in their order.
    fn instances(&mut self, cell: &Self::Cell) -> Result<Vec<Placement<Self::Cell>>, Self::Error>;
    /// `cell.subcell`: a subcell's cell, whose blocks the rows record.
    fn subcell(&mut self, cell: &Self::Cell) -> Result<bool, Self::Error>;
    /// `cell.external is not None`: a cell drawn elsewhere.
    fn external(&mut self, cell: &Self::Cell) -> Result<bool, Self::Error>;
    /// `cell.shapes`, its own drawing's.
    fn shapes(&mut self, cell: &Self::Cell) -> Result<Vec<Drawn>, Self::Error>;
    /// `cell.dummies`: each dummy's name and MOSFET, in their order.
    fn dummies(&mut self, cell: &Self::Cell) -> Result<Vec<(String, Mosfet)>, Self::Error>;
    /// `cell.fingers`: each finger that it records drawing, its channel and
    /// its device, "" of a dummy's.
    fn fingers(&mut self, cell: &Self::Cell) -> Result<Vec<(Rect, String)>, Self::Error>;
    /// `block.module`.
    fn module(&mut self, block: &Self::Block) -> Result<Rc<Module>, Self::Error>;
    /// `name in block.blocks`: whether the schematic places a block as
    /// instance `name`.
    fn places(&mut self, block: &Self::Block, name: &str) -> Result<bool, Self::Error>;
    /// `block.instance(name)`.
    fn instance(&mut self, block: &Self::Block, name: &str) -> Result<Self::Block, Self::Error>;
    /// `name in by_rows`: whether a row of cells places the top's instance
    /// `name`, whose groups the rows record.
    fn by_rows(&mut self, name: &str) -> Result<bool, Self::Error>;
    /// The identity of a cell and a block, the same for the same two,
    /// while the walk holds them, by which it finds a cell that places
    /// itself.
    fn identity(&mut self, cell: &Self::Cell, block: &Self::Block) -> (usize, usize);
}

/// A group that the rows record, as the walk reads it: its name and each
/// MOSFET member's path with the number of its channels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recorded {
    pub group: String,
    pub held: Vec<(String, usize)>,
}

/// A group of `placed_groups`: one that the rows record, by its index among
/// those given, or one recognised in a placed block's own cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Group {
    Recorded(usize),
    Found(MatchedGroup),
}

/// The matched groups of the blocks that a layout places, by name, and
/// each MOSFET member's fingers times its multiplier, by its path, in the
/// order that each path was first met, the records' first
/// (placed_gates.py's `PlacedGroups`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacedGroups {
    pub groups: Vec<Group>,
    pub fingers: Vec<(String, i64)>,
}

/// Why `placed_groups` stopped, as placed_gates.py raised it, or where it
/// refuses what the Python read otherwise.
#[derive(Debug)]
pub enum Refusal<E> {
    /// The error of the caller's reading, `Hierarchy`'s.
    Read(E),
    /// A transform or a channel that a transform moves past 64 bits, as
    /// Python's `Transform` refused it.
    Past64Bits,
    /// A cell and its block met again within themselves, a hierarchy that
    /// places itself, where the Python's recursion stopped at its limit
    /// with a RecursionError.
    Cycle,
    /// A member's name holding a numeric character of none of ASCII's
    /// digits, which the natural order reads as ASCII's alone, where the
    /// Python's `\d` read any decimal digit: a netlist's names are ASCII
    /// identifiers (circuit/validate.py's `_NAME`), so none reaches it.
    Digit(String),
}

impl<E> From<E> for Refusal<E> {
    fn from(error: E) -> Refusal<E> {
        Refusal::Read(error)
    }
}

/// An ordered mapping, each key at its first insertion, its value the last
/// given, as a Python dict keeps them.
#[derive(Default)]
struct Insertions {
    order: Vec<(String, i64)>,
    at: HashMap<String, usize>,
}

impl Insertions {
    fn insert(&mut self, key: String, value: i64) {
        match self.at.get(&key) {
            Some(&k) => self.order[k].1 = value,
            None => {
                self.at.insert(key.clone(), self.order.len());
                self.order.push((key, value));
            }
        }
    }
}

/// The matched groups of the blocks that `cell`, a layout of `block`
/// unfinished, places, sorted by name: `recorded`, the rows' records of
/// those that its rows of cells place, whose cells are the instances that
/// `Hierarchy::by_rows` names, and those of every other block that it
/// places, at any depth, recognised in its own cell (placed_gates.py's
/// `placed_groups`).
pub fn placed_groups<H: Hierarchy>(
    hierarchy: &mut H,
    cell: &H::Cell,
    block: &H::Block,
    recorded: &[Recorded],
) -> Result<PlacedGroups, Refusal<H::Error>> {
    let mut found: Vec<Group> = (0..recorded.len()).map(Group::Recorded).collect();
    let mut fingers = Insertions::default();
    for group in recorded {
        for (member, channels) in &group.held {
            let count = i64::try_from(*channels).expect("a count of channels within 64 bits");
            fingers.insert(member.clone(), count);
        }
    }
    let mut walk = Walk {
        hierarchy,
        found: &mut found,
        fingers: &mut fingers,
    };
    walk.walk(cell, block)?;
    let name = |group: &Group| match group {
        Group::Recorded(k) => recorded[*k].group.clone(),
        Group::Found(found) => found.group.clone(),
    };
    found.sort_by_key(name);
    Ok(PlacedGroups {
        groups: found,
        fingers: fingers.order,
    })
}

/// A cell within which the walk stands: its placements still to meet, in
/// their order, its block, its paths' prefix, the transform that places it
/// in the layout, and its instances' ports' names, by instance.
struct Frame<H: Hierarchy> {
    identity: (usize, usize),
    placements: std::vec::IntoIter<Placement<H::Cell>>,
    block: H::Block,
    prefix: String,
    at: Transform,
    connections: HashMap<String, HashMap<String, String>>,
}

/// The walk over the placed blocks, with what it records.
struct Walk<'w, H: Hierarchy> {
    hierarchy: &'w mut H,
    found: &'w mut Vec<Group>,
    fingers: &'w mut Insertions,
}

/// A module's netlist, None where its body is no netlist.
fn netlist(module: &Module) -> Option<&circuit_rust_proto::ledare::Netlist> {
    match &module.body {
        Some(module::Body::Netlist(netlist)) => Some(netlist),
        _ => None,
    }
}

/// Each MOSFET of `module`'s netlist, by name, the last of a name at the
/// first's place, as the Python's dict kept them.
fn mosfets(module: &Module) -> Vec<(String, Mosfet)> {
    let mut found: Vec<(String, Mosfet)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for d in netlist(module).map_or(&[][..], |n| n.devices.as_slice()) {
        if let Some(device::Kind::Mosfet(m)) = &d.kind {
            match at.get(&d.name) {
                Some(&k) => found[k].1 = (**m).clone(),
                None => {
                    at.insert(d.name.clone(), found.len());
                    found.push((d.name.clone(), (**m).clone()));
                }
            }
        }
    }
    found
}

/// A MOSFET's terminals, drain, gate, source and body, the named ones.
fn terminals(m: &Mosfet) -> impl Iterator<Item = &str> {
    [m.d.as_str(), m.g.as_str(), m.s.as_str(), m.b.as_str()]
        .into_iter()
        .filter(|net| !net.is_empty())
}

/// What the fingers read of a MOSFET, as fingers.py gave the crate them
/// (`_core.finger_channels`): its terminals but the body, its polarity and
/// its fingers' width and length.
fn finger_view(m: &Mosfet) -> Mosfet {
    Mosfet {
        d: m.d.clone(),
        g: m.g.clone(),
        s: m.s.clone(),
        polarity: m.polarity,
        finger_width_nm: m.finger_width_nm,
        length_nm: m.length_nm,
        ..Default::default()
    }
}

/// A part of a name, as the natural order reads it: a run of digits by its
/// value, after any text, as Python's `(int(part), "")` and `(-1, part)`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Text(String),
    /// The digits without their leading zeros, ordered by length and then
    /// by digit, as their values are.
    Number(usize, String),
}

/// The key that orders names by their letters and numbers, as the
/// matching test names a group's members: M9 before M10
/// (placed_gates.py's `_natural`).
fn natural<E>(name: &str) -> Result<Vec<Part>, Refusal<E>> {
    if name.chars().any(|c| c.is_numeric() && !c.is_ascii_digit()) {
        return Err(Refusal::Digit(name.to_owned()));
    }
    let mut parts = Vec::new();
    let mut rest = name;
    while !rest.is_empty() {
        let digits = rest.starts_with(|c: char| c.is_ascii_digit());
        let end = rest
            .find(|c: char| c.is_ascii_digit() != digits)
            .unwrap_or(rest.len());
        let (part, after) = rest.split_at(end);
        parts.push(if digits {
            let value = part.trim_start_matches('0');
            Part::Number(value.len(), value.to_owned())
        } else {
            Part::Text(part.to_owned())
        });
        rest = after;
    }
    Ok(parts)
}

/// `names` sorted by `natural`, equal keys in their order.
fn sorted_naturally<E>(names: &[String]) -> Result<Vec<String>, Refusal<E>> {
    let mut keyed: Vec<(Vec<Part>, String)> = names
        .iter()
        .map(|name| Ok((natural(name)?, name.clone())))
        .collect::<Result<_, Refusal<E>>>()?;
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(keyed.into_iter().map(|(_, name)| name).collect())
}

impl<H: Hierarchy> Walk<'_, H> {
    /// What a placed cell's walk reads before its instances, as
    /// placed_gates.py's `_walk` read it: its block's module, its
    /// instances' ports' names in the layout's, a port's by the net that
    /// its instance joins it to (`outer`), any other by its path, and then
    /// the cell's instances, its frame.
    fn enter(
        &mut self,
        cell: &H::Cell,
        block: H::Block,
        prefix: String,
        at: Transform,
        outer: &HashMap<String, String>,
    ) -> Result<Frame<H>, Refusal<H::Error>> {
        let name = |net: &str| -> String {
            if net.is_empty() {
                return String::new();
            }
            outer
                .get(net)
                .cloned()
                .unwrap_or_else(|| format!("{prefix}{net}"))
        };
        let module = self.hierarchy.module(&block)?;
        let mut connections: HashMap<String, HashMap<String, String>> = HashMap::new();
        for instance in netlist(&module).map_or(&[][..], |n| n.instances.as_slice()) {
            let mut ports = HashMap::new();
            for c in &instance.connections {
                ports.insert(c.port.clone(), name(&c.net));
            }
            connections.insert(instance.name.clone(), ports);
        }
        let identity = self.hierarchy.identity(cell, &block);
        let placements = self.hierarchy.instances(cell)?.into_iter();
        Ok(Frame {
            identity,
            placements,
            block,
            prefix,
            at,
            connections,
        })
    }

    /// Each block that `cell` places at any depth but those of the rows of
    /// cells, which `by_rows` names at the top, and the blocks inside them,
    /// which the rows record, recorded in turn as it is met, before the
    /// blocks inside it: its path ("XC", "X1/X3"), the transform that places
    /// it, and its nets' names in the layout's, a port's by the net that its
    /// instance joins it to, at every depth, and any other by its path
    /// ("XC/tail"). A subcell placed in `cell` is passed: the blocks that it
    /// places stand in rows of cells of its own, which the rows record. The
    /// walk keeps its own stack of the cells within which it stands, in the
    /// order of placed_gates.py's recursion, so that a hierarchy of any
    /// depth is walked, where the Python's stopped at Python's recursion
    /// limit and a native stack would end.
    fn walk(&mut self, cell: &H::Cell, block: &H::Block) -> Result<(), Refusal<H::Error>> {
        let identity = Transform {
            x: 0,
            y: 0,
            rotation: 0,
            mirror: false,
        };
        let top = self.enter(
            cell,
            block.clone(),
            String::new(),
            identity,
            &HashMap::new(),
        )?;
        // The cells and blocks within which the walk stands, as a cycle
        // meets one again.
        let mut active: HashSet<(usize, usize)> = HashSet::from([top.identity]);
        let mut stack = vec![top];
        while let Some(frame) = stack.last_mut() {
            let Some(placement) = frame.placements.next() else {
                active.remove(&frame.identity);
                stack.pop();
                continue;
            };
            let transform = placement
                .transform
                .checked_then(&frame.at)
                .ok_or(Refusal::Past64Bits)?;
            if self.hierarchy.subcell(&placement.cell)? {
                continue;
            }
            if frame.prefix.is_empty() && self.hierarchy.by_rows(&placement.name)? {
                continue;
            }
            // A cell that the schematic doesn't place, as a fill's, holds
            // no block's group.
            if !self.hierarchy.places(&frame.block, &placement.name)? {
                continue;
            }
            let child = self.hierarchy.instance(&frame.block, &placement.name)?;
            let names = frame
                .connections
                .get(&placement.name)
                .cloned()
                .unwrap_or_default();
            let path = format!("{}{}", frame.prefix, placement.name);
            let named = |net: &str| -> String {
                names
                    .get(net)
                    .cloned()
                    .unwrap_or_else(|| format!("{path}/{net}"))
            };
            // Every net that the module's MOSFETs' terminals name, each
            // device's, as placed_gates.py's `_nets` read them.
            let child_module = self.hierarchy.module(&child)?;
            let devices = netlist(&child_module).map_or(&[][..], |n| n.devices.as_slice());
            let nets: HashMap<String, String> = devices
                .iter()
                .filter_map(|d| match &d.kind {
                    Some(device::Kind::Mosfet(m)) => Some(m),
                    _ => None,
                })
                .flat_map(|m| terminals(m).map(str::to_owned).collect::<Vec<_>>())
                .map(|net| {
                    let layout = named(&net);
                    (net, layout)
                })
                .collect();
            self.record(&path, &placement.cell, &child, &transform, &nets)?;
            let inner = self.enter(
                &placement.cell,
                child,
                format!("{path}/"),
                transform,
                &names,
            )?;
            if !active.insert(inner.identity) {
                return Err(Refusal::Cycle);
            }
            stack.push(inner);
        }
        Ok(())
    }

    /// Records the groups of `block`, the block at `path` whose cell is
    /// `cell`, that a lowering holds, each MOSFET member with its gates,
    /// recognised among its cell's own shapes, where `transform` puts them,
    /// and its terminals' nets named by `name`.
    fn record(
        &mut self,
        path: &str,
        cell: &H::Cell,
        block: &H::Block,
        transform: &Transform,
        name: &HashMap<String, String>,
    ) -> Result<(), Refusal<H::Error>> {
        let module = self.hierarchy.module(block)?;
        if self.hierarchy.external(cell)? {
            return Ok(());
        }
        let Some(netlist) = netlist(&module) else {
            return Ok(());
        };
        let mosfets = mosfets(&module);
        let mosfet = |member: &str| mosfets.iter().find(|(n, _)| n == member).map(|(_, m)| m);
        let unrelated_kind = match_group::Geometry::NO_UNRELATED_CONDUCTORS as i32;
        let equal_kind = match_group::Geometry::EQUAL_METAL_COVERAGE as i32;
        let mut groups: Vec<(Vec<String>, bool, bool)> = Vec::new();
        for intent in &netlist.intents {
            let Some(intent::Kind::Match(group)) = &intent.kind else {
                continue;
            };
            let asks = |kind: i32| group.geometry.iter().any(|k| k.to_i32() == kind);
            let (unrelated, equal) = (asks(unrelated_kind), asks(equal_kind));
            if !(unrelated || equal) {
                continue;
            }
            if group.members.iter().filter(|m| mosfet(m).is_some()).count() < 2 {
                continue;
            }
            groups.push((sorted_naturally(&group.members)?, unrelated, equal));
        }
        if groups.is_empty() {
            return Ok(());
        }
        // A dummy in place of a MOSFET of its name, as fingers.py
        // recognises a placed cell's fingers, so that a dummy's channel is
        // no member's.
        let dummies = self.hierarchy.dummies(cell)?;
        let dummy_names: HashSet<&str> = dummies.iter().map(|(n, _)| n.as_str()).collect();
        let mut candidates: Vec<(String, Mosfet)> = mosfets
            .iter()
            .map(|(n, m)| (n.clone(), finger_view(m)))
            .collect();
        for (dummy, m) in &dummies {
            match candidates.iter().position(|(n, _)| n == dummy) {
                Some(k) => candidates[k].1 = finger_view(m),
                None => candidates.push((dummy.clone(), finger_view(m))),
            }
        }
        let shapes = self.hierarchy.shapes(cell)?;
        let borrowed: Vec<Shape> = shapes
            .iter()
            .map(|s| Shape {
                layer: &s.layer,
                rect: s.rect,
                net: &s.net,
            })
            .collect();
        let mut channels: HashMap<String, Vec<Rect>> = HashMap::new();
        let record = self.hierarchy.fingers(cell)?;
        for (device, k) in fingers::channels_at(&borrowed, &record, &candidates) {
            if dummy_names.contains(device.as_str()) {
                continue;
            }
            let moved = transform
                .checked_rect(&shapes[k].rect)
                .ok_or(Refusal::Past64Bits)?;
            channels.entry(device).or_default().push(moved);
        }
        let instance = path.split('/').next().unwrap_or(path).to_owned();
        for (members, unrelated, equal) in groups {
            let mut held = Vec::new();
            for member in &members {
                let Some(m) = mosfet(member) else {
                    continue;
                };
                self.fingers.insert(
                    format!("{path}/{member}"),
                    i64::from(m.fingers) * i64::from(m.multiplier),
                );
                let mut nets: Vec<String> = terminals(m)
                    .map(|n| name[n].clone())
                    .collect::<HashSet<_>>()
                    .into_iter()
                    .collect();
                nets.sort();
                let mut gates = channels.get(member).cloned().unwrap_or_default();
                gates.sort_by_key(|r| (r.y0, r.x0, r.y1, r.x1));
                held.push(MatchedMember {
                    member: format!("{path}/{member}"),
                    nets,
                    instance: instance.clone(),
                    row: String::new(),
                    channels: gates,
                });
            }
            self.found.push(Group::Found(MatchedGroup {
                group: circuit_references::join([path, &circuit_references::group(&members)]),
                members: members.iter().map(|m| format!("{path}/{m}")).collect(),
                no_unrelated_conductors: unrelated,
                equal_metal_coverage: equal,
                held,
            }));
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "placed_gates_tests.rs"]
mod tests;
