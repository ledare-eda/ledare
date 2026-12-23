// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! How a variant holds the joins of its wires and side-by-side straps left to
//! right (stick_format.md, "Where the joins stand"), found once every thing is
//! defined ([`arrange`]), which every reader of a wire's order reads in place of
//! its text.
//!
//! A plain list says only what is connected, so a column that it lists takes
//! its side of each set of contacts or gate straps from what orders it there
//! ([`Order::side`]): `columns`, where it writes the column outside the ends of
//! the set's row and the column isn't unordered against the row, whether the
//! column reaches the row or not; and the order of the frames, where the two
//! are of two frames and nothing anchors the column in the set's. Else the side
//! is open. A column in an `in_order` or an `among` takes what that states, and
//! nothing of `columns` but what binds it wherever it is listed
//! ([`crate::variant::Bound`]).
//!
//! The columns of one run stand in the order of `columns` along it, but one that
//! something stands in another frame against those of that frame
//! ([`Order::before`]). So a column left of one that stands left of a set stands
//! left of it too, and so on the right ([`Column`]'s sides, closed over the
//! run's columns), and a text by which one of them stands right of a set and a
//! later one left of it or among it, or one among it and a later one left of
//! it, can't be held, and is refused ([`Crossed`]). A column
//! held against every set of the run and every other column parts it
//! ([`Item::One`]); the sets, the groups and the columns between two such stand
//! among each other, each group's column and each other one ([`Item::Open`])
//! with the sides that it has ([`Sides`]). A group's column has none of the
//! group's own sets, as it lands within the outermost of them, wherever its
//! order against the run's other columns leaves it. So a run whose columns all
//! have their sides is one list, its sets in the order written between them, as
//! the expansion makes the run's stops.

use std::collections::{BTreeMap, BTreeSet};

use crate::Diagnostic;
use crate::document::Span;
use crate::order::X;
use crate::variant::{
    ColumnsEntry, Def, Half, Id, Item, Join, Sides, Stated, Strap, StrapJoin, Variant,
};

/// What a join is to the order of a run.
enum What {
    /// Contacts or gate straps of a band, by their join's range.
    Set(Id, Span),
    /// A column, by its via.
    Column(Id),
    /// A wire's free end.
    Free(Half),
    /// A strap's rail, which the text writes at the end of the strap where it
    /// stands, by its range.
    Rail(Span),
}

/// A join of a wire's or of a strap's.
trait Held: Clone {
    fn what(&self) -> What;
}

impl Held for Join {
    fn what(&self) -> What {
        match self {
            Join::Via(via) => What::Column(*via),
            Join::Contacts(c) => What::Set(c.of.band, c.range),
            Join::Gate(g) => What::Set(g.of.band, g.range),
            Join::End(half, _) => What::Free(*half),
        }
    }
}

impl Held for StrapJoin {
    fn what(&self) -> What {
        match self {
            StrapJoin::Via(via) => What::Column(*via),
            StrapJoin::Contacts(c) => What::Set(c.of.band, c.range),
            StrapJoin::Gate(g) => What::Set(g.of.band, g.range),
            StrapJoin::Rail(landing) => What::Rail(landing.range),
        }
    }
}

/// What orders a variant's columns against its bands.
struct Order {
    /// Each column's place in `columns`.
    columns: BTreeMap<Id, X>,
    /// Each band's ends' places there.
    ends: BTreeMap<Id, (X, X)>,
    /// The bands that each column is unordered against.
    unordered: BTreeMap<Id, Vec<Id>>,
    /// Each band's frame.
    frames: BTreeMap<Id, usize>,
    /// The columns that something anchors in a frame left of their own
    /// (`Half::Left`) or right of it, so that the order of the frames holds them
    /// against none there.
    anchored: BTreeSet<(Id, Half)>,
}

