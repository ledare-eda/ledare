// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The pieces that a layer's shapes of one net make, touching, as shapes
//! are added: the old relaxed_rules.py's `_Joined` and `_pieces`, which called
//! them through ledare.layout._core (proposals/done/rows_in_rust.md, step 6's
//! follow-up); G13's passes in the drawing program call them now.
//!
//! A shape is one by Python's equality of a `Shape`: its layer, rectangle,
//! net and whether it is a relaxed strip, not its source. Which shape
//! stands for a piece is Python's: where an added shape joins pieces, it
//! stands for them all, and where drawn shapes join pieces (`Pieces`), the
//! least by the old relaxed_rules.py's `_shape_key` stands for them, the first of
//! two that the key ties.

use std::cmp::Ordering;
use std::collections::HashMap;

use geometry::Rect;

/// A shape as Python's `Shape` compares: its source aside.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Shape {
    pub layer: String,
    pub rect: Rect,
    pub net: String,
    pub relaxed_strip: bool,
}

impl Shape {
    /// The old relaxed_rules.py's `_shape_key`, a canonical order of shapes:
    /// layer, rectangle, net. Python's strs compare by code point, as
    /// Rust's compare by their UTF-8 bytes; joined_tests.rs holds it to the
    /// cases on which mirrored_test.py held it to Python's while both were.
    /// `key_order` is its body.
    pub fn key_order(&self, other: &Shape) -> Ordering {
        key_order(
            (&self.layer, &self.rect, &self.net),
            (&other.layer, &other.rect, &other.net),
        )
    }
}

/// `Shape::key_order` of two shapes that a caller holds otherwise, each its
/// layer, its rectangle and its net, so that every crate orders shapes by
/// the one copy of `_shape_key`.
pub fn key_order(a: (&str, &Rect, &str), b: (&str, &Rect, &str)) -> Ordering {
    let key = |r: &Rect| (r.x0, r.y0, r.x1, r.y1);
    a.0.cmp(b.0)
        .then_with(|| key(a.1).cmp(&key(b.1)))
        .then_with(|| a.2.cmp(b.2))
}

/// The side of a square of the grid by which `Joined` finds the shapes
/// that an added one may touch, in nm. Not a rule that a copy of Python's
/// could drift from: a candidate search only has to find every touching
/// shape of the layer, and each is then joined, so that no answer depends
/// on which search, nor on its order (the old relaxed_rules.py's `_Near` bins
/// alike, for searches of its own).
const BIN: i64 = 2000;

fn bins(rect: &Rect) -> impl Iterator<Item = (i64, i64)> {
    let (x0, x1) = (rect.x0.div_euclid(BIN), rect.x1.div_euclid(BIN));
    let (y0, y1) = (rect.y0.div_euclid(BIN), rect.y1.div_euclid(BIN));
    (x0..=x1).flat_map(move |i| (y0..=y1).map(move |j| (i, j)))
}

/// Which conductors' shapes their layer joins, touching, transitively, as
/// one piece of a net's metal there: each shape's piece, which shapes added
/// later join.
#[derive(Default)]
pub struct Joined {
    shapes: Vec<Shape>,
    index: HashMap<Shape, usize>,
    parent: Vec<usize>,
    bins: HashMap<(String, i64, i64), Vec<usize>>,
}

impl Joined {
    /// Adds `shape`, which a conductor is (`conductor`), unless it is one
    /// of them already: its index, where it is added. The pieces that it
    /// touches, of its net, become one, which it stands for.
    pub fn add(&mut self, shape: Shape, conductor: bool) -> Option<usize> {
        if !conductor || self.index.contains_key(&shape) {
            return None;
        }
        let added = self.shapes.len();
        let mut touching: Vec<usize> = bins(&shape.rect)
            .filter_map(|(i, j)| self.bins.get(&(shape.layer.clone(), i, j)))
            .flatten()
            .copied()
            .filter(|&other| {
                let other = &self.shapes[other];
                other.net == shape.net && other.rect.touches(&shape.rect)
            })
            .collect();
        touching.sort_unstable();
        touching.dedup();
        self.parent.push(added);
        for other in touching {
            let root = self.root(other);
            self.parent[root] = added;
        }
        for (i, j) in bins(&shape.rect) {
            self.bins
                .entry((shape.layer.clone(), i, j))
                .or_default()
                .push(added);
        }
        self.index.insert(shape.clone(), added);
        self.shapes.push(shape);
        Some(added)
    }

