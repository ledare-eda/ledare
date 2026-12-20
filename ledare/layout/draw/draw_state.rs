// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `Layout`'s own state, which Python's `Layout` holds
//! (proposals/done/layout_in_rust.md, step 5): the statements that the layout
//! states (`Layout.state`), in the order stated, each once, as layout.py's
//! list and its `in` kept them; and what the layout states of itself and
//! what its routing lowerings brought (`Own`), the edges as `Edge`s, values
//! by name in the order given as a dict kept them (`Named`), and the
//! caller's objects where they are its own records; the native rows as
//! placed and what placing them again needs (`Rows`); and what a snapshot
//! read of the state and the order in which `apply` writes what a lowering
//! drew (`apply`: `Origin`, `Apply`).
//!
//! A statement is held as its caller's object (`O`, Python's statement),
//! whose equality is its caller's (Python's `==`), with a key of its values
//! where its caller can give one (`Key`): a str by its text, an int and a
//! bool by their number, a tuple by its items', which equal statements
//! share, and which statements of other keys don't, so that statements of
//! two keys are never equal and comparing them could run nothing.
//!
//! Finding whether a statement is stated is Python's `in`, which compared
//! each stated one in its order, by `is`, then `==`, up to the first equal,
//! reading the list as it stood at each step: of a keyed statement, the
//! first stated of its key is equal, and the keyless stated before it are
//! compared, in their order, by the caller, one at a time (`Statements::
//! next`); a keyless statement is compared with every one stated. So no
//! comparison that Python made is left out, and none of the stated of
//! another key, which could run nothing, is made.

use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use geometry::Rect;
use statements::Kind;

pub mod apply;
pub use apply::{Apply, CellWrites, Compare, Origin, STEPS, apply};

/// A value's key, as Python's `==` tells values apart: a str by its text,
/// an int and a bool by their number, as `True == 1`, and a tuple by its
/// items' keys. A value of any other type has none.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Str(String),
    Int(i64),
    Tuple(Vec<Key>),
}

/// A statement's key: its kind and its values' keys, None where a value is
/// None, which equal statements share.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct StatementKey {
    pub kind: Kind,
    pub values: Vec<Option<Key>>,
}

#[cfg(test)]
thread_local! {
    /// The stated places that searches gave the caller to compare, and the
    /// entries of the indexes' lists that were visited, each compared with
    /// a place or popped, on this thread, which the tests count.
    pub(crate) static COMPARED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static VISITED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Counts `count` entries of the indexes visited (`VISITED`).
fn visited(_count: usize) {
    #[cfg(test)]
    VISITED.with(|visited| visited.set(visited.get() + _count));
}

/// A place in an index's list, which counts each comparison of it with a
/// place (`VISITED`): so the entries that reading a list visits are
/// counted however the list is read, a search's halving or a scan.
#[derive(Clone, Copy, Debug)]
struct Place(usize);

impl PartialEq<usize> for Place {
    fn eq(&self, other: &usize) -> bool {
        visited(1);
        self.0 == *other
    }
}

impl PartialOrd<usize> for Place {
    fn partial_cmp(&self, other: &usize) -> Option<Ordering> {
        visited(1);
        self.0.partial_cmp(other)
    }
}

/// The first of `places`, in increasing order, at or after `from`.
fn first_from(places: &[Place], from: usize) -> Option<usize> {
    let at = places.partition_point(|place| *place < from);
    places.get(at).map(|place| place.0)
}

/// Pops the last of `places`, counted.
fn pop(places: &mut Vec<Place>) {
    visited(1);
    places.pop();
}

/// A statement stated: its caller's object and its key, if any.
#[derive(Clone, Debug)]
pub struct Record<O> {
    pub object: O,
    pub key: Option<StatementKey>,
}

/// The next step of finding a statement among those stated, from a place
/// on, as Python's `in` took it: the stated place to compare by the
/// caller's `is` and `==`; the first stated of the statement's key, which
/// is equal; or the end, none equal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    Compare(usize),
    Equal(usize),
    End,
}

/// The statements stated, in their order, and their places by key, each
/// list of places in increasing order.
#[derive(Clone, Debug)]
pub struct Statements<O> {
    records: Vec<Record<O>>,
    keyed: HashMap<StatementKey, Vec<Place>>,
    unkeyed: Vec<Place>,
}

impl<O> Default for Statements<O> {
    fn default() -> Self {
        Statements {
            records: Vec::new(),
            keyed: HashMap::new(),
            unkeyed: Vec::new(),
        }
    }
}