impl Order {
    fn of(variant: &Variant) -> Order {
        let mut order = Order {
            columns: BTreeMap::new(),
            ends: BTreeMap::new(),
            unordered: BTreeMap::new(),
            frames: BTreeMap::new(),
            anchored: BTreeSet::new(),
        };
        for (f, &frame) in variant.frames.iter().enumerate() {
            let frame = variant.frame(frame);
            order.frames.extend(frame.rows.iter().map(|&row| (row, f)));
            let mut lefts: BTreeMap<Id, X> = BTreeMap::new();
            for (at, entry) in frame.columns.iter().enumerate() {
                match entry {
                    ColumnsEntry::Column(id) => {
                        order.columns.insert(*id, (f, at));
                        let unordered = variant.column(*id).unordered.clone();
                        order.unordered.insert(*id, unordered);
                    }
                    ColumnsEntry::LeftEnd(bands) => {
                        lefts.extend(bands.iter().map(|&band| (band, (f, at))));
                    }
                    ColumnsEntry::RightEnd(bands) => {
                        let ends = bands
                            .iter()
                            .filter_map(|b| Some((*b, (*lefts.get(b)?, (f, at)))));
                        order.ends.extend(ends);
                    }
                }
            }
        }
        order.anchor(variant);
        order
    }

    /// Finds the columns that something anchors in another frame: a set of a
    /// row there in their `centred_on` or in an `among` with them; and those that
    /// a symmetry statement pairs with one that is, or with a column of another
    /// frame.
    fn anchor(&mut self, variant: &Variant) {
        let mut anchored = BTreeSet::new();
        let mut at = |order: &Order, column: Id, band: Id| {
            let (Some(&(own, _)), Some(&other)) =
                (order.columns.get(&column), order.frames.get(&band))
            else {
                return;
            };
            if own != other {
                let half = if other < own { Half::Left } else { Half::Right };
                anchored.insert((column, half));
            }
        };
        for &column in self.columns.keys() {
            if let Some(over) = &variant.column(column).centred_on {
                at(self, column, over.of.band);
            }
        }
        let mut groups = |stated: Vec<Vec<What>>| {
            for joins in stated {
                for (via, band) in joins.iter().flat_map(|j| {
                    joins.iter().filter_map(move |k| match (j, k) {
                        (What::Column(via), What::Set(band, _)) => Some((*via, *band)),
                        _ => None,
                    })
                }) {
                    at(self, variant.via(via).column, band);
                }
            }
        };
        for thing in &variant.things {
            if let Def::Wire(wire) = &thing.def {
                groups(amongs(&wire.stated));
            }
        }
        let own = variant
            .frames
            .iter()
            .flat_map(|&f| &variant.frame(f).straps);
        for strap in variant.straps.iter().chain(own) {
            groups(amongs(&strap.stated));
        }
        let mut pairs: Vec<(Id, Id, bool)> = Vec::new();
        for &frame in &variant.frames {
            for s in &variant.frame(frame).symmetry {
                pairs.extend(s.columns.iter().map(|&(a, b)| (a, b, s.kind.swaps_x())));
            }
        }
        let frame = |c: Id| self.columns.get(&c).map(|&(f, _)| f);
        for &(a, b, _) in &pairs {
            if frame(a) != frame(b) {
                for column in [a, b] {
                    anchored.extend([(column, Half::Left), (column, Half::Right)]);
                }
            }
        }
        loop {
            let before = anchored.len();
            for &(a, b, swaps) in &pairs {
                for (from, to) in [(a, b), (b, a)] {
                    for half in [Half::Left, Half::Right] {
                        if anchored.contains(&(from, half)) {
                            anchored.insert((to, if swaps { half.other() } else { half }));
                        }
                    }
                }
            }
            if anchored.len() == before {
                break;
            }
        }
        self.anchored = anchored;
    }

    /// Whether `a` stands left of `b`, both of one run and `a` first in `columns`:
    /// but where they are of two frames and something stands one of them on the
    /// other's side of the frames.
    fn before(&self, a: Id, b: Id) -> bool {
        let frame = |c: Id| self.columns.get(&c).map(|&(f, _)| f);
        frame(a) == frame(b)
            || !self.anchored.contains(&(a, Half::Right))
                && !self.anchored.contains(&(b, Half::Left))
    }