    /// The index of the shape that stands for `shape`'s piece, the same
    /// for each of its shapes; None where `shape` isn't one of them, which
    /// stands for itself.
    pub fn piece(&mut self, shape: &Shape) -> Option<usize> {
        let found = *self.index.get(shape)?;
        Some(self.root(found))
    }

    /// `i`'s root, which its path then points to.
    fn root(&mut self, i: usize) -> usize {
        let mut root = i;
        while self.parent[root] != root {
            root = self.parent[root];
        }
        let mut at = i;
        while at != root {
            let following = self.parent[at];
            self.parent[at] = root;
            at = following;
        }
        root
    }

    pub fn shape(&self, i: usize) -> &Shape {
        &self.shapes[i]
    }
}

/// Which of Python's objects stands for a piece in `Pieces`, where equal
/// objects may be several: a drawn or an existing one, by its index among
/// the drawn then the existing; one that `Joined` holds, by its index
/// there; or the one asked of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Token {
    Given(usize),
    Joined(usize),
    Asked,
}

/// Each of the drawn and the existing shapes' piece of their net's metal
/// on the layer, with the drawn shapes drawn (`_pieces`): the pieces of
/// `joined` that a drawn shape touches are one with it, and so are the
/// drawn shapes that touch one another. A piece stands by a shape, by
/// equality, as Python's dict of them did, and by the object that Python's
/// dict held for it (`Token`), which equal ones don't share.
pub struct Pieces {
    mine: HashMap<Shape, usize>,
    parent: HashMap<Shape, (Shape, Token)>,
}

impl Pieces {
    pub fn new(joined: &mut Joined, drawn: &[Shape], existing: &[Shape]) -> Pieces {
        let mut mine = HashMap::new();
        for (i, shape) in drawn.iter().enumerate() {
            mine.entry(shape.clone()).or_insert(i);
        }
        let mut pieces = Pieces {
            mine,
            parent: HashMap::new(),
        };
        let given: Vec<(&Shape, Token)> = drawn
            .iter()
            .chain(existing)
            .enumerate()
            .map(|(i, shape)| (shape, Token::Given(i)))
            .collect();
        for i in 0..drawn.len() {
            let (shape, token) = given[i];
            for &(other, other_token) in &given[i + 1..] {
                if other.rect.touches(&shape.rect) {
                    pieces.join(joined, (shape, token), (other, other_token));
                }
            }
        }
        pieces
    }

    /// The shape that stands for `shape`'s piece, and the object that does,
    /// `token` where it is `shape`'s own.
    pub fn find(&self, joined: &mut Joined, shape: &Shape, token: Token) -> (Shape, Token) {
        let mut root = if self.mine.contains_key(shape) {
            (shape.clone(), token)
        } else {
            match joined.piece(shape) {
                Some(i) if joined.shape(i) != shape => (joined.shape(i).clone(), Token::Joined(i)),
                _ => (shape.clone(), token),
            }
        };
        while let Some(next) = self.parent.get(&root.0) {
            root = next.clone();
        }
        root
    }

    fn join(&mut self, joined: &mut Joined, a: (&Shape, Token), b: (&Shape, Token)) {
        let (ra, rb) = (self.find(joined, a.0, a.1), self.find(joined, b.0, b.1));
        // Python's sorted of the two by `_shape_key`, which keeps their
        // order where the key ties.
        let (low, high) = if rb.0.key_order(&ra.0) == Ordering::Less {
            (rb, ra)
        } else {
            (ra, rb)
        };
        if low.0 != high.0 {
            self.parent.insert(high.0, low);
        }
    }
}

#[cfg(test)]
#[path = "joined_tests.rs"]
mod tests;