impl<O> Statements<O> {
    /// The statements stated, in their order.
    pub fn records(&self) -> &[Record<O>] {
        &self.records
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// The next step of finding a statement of `key` among those stated,
    /// from the place `from` on, as they stand (`Next`): of a key, the
    /// first keyless place, or the first of its key, which is equal and
    /// ends the search, whichever comes first; of none, the place `from`
    /// itself. Each a few entries of the indexes, so that a caller that
    /// reads the state again before each step, as Python's `in` read the
    /// list, takes each step in a lookup.
    pub fn next(&self, key: Option<&StatementKey>, from: usize) -> Next {
        let found = match key {
            Some(key) => {
                let equal = self
                    .keyed
                    .get(key)
                    .and_then(|places| first_from(places, from));
                let keyless = first_from(&self.unkeyed, from);
                match (equal, keyless) {
                    (Some(equal), Some(keyless)) if keyless < equal => Next::Compare(keyless),
                    (Some(equal), _) => Next::Equal(equal),
                    (None, Some(keyless)) => Next::Compare(keyless),
                    (None, None) => Next::End,
                }
            }
            None if from < self.records.len() => Next::Compare(from),
            None => Next::End,
        };
        #[cfg(test)]
        if let Next::Compare(_) = found {
            COMPARED.with(|compared| compared.set(compared.get() + 1));
        }
        found
    }

    /// States `record` after those stated, as a list's `append`.
    pub fn push(&mut self, record: Record<O>) {
        let place = Place(self.records.len());
        match &record.key {
            Some(key) => self.keyed.entry(key.clone()).or_default().push(place),
            None => self.unkeyed.push(place),
        }
        self.records.push(record);
    }

    /// The statements stated from the `len`th on, taken back, in their
    /// order, as a failed statement's call leaves those before it
    /// (`Layout.state`): for the caller to drop. Each is the last of its
    /// key's places, or of the keyless, which it pops.
    pub fn truncate(&mut self, len: usize) -> Vec<Record<O>> {
        let mut removed = Vec::new();
        while self.records.len() > len {
            let Some(record) = self.records.pop() else {
                break;
            };
            match &record.key {
                Some(key) => {
                    if let Some(places) = self.keyed.get_mut(key) {
                        pop(places);
                        if places.is_empty() {
                            self.keyed.remove(key);
                        }
                    }
                }
                None => pop(&mut self.unkeyed),
            }
            removed.push(record);
        }
        removed.reverse();
        removed
    }

    /// Every statement stated, taken back, for the caller to drop.
    pub fn clear(&mut self) -> Vec<Record<O>> {
        self.keyed.clear();
        self.unkeyed.clear();
        std::mem::take(&mut self.records)
    }
}

/// An edge of the cell, at which it may abut its neighbours (cell.py's
/// `Edge`), in the order that a sorted set of their names keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Edge {
    Bottom,
    Left,
    Right,
    Top,
}

impl Edge {
    /// The edge of `name`, "top", "bottom", "left" or "right"; None of any
    /// other name.
    pub fn named(name: &str) -> Option<Edge> {
        match name {
            "bottom" => Some(Edge::Bottom),
            "left" => Some(Edge::Left),
            "right" => Some(Edge::Right),
            "top" => Some(Edge::Top),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Edge::Bottom => "bottom",
            Edge::Left => "left",
            Edge::Right => "right",
            Edge::Top => "top",
        }
    }
}

/// Values by name, in the order that each name was first given, as a
/// Python dict keeps them: a name given again keeps its place, its value
/// replaced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named<V> {
    entries: Vec<(String, V)>,
    places: HashMap<String, usize>,
}

impl<V> Default for Named<V> {
    fn default() -> Self {
        Named {
            entries: Vec::new(),
            places: HashMap::new(),
        }
    }
}

impl<V> Named<V> {
    /// The entries, in their order.
    pub fn entries(&self) -> &[(String, V)] {
        &self.entries
    }

    pub fn get(&self, name: &str) -> Option<&V> {
        self.places.get(name).map(|&place| &self.entries[place].1)
    }

    /// Gives `name` `value`, at its place where it has one, else last; the
    /// value that it replaced, for its caller to drop where it chooses, as
    /// dropping a Python object may run Python code.
    pub fn insert(&mut self, name: String, value: V) -> Option<V> {
        match self.places.get(&name) {
            Some(&place) => Some(std::mem::replace(&mut self.entries[place].1, value)),
            None => {
                self.places.insert(name.clone(), self.entries.len());
                self.entries.push((name, value));
                None
            }
        }
    }
}

impl<V> FromIterator<(String, V)> for Named<V> {
    fn from_iter<I: IntoIterator<Item = (String, V)>>(entries: I) -> Self {
        let mut found = Named::default();
        for (name, value) in entries {
            found.insert(name, value);
        }
        found
    }
}