    /// The side of band `band`'s contacts and gate straps that a plain list
    /// stands `column` on: `Half::Left` where it stands left of them.
    fn side(&self, column: Id, band: Id) -> Option<Half> {
        let at = *self.columns.get(&column)?;
        let frame = *self.frames.get(&band)?;
        if frame != at.0 {
            let toward = if frame < at.0 {
                Half::Left
            } else {
                Half::Right
            };
            return (!self.anchored.contains(&(column, toward))).then(|| toward.other());
        }
        if self
            .unordered
            .get(&column)
            .is_some_and(|u| u.contains(&band))
        {
            return None;
        }
        let &(left, right) = self.ends.get(&band)?;
        if at < left {
            Some(Half::Left)
        } else if at > right {
            Some(Half::Right)
        } else {
            None
        }
    }
}

/// What the joins of each `among` of `stated` are.
fn amongs<J: Held>(stated: &[Stated<J>]) -> Vec<Vec<What>> {
    stated
        .iter()
        .flat_map(|s| s.items.iter().zip(&s.among))
        .filter(|(_, among)| **among)
        .map(|(joins, _)| joins.iter().map(Held::what).collect())
        .collect()
}

/// A set of a run's: its join's range, and the item that lists it.
struct Set {
    range: Span,
    item: usize,
}

/// A column of a run's.
struct Column<J> {
    join: J,
    via: Id,
    column: Id,
    /// Its place in `columns`.
    place: Option<X>,
    /// The `among` or the `in_order` of the text that lists it, if one does.
    list: Option<usize>,
    /// The `among` that lists it, if one does, by its item.
    group: Option<usize>,
    /// The sets that it stands right of and left of, by their places among the
    /// run's, each with the column that gives the side, by its via: its own, or
    /// that of one that it stands beyond.
    right_of: BTreeMap<usize, Id>,
    left_of: BTreeMap<usize, Id>,
}

/// Two columns of a run that can't stand as its text says, each by its via:
/// `first`, which `columns` writes first, right of a set, and `second` left of it,
/// but that one of them, where `among` says which, stands among such sets, all of
/// which the other stands beyond.
struct Crossed {
    first: Id,
    second: Id,
    among: Option<Id>,
    set: usize,
}

/// How a run's text is held.
struct Run<J> {
    joins: Vec<Item<J>>,
    /// The sides of each column that is no item on its own.
    sides: BTreeMap<Id, Sides>,
    /// Each two columns that can't stand as it says, and the range of the join on
    /// the set between them.
    crossed: Vec<(Crossed, Span)>,
}

