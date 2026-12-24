// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The order that a variant's text gives its places left to right: its
//! columns', its bands' ends and the cell's edges (stick_format.md, "Row
//! ends", "What the order binds"), which the checks of the text read where
//! they compare a column with a band's end or a wire's stretch with
//! another's: the order of a wire's or a strap's joins, `keep_clear`'s wires and
//! straps, and the track merges.
//!
//! A column's place in `columns` binds it against a band's ends only where
//! the variant binds the pair (`Variant.bound`, [`crate::variant::Bound`]):
//! once a column is unordered against a band, the order among a frame's
//! places is partial. [`Order::forced`] is that partial order, built from
//! the bound relations alone: each two columns whose metal overlaps in
//! height ([`crate::variant::Bound::Columns`]), each bound pair of a column
//! and a band, each band's left end before its right, the frames left to
//! right and the cell's edges beyond everything, never from the list's
//! adjacency, so that two columns that share no metal, or a column and a
//! band that it doesn't reach, take no relation from their places in the
//! list.
//!
//! A place is involved where it is a column that is unordered against a
//! band, or an end of a band that a column is unordered against
//! ([`Order::involved`]). The checks compare two places by that partial
//! order alone where either is involved, and by their places in `columns`,
//! directly and never through a chain, where neither is, as they did before
//! the word existed ([`Order::before`], [`Order::not_after`]). So a
//! diagram without `unordered` is judged as it was, and no comparison of an
//! involved place takes anything from the list: a column that doesn't reach
//! a band that another column is unordered against loses the list's
//! comparison with that band, which a conflict check reads as no conflict
//! and a safety check as no proof (below).
//!
//! Its readers are of two kinds, and an order that the text doesn't give
//! goes opposite ways in them. A conflict check refuses what can't hold, a
//! merge whose wires must overlap, a join written against `columns`, two
//! rails' ends against a strap's order: it refuses only a proven conflict,
//! by [`Order::before`] and [`Order::not_after`], so that an unknown order
//! accepts, and the lowering and `finish` hold what the text leaves open. A
//! safety check refuses what might break what nothing later holds, `keep_clear`'s
//! keeping other nets off its rows, which the lowering doesn't hold: where
//! an involved place takes part, it accepts only a separation that the
//! bound relations prove, every link of the proof one of them
//! ([`Order::bound_not_after`], [`Extent::proven_left_of`],
//! [`Extent::proven_right_of`]), so that it refuses where the order allows
//! a breach, a partial overlap too.
//!
//! A wire's or a strap's extent keeps each of its joins' bounds whole
//! ([`Extent`]): where the order compares two bounds to no side, it keeps
//! both, as either may be the one that holds, and a verdict holds only where
//! some bound of one forces it against some bound of the other, or, where
//! it asks that every placement agree, every pair of them does.

use std::collections::{BTreeMap, BTreeSet};

use crate::variant::{Against, Id};

/// A place in `columns`: a frame's index, then an index in its `columns`.
pub(crate) type X = (usize, usize);

/// What gives a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Kind {
    /// A column's place.
    Column(Id),
    /// A band's left end.
    Left(Id),
    /// A band's right end.
    Right(Id),
    /// The cell's left edge, left of every other place.
    LeftEdge,
    /// The cell's right edge, right of every other place.
    RightEdge,
}

/// A place left to right: where `columns` writes it, and what gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Place {
    /// Its place in `columns`; an edge's is its frame's first or last.
    pub at: X,
    /// What gives it.
    pub kind: Kind,
}

/// The order of a variant's places.
#[derive(Clone)]
pub(crate) struct Order {
    /// Each place's successors under the bound relations, within its frame.
    next: BTreeMap<Kind, Vec<Kind>>,
    /// The involved places: each column that is unordered against a band,
    /// and both ends of each band that a column is unordered against.
    involved: BTreeSet<Kind>,
    /// Whether every place counts as involved ([`Order::bound_only`]).
    every: bool,
}