/// What the layout states of itself and what its routing lowerings
/// brought, beside its statements: the edges at which it abuts
/// (`Layout.abut`); where its pins stand along their edges, by port
/// (`pins_at`); the fingers drawn of each device; how many lowerings drew;
/// why they kept vias at one cut, by group; the vias that statements of
/// single cuts name that they found; the cuts that those vias drew, the
/// cuts that their vias drew alone on their layers (`single_vias`), which
/// the cell records apart from the named vias' cuts that G13 reads, the
/// wires that they ended at the cell's edge and those that may meet a
/// neighbour's, each its caller's object (`O`), which it holds as given;
/// and the pads of the rooms that they kept for G13's end pads (`apply`).
#[derive(Clone, Debug)]
pub struct Own<O> {
    pub abutting: BTreeSet<Edge>,
    pub positions: Named<i64>,
    pub drawn: Named<i64>,
    pub lowerings: u64,
    pub cuts_kept: Named<String>,
    pub vias_found: BTreeSet<String>,
    pub named_cuts: Vec<O>,
    pub single_vias: Vec<O>,
    pub to_edges: Vec<O>,
    pub meeting: Vec<O>,
    pub reserved_pads: Vec<Rect>,
}

impl<O> Default for Own<O> {
    fn default() -> Self {
        Own {
            abutting: BTreeSet::new(),
            positions: Named::default(),
            drawn: Named::default(),
            lowerings: 0,
            cuts_kept: Named::default(),
            vias_found: BTreeSet::new(),
            named_cuts: Vec::new(),
            single_vias: Vec::new(),
            to_edges: Vec::new(),
            meeting: Vec::new(),
            reserved_pads: Vec::new(),
        }
    }
}

/// A count past 64 bits, which Python's int held and the state doesn't.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Past64Bits;

impl<O> Own<O> {
    /// Adds `fingers` to those drawn of `device`, as `drawn.get(device, 0)
    /// + fingers` did.
    pub fn add_drawn(&mut self, device: String, fingers: i64) -> Result<(), Past64Bits> {
        let sum = self
            .drawn
            .get(&device)
            .copied()
            .unwrap_or(0)
            .checked_add(fingers)
            .ok_or(Past64Bits)?;
        self.drawn.insert(device, sum);
        Ok(())
    }

    /// The wires that a lowering ended at the cell's edge and those that
    /// may meet a neighbour's, after those before: `apply`'s first writes.
    pub fn took_wires(&mut self, to_edges: Vec<O>, meeting: Vec<O>) {
        self.to_edges.extend(to_edges);
        self.meeting.extend(meeting);
    }

    /// Why a lowering kept vias at one cut, each by its group, a later
    /// reason replacing one before, as `dict.update` did.
    pub fn took_cuts(&mut self, cuts_kept: Vec<(String, String)>) {
        for (group, why) in cuts_kept {
            self.cuts_kept.insert(group, why);
        }
    }

    /// A lowering counted among those that drew, nothing changed where the
    /// count would pass 64 bits; `apply` then adds the vias that it found
    /// and the cuts that its named vias drew, each in turn.
    pub fn count_lowering(&mut self) -> Result<(), Past64Bits> {
        self.lowerings = self.lowerings.checked_add(1).ok_or(Past64Bits)?;
        Ok(())
    }

    /// A pad of a room that a lowering kept for G13's end pads, after those
    /// before, each as `apply` computes it.
    pub fn reserve_pad(&mut self, pad: Rect) {
        self.reserved_pads.push(pad);
    }

    /// Every object of the caller's that it holds, in no particular order.
    pub fn objects(&self) -> impl Iterator<Item = &O> {
        self.named_cuts
            .iter()
            .chain(&self.single_vias)
            .chain(&self.to_edges)
            .chain(&self.meeting)
    }
}

/// A message as its caller gave it (`object`, Python's) and its bytes,
/// which the drawing program decodes into the message's Rust type (`M`)
/// as it reads it (`decoded`): what the rows' placement took and gave,
/// held once, decoded only where read. The bytes are a shared buffer,
/// which never changes, so that a copy of the state shares them.
#[derive(Clone, Debug)]
pub struct Held<O, M> {
    pub object: O,
    pub bytes: Arc<[u8]>,
    message: std::marker::PhantomData<fn() -> M>,
}

impl<O, M: buffa::Message> Held<O, M> {
    pub fn new(object: O, bytes: impl Into<Arc<[u8]>>) -> Self {
        Held {
            object,
            bytes: bytes.into(),
            message: std::marker::PhantomData,
        }
    }

    /// The message, decoded from its bytes.
    pub fn decoded(&self) -> Result<M, buffa::DecodeError> {
        build_decode::decode(&self.bytes)
    }
}

/// The rows as placed: the caller's view (`rows`, Python's `NativeRows`)
/// and the bytes of the placement's result message that it was read from
/// (`placed`), None for rows made otherwise, a shared buffer as a held
/// message's is.
#[derive(Clone, Debug)]
pub struct Native<O> {
    pub rows: O,
    pub placed: Option<Arc<[u8]>>,
}