/// How the run whose text lists `plain` and states `stated` is held, each via's
/// column and range by `vias`.
fn held<J: Held>(
    order: &Order,
    vias: &BTreeMap<Id, (Id, Span)>,
    plain: Vec<J>,
    stated: &[Stated<J>],
) -> Run<J> {
    let column_of = |via: Id| vias.get(&via).map_or(via, |&(column, _)| column);
    // Where the text starts what the list holds beside a rail.
    let mut starts: Vec<u32> = stated.iter().map(|list| list.range.start).collect();
    starts.extend(plain.iter().filter_map(|join| match join.what() {
        What::Set(_, range) | What::Rail(range) => Some(range.start),
        What::Column(via) => vias.get(&via).map(|(_, range)| range.start),
        What::Free(_) => None,
    }));
    let mut first: Vec<J> = Vec::new();
    let mut last: Vec<J> = Vec::new();
    let mut middle: Vec<J> = Vec::new();
    // Each item that holds a set, by its joins, an `among`'s its columns too.
    let mut items: Vec<Item<J>> = Vec::new();
    let mut sets: Vec<Set> = Vec::new();
    let mut bands: Vec<Id> = Vec::new();
    let mut columns: Vec<Column<J>> = Vec::new();
    let column = |join: &J, via: Id, list: Option<usize>, group: Option<usize>| Column {
        join: join.clone(),
        via,
        column: column_of(via),
        place: order.columns.get(&column_of(via)).copied(),
        list,
        group,
        right_of: BTreeMap::new(),
        left_of: BTreeMap::new(),
    };
    for join in plain {
        match join.what() {
            What::Set(band, range) => {
                sets.push(Set {
                    range,
                    item: items.len(),
                });
                bands.push(band);
                items.push(Item::One(join));
            }
            What::Column(via) => columns.push(column(&join, via, None, None)),
            What::Free(Half::Left) => first.push(join),
            What::Free(Half::Right) => last.push(join),
            What::Rail(range) if starts.iter().all(|&s| range.start <= s) => first.push(join),
            What::Rail(range) if starts.iter().all(|&s| range.start >= s) => last.push(join),
            What::Rail(_) => middle.push(join),
        }
    }
    for (l, list) in stated.iter().enumerate() {
        // The sets and the columns of each item of the list.
        let mut own: Vec<(Vec<usize>, Vec<usize>)> = Vec::new();
        for (joins, &among) in list.items.iter().zip(&list.among) {
            let item = items.len();
            let (mut in_sets, mut in_columns) = (Vec::new(), Vec::new());
            for join in joins {
                match join.what() {
                    What::Set(band, range) => {
                        in_sets.push(sets.len());
                        sets.push(Set { range, item });
                        bands.push(band);
                    }
                    What::Column(via) => {
                        in_columns.push(columns.len());
                        columns.push(column(join, via, Some(l), among.then_some(item)));
                    }
                    What::Free(_) | What::Rail(_) => middle.push(join.clone()),
                }
            }
            if among {
                // Its columns in the order of this variant's `columns`.
                let mut joins = joins.clone();
                joins.sort_by_key(|join| match join.what() {
                    What::Column(via) => (1, order.columns.get(&column_of(via)).copied()),
                    _ => (0, None),
                });
                items.push(Item::Group(joins));
            } else if !in_sets.is_empty() {
                items.extend(joins.iter().cloned().map(Item::One));
            }
            own.push((in_sets, in_columns));
        }
        for (i, (_, in_columns)) in own.iter().enumerate() {
            let before: Vec<usize> = own[..i].iter().flat_map(|(s, _)| s).copied().collect();
            let after: Vec<usize> = own[i + 1..].iter().flat_map(|(s, _)| s).copied().collect();
            for &c in in_columns {
                let via = columns[c].via;
                columns[c].right_of.extend(before.iter().map(|&s| (s, via)));
                columns[c].left_of.extend(after.iter().map(|&s| (s, via)));
            }
        }
    }
    for c in columns.iter_mut().filter(|c| c.list.is_none()) {
        for (s, &band) in bands.iter().enumerate() {
            match order.side(c.column, band) {
                Some(Half::Left) => c.left_of.insert(s, c.via),
                Some(Half::Right) => c.right_of.insert(s, c.via),
                None => None,
            };
        }
    }
    columns.sort_by_key(|c| (c.place.is_none(), c.place));
    let crossed = close(&mut columns, &sets, order);
    let parting: BTreeSet<Id> = (0..columns.len())
        .filter(|&k| parts(k, &columns, &sets, order))
        .map(|k| columns[k].via)
        .collect();
    let (parting, among): (Vec<Column<J>>, Vec<Column<J>>) =
        (columns.into_iter()).partition(|c| parting.contains(&c.via));
    // How many of the columns that part the run stand left of each set, and of
    // each item.
    let gap = |s: usize| {
        (parting.iter())
            .filter(|c| c.left_of.contains_key(&s))
            .count()
    };
    let mut gaps: Vec<Vec<Item<J>>> = (0..=parting.len()).map(|_| Vec::new()).collect();
    for (i, item) in items.into_iter().enumerate() {
        let at = sets.iter().position(|s| s.item == i).map_or(0, gap);
        gaps[at].push(item);
    }
    let mut sides = BTreeMap::new();
    let follows = |k: usize| {
        (among[..k].iter())
            .filter(|b| order.before(b.column, among[k].column))
            .map(|b| b.via)
            .collect()
    };
    let follows: Vec<Vec<Id>> = (0..among.len()).map(follows).collect();
    for (c, follows) in among.into_iter().zip(follows) {
        let ranges = |of: &BTreeMap<usize, Id>| {
            (of.keys().map(|&s| &sets[s]))
                .filter(|set| c.group != Some(set.item))
                .map(|set| set.range)
                .collect()
        };
        let found = Sides {
            right_of: ranges(&c.right_of),
            left_of: ranges(&c.left_of),
            follows,
        };
        sides.insert(c.via, found);
        if c.group.is_none() {
            let at = parting.iter().filter(|p| p.place < c.place).count();
            gaps[at].push(Item::Open(c.join));
        }
    }
    let mut joins: Vec<Item<J>> = first.into_iter().map(Item::One).collect();
    let mut parting = parting.into_iter();
    for gap in gaps {
        joins.extend(gap);
        joins.extend(parting.next().map(|c| Item::One(c.join)));
    }
    // A rail that the text writes at neither end of a strap stands at neither,
    // which the checks refuse (`Strap::landing_end`).
    let at = joins.len().min(1);
    joins.splice(at..at, middle.into_iter().map(Item::One));
    joins.extend(last.into_iter().map(Item::One));
    let crossed = (crossed.into_iter())
        .map(|found| {
            let range = sets[found.set].range;
            (found, range)
        })
        .collect();
    Run {
        joins,
        sides,
        crossed,
    }
}