impl Order {
    /// The order of a variant whose bands' ends stand at `ends`, whose
    /// bound pairs of columns are `columns` (each two whose metal overlaps
    /// in height, the one written first first), whose bound pairs of a
    /// column and a band are `bound` (each a column, a band whose height it
    /// reaches and isn't unordered against, and where `columns` puts it),
    /// and whose columns are unordered against `released`, each a column
    /// and a band.
    pub(crate) fn new(
        ends: &BTreeMap<Id, (X, X)>,
        columns: &[(Id, Id)],
        bound: &[(Id, Id, Against)],
        released: BTreeSet<(Id, Id)>,
    ) -> Order {
        let mut next: BTreeMap<Kind, Vec<Kind>> = BTreeMap::new();
        let mut edge = |a: Kind, b: Kind| next.entry(a).or_default().push(b);
        for &(left, right) in columns {
            edge(Kind::Column(left), Kind::Column(right));
        }
        for &band in ends.keys() {
            edge(Kind::Left(band), Kind::Right(band));
        }
        for &(column, band, against) in bound {
            let c = Kind::Column(column);
            match against {
                Against::Left => edge(c, Kind::Left(band)),
                Against::Within => {
                    edge(Kind::Left(band), c);
                    edge(c, Kind::Right(band));
                }
                Against::Right => edge(Kind::Right(band), c),
            }
        }
        let mut involved = BTreeSet::new();
        for &(column, band) in &released {
            involved.extend([Kind::Column(column), Kind::Left(band), Kind::Right(band)]);
        }
        Order {
            next,
            involved,
            every: false,
        }
    }

    /// The same order with every place involved, so that every check reads
    /// the bound relations alone ([`Order::forced`]), never the list: what a
    /// check says stands somewhere for certain, where the list alone would
    /// say it of a place that `columns` binds to nothing.
    pub(crate) fn bound_only(&self) -> Order {
        Order {
            every: true,
            ..self.clone()
        }
    }

    /// Whether `a` or `b` is involved: a column that is unordered against a
    /// band, or an end of a band that a column is unordered against.
    pub(crate) fn involved(&self, a: Place, b: Place) -> bool {
        self.every || self.involved.contains(&a.kind) || self.involved.contains(&b.kind)
    }

    /// Whether the bound relations put `a` strictly left of `b`: the cell's
    /// left edge before every other place and its right edge after, a
    /// frame's places before the next frame's, and within a frame a chain
    /// of bound relations from `a` to `b`.
    pub(crate) fn forced(&self, a: Place, b: Place) -> bool {
        if a.kind == b.kind {
            return false;
        }
        match (a.kind, b.kind) {
            (Kind::RightEdge, _) | (_, Kind::LeftEdge) => return false,
            (Kind::LeftEdge, _) | (_, Kind::RightEdge) => return true,
            _ => {}
        }
        if a.at.0 != b.at.0 {
            return a.at.0 < b.at.0;
        }
        let mut seen: BTreeSet<Kind> = BTreeSet::new();
        let mut todo = vec![a.kind];
        while let Some(kind) = todo.pop() {
            for &n in self.next.get(&kind).into_iter().flatten() {
                if n == b.kind {
                    return true;
                }
                if seen.insert(n) {
                    todo.push(n);
                }
            }
        }
        false
    }

    /// Whether a check takes `a` to stand left of `b`: by the bound
    /// relations alone ([`Order::forced`]) where either is involved
    /// ([`Order::involved`]), else by their places in `columns`.
    pub(crate) fn before(&self, a: Place, b: Place) -> bool {
        if self.involved(a, b) {
            self.forced(a, b)
        } else {
            a.at < b.at
        }
    }

    /// Whether the bound relations alone put `a` at or left of `b`: the
    /// same place, or [`Order::forced`], whatever is involved, as a safety
    /// check's proof reads every link.
    pub(crate) fn bound_not_after(&self, a: Place, b: Place) -> bool {
        a.kind == b.kind || self.forced(a, b)
    }

    /// Whether any of `places` is involved ([`Order::involved`]).
    pub(crate) fn any_involved(&self, places: impl IntoIterator<Item = Place>) -> bool {
        places.into_iter().any(|p| self.involved.contains(&p.kind))
    }

