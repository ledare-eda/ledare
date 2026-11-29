// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The flatten of a stick diagram's subcells into the cell that places them
//! (subcells.py's `flatten`; stick_format.md, "Subcells"), its parts of
//! plain data, which the extension applies to the cell's own lists: the
//! order in which the subcells are flattened, and the place of each of their
//! instances among them; the names of the cell's instances as the flatten
//! places a subcell's again; and the plan of the dummies, each of a
//! subcell's joined to the cell's of its kind or new under a free name, of
//! their keys, which protobuf makes (subcells.py's `_key`). The records,
//! which are cell.py's dataclasses, the Python moves itself, until they are
//! Rust's.
//!
//! The Python's flatten read every earlier instance of the cell to place
//! each one again (`Cell.place`), removed each subcell's instance by
//! reading the list (`list.remove`), and serialized every dummy of the cell
//! again for each dummy of a subcell. Here each is found by its hash, once:
//! the work of a flatten is the items it moves, once each.

use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::Hash;

#[cfg(test)]
#[path = "flatten_tests.rs"]
mod tests;

/// The order in which a cell's subcells are flattened, of their instances'
/// names, each as the bytes of its text (UTF-8, a lone surrogate as Python's
/// "surrogatepass" writes it, which orders as its code point): the names'
/// order, as Python's `sorted` ordered the strs, by code point, two of one
/// name in the order that the cell placed them.
pub fn order(names: &[&[u8]]) -> Vec<usize> {
    let mut found: Vec<usize> = (0..names.len()).collect();
    found.sort_by(|&a, &b| names[a].cmp(names[b]));
    found
}

/// The places of the subcells' instances in the order that the flatten moves
/// them (`order`), by each instance's key, its object's identity, each place
/// taken once, in their order: an instance that the cell places twice is
/// moved twice, and finding one reads no other, where the Python's `move` of
/// a subcell read the instances before it.
pub struct Slots<K> {
    by_key: HashMap<K, VecDeque<usize>>,
}

impl<K: Hash + Eq> Slots<K> {
    /// The places of `keys`, the instances' in the order that they are
    /// moved.
    pub fn new(keys: impl IntoIterator<Item = K>) -> Slots<K> {
        let mut by_key: HashMap<K, VecDeque<usize>> = HashMap::new();
        for (at, key) in keys.into_iter().enumerate() {
            by_key.entry(key).or_default().push_back(at);
        }
        Slots { by_key }
    }

    /// The first place of `key` that isn't taken, taken; None where it has
    /// none left.
    pub fn take(&mut self, key: &K) -> Option<usize> {
        self.by_key.get_mut(key)?.pop_front()
    }
}

/// The head of a shape's scope, the path of the drawing that drew it: what
/// stands before its first "/", or all of it, as Python's
/// `scope.split("/")[0]`.
pub fn head(scope: &[u8]) -> &[u8] {
    match scope.iter().position(|&byte| byte == b'/') {
        Some(at) => &scope[..at],
        None => scope,
    }
}

/// The names of a cell's instances as the flatten moves them, each with how
/// many of the cell's instances have it: a subcell's instance removed as the
/// flatten takes it, and each instance that the subcell placed placed again
/// under its name, refused where the cell has one of that name, as
/// `Cell.place` refused it.
pub struct Names<T> {
    counts: HashMap<T, usize>,
}

impl<T: Hash + Eq> Names<T> {
    /// The names of the cell's instances, as they stand.
    pub fn new(names: impl IntoIterator<Item = T>) -> Names<T> {
        let mut counts = HashMap::new();
        for name in names {
            *counts.entry(name).or_insert(0) += 1;
        }
        Names { counts }
    }

    /// An instance of `name` removed from the cell.
    pub fn remove(&mut self, name: &T) {
        if let Some(count) = self.counts.get_mut(name) {
            *count -= 1;
            if *count == 0 {
                self.counts.remove(name);
            }
        }
    }

    /// An instance of `name` placed: false where the cell has one of that
    /// name already, which it then doesn't place.
    pub fn place(&mut self, name: T) -> bool {
        if self.counts.contains_key(&name) {
            return false;
        }
        self.counts.insert(name, 1);
        true
    }
}

/// Where a subcell's dummy goes in the cell (`Dummies::place`): joined to
/// the cell's dummy at that place among its dummies, its fingers added, or
/// a new dummy of the cell, named "dummy" and that number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dummy {
    Joined(usize),
    New(u64),
}

/// The plan of the dummies of a cell that the flatten moves its subcells'
/// into: the first of each kind among the cell's dummies, by its key, how
/// many it has, and the names that a new dummy may not take, the module's
/// devices' and instances' and the cell's dummies' as the flatten found
/// them, each as the bytes of its text, with the next number to try.
pub struct Dummies<K> {
    first: HashMap<K, usize>,
    count: usize,
    taken: HashSet<Vec<u8>>,
    next: u64,
}

impl<K: Hash + Eq> Dummies<K> {
    /// The plan of a cell whose dummies' keys are `keys`, in their order.
    pub fn new(keys: impl IntoIterator<Item = K>, taken: HashSet<Vec<u8>>) -> Dummies<K> {
        let mut first = HashMap::new();
        let mut count = 0;
        for key in keys {
            first.entry(key).or_insert(count);
            count += 1;
        }
        Dummies {
            first,
            count,
            taken,
            next: 1,
        }
    }

    /// Where a subcell's dummy of `key` goes: the cell's first dummy of its
    /// key, or a new one, the cell's last, of the least number from where
    /// the last left off whose name, "dummy" and the number, is taken by
    /// none, as the Python's shared count gave it. A new dummy's key is the
    /// cell's from then on, so that the next of its kind joins it.
    pub fn place(&mut self, key: K) -> Dummy {
        if let Some(&at) = self.first.get(&key) {
            return Dummy::Joined(at);
        }
        while self
            .taken
            .contains(format!("dummy{}", self.next).as_bytes())
        {
            self.next += 1;
        }
        let number = self.next;
        self.next += 1;
        self.first.insert(key, self.count);
        self.count += 1;
        Dummy::New(number)
    }
}