/// Gives each of `columns`, a run's in the order of `columns`, the sides that
/// the others on the run give it: one left of a column that stands left of a set
/// stands left of the set. Returns each two that can't stand so: where one gets
/// both sides of a set, or stands in an `among` of which it gets one side of
/// every set, the two columns that give them. Two of one list of the text are
/// the checks' to refuse, as it writes them against `columns`.
fn close<J>(columns: &mut [Column<J>], sets: &[Set], order: &Order) -> Vec<Crossed> {
    for k in 0..columns.len() {
        let (before, rest) = columns.split_at_mut(k);
        let c = &mut rest[0];
        for b in before.iter().filter(|b| order.before(b.column, c.column)) {
            for (&s, &by) in &b.right_of {
                c.right_of.entry(s).or_insert(by);
            }
        }
    }
    for k in (0..columns.len()).rev() {
        let (rest, after) = columns.split_at_mut(k + 1);
        let c = &mut rest[k];
        for b in after.iter().filter(|b| order.before(c.column, b.column)) {
            for (&s, &by) in &b.left_of {
                c.left_of.entry(s).or_insert(by);
            }
        }
    }
    let list = |via: Id| columns.iter().find(|c| c.via == via).and_then(|c| c.list);
    let mut found: Vec<Crossed> = Vec::new();
    for c in columns.iter() {
        let own = (0..sets.len()).filter(|&s| c.group == Some(sets[s].item));
        let own: Vec<usize> = own.collect();
        let among = |of: &BTreeMap<usize, Id>| {
            let all = !own.is_empty() && own.iter().all(|s| of.contains_key(s));
            all.then(|| (own[0], of[&own[0]]))
        };
        let both = (c.right_of.iter())
            .find_map(|(&s, &first)| Some((s, first, *c.left_of.get(&s)?, None)));
        let crossed = both
            .or_else(|| among(&c.right_of).map(|(s, first)| (s, first, c.via, Some(c.via))))
            .or_else(|| among(&c.left_of).map(|(s, second)| (s, c.via, second, Some(c.via))));
        if let Some((set, first, second, among)) = crossed
            && (list(first).is_none() || list(first) != list(second))
            && !(found.iter()).any(|f| (f.first, f.second) == (first, second))
        {
            found.push(Crossed {
                first,
                second,
                among,
                set,
            });
        }
    }
    for c in columns {
        c.left_of.retain(|s, _| !c.right_of.contains_key(s));
    }
    found
}

/// Whether column `k` of a run's `columns` parts it: it is in no `among`, stands
/// right or left of every one of its `sets`, and of all those of each item alike,
/// and in the order of `columns` against every other.
fn parts<J>(k: usize, columns: &[Column<J>], sets: &[Set], order: &Order) -> bool {
    let c = &columns[k];
    c.group.is_none()
        && (0..sets.len()).all(|s| c.right_of.contains_key(&s) || c.left_of.contains_key(&s))
        && sets.iter().enumerate().all(|(s, set)| {
            let first = sets.iter().position(|t| t.item == set.item);
            first.is_some_and(|t| c.right_of.contains_key(&t) == c.right_of.contains_key(&s))
        })
        && columns[..k]
            .iter()
            .all(|b| order.before(b.column, c.column))
        && columns[k + 1..]
            .iter()
            .all(|b| order.before(c.column, b.column))
}