    /// Whether a check takes `a` to stand left of `b` or at its place, as
    /// [`Order::before`]: a place is at its own place, and two places of
    /// which either is involved are at one place only where they are one.
    pub(crate) fn not_after(&self, a: Place, b: Place) -> bool {
        if a.kind == b.kind {
            true
        } else if self.involved(a, b) {
            self.forced(a, b)
        } else {
            a.at <= b.at
        }
    }
}

/// The bounds of one join's place: it stands right of, or at, each of
/// `lows`, and left of, or at, each of `highs`; every bound kept, as two
/// that the order compares to no side may each be the one that holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Bounds {
    /// The places that it stands at or right of.
    pub lows: Vec<Place>,
    /// The places that it stands at or left of.
    pub highs: Vec<Place>,
}

/// Where a wire or a strap is held (`checks::index`'s `extent_of`): each of its
/// joins' bounds, and those of its sets of contacts or gate straps apart, which
/// `keep_clear` reads.
///
/// Its storage is quadratic in the joins, as each set keeps every column that is
/// held on a side of it as a bound, and the readers' scans of pairs of bounds
/// multiply it, each pair of which an involved place's comparison searches the
/// frame's bound relations for: fine at today's sizes, at most eight joins to a
/// wire or a strap, and a wire of forty is checked in well under a second
/// (`a_long_wire_is_checked_quickly`).
#[derive(Clone, Debug, Default)]
pub(crate) struct Extent {
    /// Each join's bounds.
    pub joins: Vec<Bounds>,
    /// Each set's bounds: its band's ends, and the columns held left of it
    /// and right of it, which its run stands it between.
    pub sets: Vec<Bounds>,
}

impl Extent {
    fn lows(&self) -> impl Iterator<Item = Place> + '_ {
        self.joins.iter().flat_map(|b| b.lows.iter().copied())
    }

    fn highs(&self) -> impl Iterator<Item = Place> + '_ {
        self.joins.iter().flat_map(|b| b.highs.iter().copied())
    }

    /// Whether it certainly runs a stretch: some join's high bound stands
    /// at or left of some join's low bound, so that the run covers what is
    /// between, as of no set of contacts alone.
    pub(crate) fn runs(&self, order: &Order) -> bool {
        self.highs()
            .any(|h| self.lows().any(|l| order.not_after(h, l)))
    }

    /// Every place that bounds a join of it.
    pub(crate) fn places(&self) -> impl Iterator<Item = Place> + '_ {
        self.lows().chain(self.highs())
    }

    /// Whether the bound relations prove its rightmost possible extent left
    /// of `p`: every join stands left of it, by one of its high bounds, a
    /// column's own place or a set's band's right end or a column written
    /// after it, at or left of `p` ([`Order::bound_not_after`]).
    pub(crate) fn proven_left_of(&self, order: &Order, p: Place) -> bool {
        self.joins
            .iter()
            .all(|j| j.highs.iter().any(|&h| order.bound_not_after(h, p)))
    }

    /// Whether the bound relations prove its leftmost possible extent right
    /// of `p`, as [`Extent::proven_left_of`] the other way.
    pub(crate) fn proven_right_of(&self, order: &Order, p: Place) -> bool {
        self.joins
            .iter()
            .all(|j| j.lows.iter().any(|&l| order.bound_not_after(p, l)))
    }

    /// Whether its run certainly reaches left of `p`: some join stands
    /// left of it, by one of its high bounds.
    pub(crate) fn starts_left_of(&self, order: &Order, p: Place) -> bool {
        self.highs().any(|h| order.before(h, p))
    }

    /// Whether its run certainly reaches right of `p`: some join stands
    /// right of it, by one of its low bounds.
    pub(crate) fn ends_right_of(&self, order: &Order, p: Place) -> bool {
        self.lows().any(|l| order.before(p, l))
    }
}

/// Whether two extents certainly overlap, more than at one place: each
/// certainly runs a stretch, and each starts left of where the other ends,
/// a join of one left of a join of the other both ways.
pub(crate) fn overlap(order: &Order, a: &Extent, b: &Extent) -> bool {
    a.runs(order)
        && b.runs(order)
        && a.highs().any(|h| b.lows().any(|l| order.before(h, l)))
        && b.highs().any(|h| a.lows().any(|l| order.before(h, l)))
}

