//! `Layout`'s own state, which Python's `Layout` holds
//! (proposals/layout_in_rust.md, step 5): first, the statements that the
//! layout states (`Layout.state`), in the order stated, each once, as
//! layout.py's list and its `in` kept them.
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
use std::collections::HashMap;

use statements::Kind;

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

#[cfg(test)]
#[path = "draw_state_tests.rs"]
mod tests;