/// The joins that `items`, a run's before it is arranged, list plainly.
fn plain<J>(items: &mut Vec<Item<J>>) -> Vec<J> {
    std::mem::take(items)
        .into_iter()
        .flat_map(|item| match item {
            Item::One(join) | Item::Open(join) => vec![join],
            Item::Group(joins) => joins,
        })
        .collect()
}

/// Puts the joins of each wire and strap of `variant`, which lists those of its
/// text that it writes plainly, as they are held, and returns why those that
/// can't be aren't.
pub(crate) fn arrange(variant: &mut Variant) -> Vec<Diagnostic> {
    let order = Order::of(variant);
    let vias: BTreeMap<Id, (Id, Span)> = (variant.things.iter().enumerate())
        .filter_map(|(i, thing)| match &thing.def {
            Def::Via(via) => Some((Id(i as u32), (via.column, thing.range))),
            _ => None,
        })
        .collect();
    // Each run's words, the band and the net of a set by its join's range, and
    // its crossed columns.
    let mut refused: Vec<Refused> = Vec::new();
    for i in 0..variant.things.len() {
        let words = variant.name(Id(i as u32));
        match &mut variant.things[i].def {
            Def::Wire(wire) => {
                let run = held(&order, &vias, plain(&mut wire.joins), &wire.stated);
                (wire.joins, wire.sides) = (run.joins, run.sides);
                refused.extend(crossed(&words, &wire.joins, run.crossed));
            }
            Def::Frame(frame) => {
                for strap in &mut frame.straps {
                    refused.extend(arrange_strap(strap, &order, &vias));
                }
            }
            _ => {}
        }
    }
    for strap in &mut variant.straps {
        refused.extend(arrange_strap(strap, &order, &vias));
    }
    refused.iter().map(|r| r.said(variant)).collect()
}

/// [`arrange`], of one strap.
fn arrange_strap(
    strap: &mut Strap,
    order: &Order,
    vias: &BTreeMap<Id, (Id, Span)>,
) -> Vec<Refused> {
    let run = held(order, vias, plain(&mut strap.joins), &strap.stated);
    (strap.joins, strap.sides) = (run.joins, run.sides);
    let words = format!("the strap of {:?}", strap.net);
    crossed(&words, &strap.joins, run.crossed)
}

/// Two crossed columns of a run ([`Crossed`]), with what a diagnostic says of
/// them.
struct Refused {
    run: String,
    found: Crossed,
    /// The band of the set between them.
    band: Id,
}

/// What `crossed` says of the run of `words`, whose joins are `joins`.
fn crossed<J: Held>(words: &str, joins: &[Item<J>], crossed: Vec<(Crossed, Span)>) -> Vec<Refused> {
    let band = |range: Span| {
        joins
            .iter()
            .flat_map(Item::joins)
            .find_map(|join| match join.what() {
                What::Set(band, own) if own == range => Some(band),
                _ => None,
            })
    };
    (crossed.into_iter())
        .filter_map(|(found, range)| {
            Some(Refused {
                run: words.to_string(),
                band: band(range)?,
                found,
            })
        })
        .collect()
}

impl Refused {
    /// The diagnostic, at the later of the two columns' joins.
    fn said(&self, variant: &Variant) -> Diagnostic {
        let Crossed {
            first,
            second,
            among,
            ..
        } = self.found;
        let name = |via: Id| variant.name(variant.via(via).column);
        let stands = |via: Id, side: &'static str| {
            if among == Some(via) { "among" } else { side }
        };
        let [at, other] = [first, second].map(|via| variant.thing(via).range);
        let later = if at.start > other.start { at } else { other };
        Diagnostic::new(
            later,
            format!(
                "on {}, {} stands {} contacts or gate straps of {} and {} {} them, but `columns` \
                 writes {} before {}: state the two columns' places in one `in_order`, in that \
                 order, or write them in `columns` the other way round",
                self.run,
                name(first),
                stands(first, "right of"),
                variant.name(self.band),
                name(second),
                stands(second, "left of"),
                name(first),
                name(second),
            ),
        )
    }
}