/// Whether `b`'s run certainly stands wholly left of `a`'s: each runs a
/// stretch, and every low bound of `b` stands left of every high bound of
/// `a`, so that every placement agrees.
pub(crate) fn wholly_left_of(order: &Order, b: &Extent, a: &Extent) -> bool {
    a.runs(order) && b.runs(order) && b.lows().all(|l| a.highs().all(|h| order.before(l, h)))
}

/// Whether the bound relations prove `extent` disjoint from a row whose
/// ends are `l` and `r`: wholly left of its left end or wholly right of its
/// right end, every link of the proof a bound relation.
pub(crate) fn proven_disjoint(order: &Order, extent: &Extent, l: Place, r: Place) -> bool {
    extent.proven_left_of(order, l) || extent.proven_right_of(order, r)
}

/// Whether a set whose bounds are `set` certainly stands strictly between
/// `l` and `r`, a row's ends.
pub(crate) fn inside(order: &Order, set: &Bounds, l: Place, r: Place) -> bool {
    set.lows.iter().any(|&lo| order.before(l, lo))
        && set.highs.iter().any(|&hi| order.before(hi, r))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where a join of a wire or a strap stands left to right, as the written
    /// order puts it: at a place, a column's or an edge, or somewhere strictly
    /// between two, a band's ends.
    #[derive(Clone, Copy, Debug)]
    enum Spot {
        /// At a place.
        At(Place),
        /// Between a band's ends.
        Within(Place, Place),
    }

    impl Extent {
        /// The extent of a wire or a strap whose joins stand at `items`, in the
        /// order written: a column at its place, a set between its band's ends
        /// and right of every column written before it, left of every one
        /// written after, as its run's pieces stand its joins in that order.
        fn of(items: &[Vec<Spot>]) -> Extent {
            let at = |item: &[Spot]| -> Vec<Place> {
                item.iter()
                    .filter_map(|spot| match spot {
                        Spot::At(p) => Some(*p),
                        Spot::Within(..) => None,
                    })
                    .collect()
            };
            let mut extent = Extent::default();
            for (i, item) in items.iter().enumerate() {
                for spot in item {
                    let bounds = match *spot {
                        Spot::At(p) => Bounds {
                            lows: vec![p],
                            highs: vec![p],
                        },
                        Spot::Within(l, r) => {
                            let mut lows = vec![l];
                            lows.extend(items[..i].iter().flat_map(|item| at(item)));
                            let mut highs = vec![r];
                            highs.extend(items[i + 1..].iter().flat_map(|item| at(item)));
                            let set = Bounds { lows, highs };
                            extent.sets.push(set.clone());
                            set
                        }
                    };
                    extent.joins.push(bounds);
                }
            }
            extent
        }
    }

    fn id(n: u32) -> Id {
        Id(n)
    }

    /// The places of one frame: `entries` in the order of `columns`, each a
    /// column `c<n>`, a left end `l<n>` or a right end `r<n>` of band `n`.
    struct Frame {
        columns: BTreeMap<Id, X>,
        ends: BTreeMap<Id, (X, X)>,
        lefts: BTreeMap<Id, X>,
    }

    fn frame(entries: &[&str]) -> Frame {
        let mut f = Frame {
            columns: BTreeMap::new(),
            ends: BTreeMap::new(),
            lefts: BTreeMap::new(),
        };
        for (i, e) in entries.iter().enumerate() {
            let n: u32 = e[1..].parse().unwrap();
            match &e[..1] {
                "c" => {
                    f.columns.insert(id(n), (0, i));
                }
                "l" => {
                    f.lefts.insert(id(n), (0, i));
                }
                _ => {
                    let l = f.lefts[&id(n)];
                    f.ends.insert(id(n), (l, (0, i)));
                }
            }
        }
        f
    }

    impl Frame {
        fn column(&self, n: u32) -> Place {
            Place {
                at: self.columns[&id(n)],
                kind: Kind::Column(id(n)),
            }
        }
        fn left(&self, n: u32) -> Place {
            Place {
                at: self.ends[&id(n)].0,
                kind: Kind::Left(id(n)),
            }
        }
        fn right(&self, n: u32) -> Place {
            Place {
                at: self.ends[&id(n)].1,
                kind: Kind::Right(id(n)),
            }
        }
        /// The order of the frame whose columns' metal all overlaps in
        /// height, so that each two are bound in the order of `columns`.
        fn order(&self, bound: &[(u32, u32, Against)], released: &[(u32, u32)]) -> Order {
            let mut sorted: Vec<(X, Id)> = self.columns.iter().map(|(&c, &at)| (at, c)).collect();
            sorted.sort();
            let pairs: Vec<(u32, u32)> = sorted
                .iter()
                .enumerate()
                .flat_map(|(i, &(_, a))| sorted[i + 1..].iter().map(move |&(_, b)| (a.0, b.0)))
                .collect();
            self.order_with(&pairs, bound, released)
        }

        /// The order of the frame whose bound pairs of columns are
        /// `columns` alone.
        fn order_with(
            &self,
            columns: &[(u32, u32)],
            bound: &[(u32, u32, Against)],
            released: &[(u32, u32)],
        ) -> Order {
            let columns: Vec<(Id, Id)> = columns.iter().map(|&(a, b)| (id(a), id(b))).collect();
            let bound: Vec<(Id, Id, Against)> =
                bound.iter().map(|&(c, b, a)| (id(c), id(b), a)).collect();
            let released = released.iter().map(|&(c, b)| (id(c), id(b))).collect();
            Order::new(&self.ends, &columns, &bound, released)
        }
    }

    #[test]
    fn a_column_unordered_against_a_band_is_ordered_by_bound_relations_alone() {
        // l10, c1, r10, c2, l20, r20: c1 within band 10, c2 left of band 20
        // and unordered against band 10.
        let f = frame(&["l10", "c1", "r10", "c2", "l20", "r20"]);
        let o = f.order(
            &[(1, 10, Against::Within), (2, 20, Against::Left)],
            &[(2, 10)],
        );
        // c1 < c2 by their bound pair, and r10 against c2 by none.
        assert!(o.forced(f.left(10), f.column(2)));
        assert!(!o.forced(f.right(10), f.column(2)));
        assert!(!o.before(f.right(10), f.column(2)));
        // Band 10 is involved, as c2 is unordered against it, so its ends
        // are compared by the bound relations alone, even with band 20's,
        // which nothing relates them to; two uninvolved places, c1's and
        // band 20's left end, by their places in `columns`.
        assert!(!o.before(f.right(10), f.left(20)));
        assert!(!o.forced(f.right(10), f.left(20)));
        assert!(o.before(f.column(1), f.left(20)));
    }

    #[test]
    fn a_column_that_reaches_no_band_adds_no_relation_to_it() {
        // r10, c3, c1, c2: c1 and c2 unordered against band 10, and c3,
        // after its right end, doesn't reach it, so it has no bound pair:
        // nothing orders r10 against c1, the list's adjacency least of all.
        let f = frame(&["l10", "r10", "c3", "c1", "c2"]);
        let o = f.order(&[], &[(1, 10), (2, 10)]);
        assert!(!o.forced(f.right(10), f.column(1)));
        assert!(!o.before(f.right(10), f.column(1)));
        // Where c3 reaches the band, it orders it through c3.
        let o = f.order(&[(3, 10, Against::Right)], &[(1, 10), (2, 10)]);
        assert!(o.before(f.right(10), f.column(1)));
    }

    #[test]
    fn an_extent_keeps_bounds_that_the_order_doesnt_compare() {
        // a, l10, x, b, y, r10, with x and b unordered against band 10: a
        // wire of a, contacts of band 10 and b, and one of x and y. The
        // first's set has the low bounds l10 and a, its high bounds r10 and
        // b, and b, incomparable with r10, stays a bound: b stands right of
        // x, so the two wires overlap from x to b.
        let f = frame(&["c1", "l10", "c2", "c3", "c4", "r10"]);
        let o = f.order(
            &[(1, 10, Against::Left), (4, 10, Against::Within)],
            &[(2, 10), (3, 10)],
        );
        let first = Extent::of(&[
            vec![Spot::At(f.column(1))],
            vec![Spot::Within(f.left(10), f.right(10))],
            vec![Spot::At(f.column(3))],
        ]);
        assert_eq!(first.sets[0].highs, vec![f.right(10), f.column(3)]);
        let second = Extent::of(&[vec![Spot::At(f.column(2))], vec![Spot::At(f.column(4))]]);
        assert!(overlap(&o, &first, &second));
    }

    #[test]
    fn two_extents_overlap_only_where_the_order_forces_it() {
        // l10, r10, a, b, d: one wire from band 10's contacts to d, another
        // from a to b, a and b unordered against band 10: both may stand
        // left of the contacts, so they needn't overlap; and with them
        // ordered right of band 10, they must.
        let f = frame(&["l10", "r10", "c1", "c2", "c3"]);
        let contacts_to_d = Extent::of(&[
            vec![Spot::Within(f.left(10), f.right(10))],
            vec![Spot::At(f.column(3))],
        ]);
        let a_to_b = Extent::of(&[vec![Spot::At(f.column(1))], vec![Spot::At(f.column(2))]]);
        let released = f.order(&[], &[(1, 10), (2, 10)]);
        assert!(!overlap(&released, &contacts_to_d, &a_to_b));
        assert!(!wholly_left_of(&released, &a_to_b, &contacts_to_d));
        let bound = f.order(&[(1, 10, Against::Right), (2, 10, Against::Right)], &[]);
        assert!(overlap(&bound, &contacts_to_d, &a_to_b));
    }

    #[test]
    fn one_extent_stands_wholly_left_of_another_where_every_pair_of_bounds_does() {
        // c1, c2, c3, c4, none involved: a wire from c1 to c2 stands wholly
        // left of one from c3 to c4, by the columns' places, and not the
        // other way round, nor where they share c2.
        let f = frame(&["c1", "c2", "c3", "c4"]);
        let o = f.order(&[], &[]);
        let wire = |a: u32, b: u32| {
            Extent::of(&[vec![Spot::At(f.column(a))], vec![Spot::At(f.column(b))]])
        };
        assert!(wholly_left_of(&o, &wire(1, 2), &wire(3, 4)));
        assert!(!wholly_left_of(&o, &wire(3, 4), &wire(1, 2)));
        assert!(!wholly_left_of(&o, &wire(1, 2), &wire(2, 3)));
    }

    #[test]
    fn wholly_left_of_takes_an_involved_place_through_a_chain_of_bound_relations() {
        // l10, r10, c4, c5, c6, with c6 unordered against band 10, so that
        // band 10 is involved: a wire from band 10's contacts to c4 stands
        // wholly left of one from c5 to c6 only through the chain l10, r10,
        // c4, c5, c6, where c4 stands right of band 10; without that bound
        // pair, nothing orders band 10's ends against c5.
        let f = frame(&["l10", "r10", "c4", "c5", "c6"]);
        let contacts_to_c4 = Extent::of(&[
            vec![Spot::Within(f.left(10), f.right(10))],
            vec![Spot::At(f.column(4))],
        ]);
        let c5_to_c6 = Extent::of(&[vec![Spot::At(f.column(5))], vec![Spot::At(f.column(6))]]);
        let chained = f.order(&[(4, 10, Against::Right)], &[(6, 10)]);
        assert!(wholly_left_of(&chained, &contacts_to_c4, &c5_to_c6));
        let unchained = f.order(&[], &[(6, 10)]);
        assert!(!wholly_left_of(&unchained, &contacts_to_c4, &c5_to_c6));
        // The same text without `unordered` reads the list: band 10's left
        // end before c5.
        let listed = f.order(&[], &[]);
        assert!(wholly_left_of(&listed, &contacts_to_c4, &c5_to_c6));
    }

    #[test]
    fn a_column_that_reaches_no_involved_band_is_compared_with_it_by_no_list() {
        // l10, r10, e, a, b, d: a and b unordered against band 10, and e,
        // after its right end, doesn't reach it: a wire from band 10's
        // contacts to d and one from e to b needn't overlap, as e, a and b
        // may all stand left of band 10, whose ends nothing relates to e.
        let f = frame(&["l10", "r10", "c5", "c1", "c2", "c3"]);
        let o = f.order(&[], &[(1, 10), (2, 10)]);
        let contacts_to_d = Extent::of(&[
            vec![Spot::Within(f.left(10), f.right(10))],
            vec![Spot::At(f.column(3))],
        ]);
        let e_to_b = Extent::of(&[
            vec![Spot::At(f.column(5))],
            vec![Spot::At(f.column(1))],
            vec![Spot::At(f.column(2))],
        ]);
        assert!(!o.before(f.right(10), f.column(5)));
        assert!(!overlap(&o, &contacts_to_d, &e_to_b));
    }

    #[test]
    fn an_involved_end_is_at_or_left_of_another_bands_end_by_no_list() {
        // l10, r10, l20, r20, c1, with c1 unordered against band 10: a
        // strap of band 10's contacts and band 20's, sets alone, runs a
        // stretch only where band 10's right end stands at or left of band
        // 20's left end, which the list says, and which nothing that the
        // order binds does once band 10 is involved.
        let f = frame(&["l10", "r10", "l20", "r20", "c1"]);
        let sets = Extent::of(&[
            vec![Spot::Within(f.left(10), f.right(10))],
            vec![Spot::Within(f.left(20), f.right(20))],
        ]);
        let listed = f.order(&[], &[]);
        assert!(listed.not_after(f.right(10), f.left(20)));
        assert!(sets.runs(&listed));
        let involved = f.order(&[], &[(1, 10)]);
        assert!(!involved.not_after(f.right(10), f.left(20)));
        assert!(!sets.runs(&involved));
        // Nor do the bound relations prove band 20's set clear of band
        // 10: a safety check refuses it.
        let set20 = Extent::of(&[vec![Spot::Within(f.left(20), f.right(20))]]);
        assert!(!proven_disjoint(&involved, &set20, f.left(10), f.right(10)));
    }

    #[test]
    fn disjointness_is_proven_by_bound_relations_alone() {
        // l10, c1, r10, l20, c2, r20: c1 within band 10, c2 within band 20
        // and right of band 10, so that band 20 extends past band 10 on the
        // right; its left end against band 10's right end, nothing.
        let f = frame(&["l10", "c1", "r10", "l20", "c2", "r20"]);
        let set20 = Extent::of(&[vec![Spot::Within(f.left(20), f.right(20))]]);
        let partial = f.order_with(
            &[(1, 2)],
            &[
                (1, 10, Against::Within),
                (2, 10, Against::Right),
                (2, 20, Against::Within),
            ],
            &[(1, 20)],
        );
        // A set of band 20 may lie over band 10, its right end past it.
        assert!(!proven_disjoint(&partial, &set20, f.left(10), f.right(10)));
        // A column that stands within band 10 by a bound relation is ordered
        // against band 20's set by none, so its wire to c2 isn't proven
        // clear of band 20 either.
        let c1_to_c2 = Extent::of(&[vec![Spot::At(f.column(1))], vec![Spot::At(f.column(2))]]);
        assert!(!proven_disjoint(
            &partial,
            &c1_to_c2,
            f.left(20),
            f.right(20)
        ));
        // c2 alone is proven right of band 10, through no list.
        let c2 = Extent::of(&[vec![Spot::At(f.column(2))]]);
        assert!(proven_disjoint(&partial, &c2, f.left(10), f.right(10)));
        // Two columns that share no metal take no order from the list: with
        // no pair of them bound, c1 isn't proven left of c2's band.
        let unpaired = f.order_with(&[], &[(1, 10, Against::Within)], &[(1, 20)]);
        let c1 = Extent::of(&[vec![Spot::At(f.column(1))]]);
        assert!(!proven_disjoint(&unpaired, &c1, f.left(20), f.right(20)));
        // Where c1 is bound left of band 20, it is.
        let bound = f.order_with(&[], &[(1, 20, Against::Left)], &[]);
        assert!(proven_disjoint(&bound, &c1, f.left(20), f.right(20)));
    }

    #[test]
    fn disjointness_holds_every_join_on_one_side() {
        // c1, l10, r10, c2: c1 proven left of band 10 and c2 proven right of
        // it, each by a bound relation. A strap whose two joins are c1 and
        // c2, one above the other, spans band 10 across x, so each join's
        // side proven alone doesn't clear it; c1 or c2 alone is.
        let f = frame(&["c1", "l10", "r10", "c2"]);
        let o = f.order_with(&[], &[(1, 10, Against::Left), (2, 10, Against::Right)], &[]);
        let c1 = Extent::of(&[vec![Spot::At(f.column(1))]]);
        let c2 = Extent::of(&[vec![Spot::At(f.column(2))]]);
        assert!(proven_disjoint(&o, &c1, f.left(10), f.right(10)));
        assert!(proven_disjoint(&o, &c2, f.left(10), f.right(10)));
        let both = Extent::of(&[vec![Spot::At(f.column(1))], vec![Spot::At(f.column(2))]]);
        assert!(!proven_disjoint(&o, &both, f.left(10), f.right(10)));
    }

    #[test]
    fn a_long_wire_is_checked_quickly() {
        // A wire of forty joins, sets of twenty bands each between two
        // columns, every band involved, against another of forty columns:
        // the bounds' pairs, each an involved comparison that searches the
        // bound relations, take 0.28 s in the tests' unoptimized build (best
        // of five). Without `Order::forced`'s `seen`, one failing search over
        // the forty columns walks 2^39 - 1 paths, about forty hours as
        // extrapolated from smaller sets. The bound of 5 s, eighteen times
        // the first, leaves room for a loaded machine and still catches the
        // second.
        let mut entries: Vec<String> = Vec::new();
        for n in 0..20 {
            entries.push(format!("l{}", 100 + n));
        }
        for n in 0..60 {
            entries.push(format!("c{n}"));
        }
        for n in 0..20 {
            entries.push(format!("r{}", 100 + n));
        }
        let names: Vec<&str> = entries.iter().map(String::as_str).collect();
        let f = frame(&names);
        let bound: Vec<(u32, u32, Against)> =
            (0..20).map(|n| (n, 100 + n, Against::Within)).collect();
        let released: Vec<(u32, u32)> = (0..20).map(|n| (20 + n, 100 + n)).collect();
        let o = f.order(&bound, &released);
        let mut items = Vec::new();
        for n in 0..20 {
            items.push(vec![Spot::At(f.column(n))]);
            items.push(vec![Spot::Within(f.left(100 + n), f.right(100 + n))]);
        }
        let long = Extent::of(&items);
        let other = Extent::of(
            &(20..60)
                .map(|n| vec![Spot::At(f.column(n))])
                .collect::<Vec<_>>(),
        );
        let start = std::time::Instant::now();
        let _ = overlap(&o, &long, &other);
        let _ = wholly_left_of(&o, &long, &other);
        let _ = wholly_left_of(&o, &other, &long);
        assert!(
            start.elapsed() < std::time::Duration::from_secs(5),
            "{:?}",
            start.elapsed()
        );
    }

    #[test]
    fn a_set_stands_inside_a_row_where_some_bound_of_each_side_puts_it() {
        // l10, l20, c1, r20, c2, r10: band 20's set, after c1, which is
        // within band 10 and unordered against band 20, so that band 20 is
        // involved; c2 within band 10 and right of band 20. The set stands
        // right of c1 and left of r20, which c2 stands left of r10.
        let f = frame(&["l10", "l20", "c1", "r20", "c2", "r10"]);
        let set = Extent::of(&[
            vec![Spot::At(f.column(1))],
            vec![Spot::Within(f.left(20), f.right(20))],
        ])
        .sets
        .remove(0);
        let o = f.order(
            &[
                (1, 10, Against::Within),
                (2, 10, Against::Within),
                (2, 20, Against::Right),
            ],
            &[(1, 20)],
        );
        assert!(inside(&o, &set, f.left(10), f.right(10)));
        // Nothing stands it strictly right of c1 itself.
        assert!(!inside(&o, &set, f.column(1), f.right(10)));
        // Without c2's pair with band 20, band 20's involved right end is
        // ordered against band 10's by nothing, the list least of all.
        let o = f.order(
            &[(1, 10, Against::Within), (2, 10, Against::Within)],
            &[(1, 20)],
        );
        assert!(!inside(&o, &set, f.left(10), f.right(10)));
    }
}