impl<O> Native<O> {
    /// The placement's result message, decoded, if the rows have one.
    pub fn placed(
        &self,
    ) -> Option<Result<placement_rust_proto::ledare::rows::Placed, buffa::DecodeError>> {
        self.placed
            .as_ref()
            .map(|bytes| build_decode::decode::<placement_rust_proto::ledare::rows::Placed>(bytes))
    }
}

/// Where a layout's statements state the rows' gaps (`StatedGap.source`):
/// each frame's gaps' sources, and those between the frames.
pub type GapSources = (Vec<Vec<String>>, Vec<String>);

/// The native rows as placed and what placing them again needs, beside
/// them (`Layout.place_rows`, `place_frames`, `_place_again`): the rows as
/// placed (`native`), the caller's view, `NativeRows`, with the placement's
/// result message that it was read from, if any; where the rows' shapes
/// and description stand among the cell's (`native_at`); how much was
/// drawn before and after them (`before_rows`, `after_rows`); the
/// descriptions; the dummies that the rows drew; and, where rows of cells
/// place instances, the Libraries of their cells, the modules below the
/// schematic's and the subcells that the placement's request carries, the
/// meets and fill groups between rows of cells and where statements state
/// the gaps, both those that the rows were placed with and those of the
/// call placing them (`candidate_`), the instances as placed, by name,
/// the cells as placed, each the caller's object, and the nets of each row
/// whose contacts the routing takes none of, whose pads the rows draw at
/// their least area (`PlaceRequest.untaken`), which every placement of them
/// again carries.
#[derive(Clone, Debug)]
pub struct Rows<O> {
    pub native: Option<Native<O>>,
    pub native_at: [usize; 3],
    pub before_rows: Vec<usize>,
    pub after_rows: Vec<usize>,
    pub descriptions: Vec<String>,
    pub dummies: Vec<Held<O, circuit_rust_proto::ledare::Mosfet>>,
    pub libraries: Vec<Held<O, cell_rust_proto::ledare::Library>>,
    pub modules: Vec<Held<O, circuit_rust_proto::ledare::Module>>,
    pub subcells: Vec<Held<O, placement_rust_proto::ledare::rows::Subcell>>,
    pub child_interfaces: Vec<Held<O, placement_rust_proto::ledare::rows::ChildInterface>>,
    pub meets: Vec<Held<O, placement_rust_proto::ledare::rows::Meet>>,
    pub candidate_meets: Vec<Held<O, placement_rust_proto::ledare::rows::Meet>>,
    pub fill_groups: Vec<Held<O, placement_rust_proto::ledare::rows::FillGroup>>,
    pub candidate_fill_groups: Vec<Held<O, placement_rust_proto::ledare::rows::FillGroup>>,
    pub gap_sources: GapSources,
    pub candidate_gap_sources: GapSources,
    pub instances: Named<O>,
    pub row_cells: Vec<O>,
    pub untaken: Vec<placement_rust_proto::ledare::rows::Untaken>,
}

impl<O> Default for Rows<O> {
    fn default() -> Self {
        Rows {
            native: None,
            native_at: [0, 0, 0],
            before_rows: Vec::new(),
            after_rows: Vec::new(),
            descriptions: Vec::new(),
            dummies: Vec::new(),
            libraries: Vec::new(),
            modules: Vec::new(),
            subcells: Vec::new(),
            child_interfaces: Vec::new(),
            meets: Vec::new(),
            candidate_meets: Vec::new(),
            fill_groups: Vec::new(),
            candidate_fill_groups: Vec::new(),
            gap_sources: (Vec::new(), Vec::new()),
            candidate_gap_sources: (Vec::new(), Vec::new()),
            instances: Named::default(),
            row_cells: Vec::new(),
            untaken: Vec::new(),
        }
    }
}

impl<O> Rows<O> {
    /// Every object of the caller's that it holds, in no particular order.
    pub fn objects(&self) -> impl Iterator<Item = &O> {
        self.native
            .iter()
            .map(|native| &native.rows)
            .chain(self.dummies.iter().map(|h| &h.object))
            .chain(self.libraries.iter().map(|h| &h.object))
            .chain(self.modules.iter().map(|h| &h.object))
            .chain(self.subcells.iter().map(|h| &h.object))
            .chain(self.child_interfaces.iter().map(|h| &h.object))
            .chain(self.meets.iter().map(|h| &h.object))
            .chain(self.candidate_meets.iter().map(|h| &h.object))
            .chain(self.fill_groups.iter().map(|h| &h.object))
            .chain(self.candidate_fill_groups.iter().map(|h| &h.object))
            .chain(self.instances.entries().iter().map(|(_, o)| o))
            .chain(&self.row_cells)
    }
}

#[cfg(test)]
#[path = "draw_state_tests.rs"]
mod tests;
