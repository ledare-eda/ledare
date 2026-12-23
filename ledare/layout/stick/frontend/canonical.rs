// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The one order in which a wire's and a strap's joins are kept where the text's
//! order says nothing: a plain list's, and an `among`'s (stick_format.md,
//! "Where the joins stand"). The reader puts them in it, so that nothing that
//! reads a [`Document`] sees the order in which they were written, and the
//! printer writes it: contacts and gate straps, those of the list's own frame
//! first, the upper row's first and a row's `contacts` before its `gate`, else
//! as written, as where a row is another in some variants; each group; the
//! columns in the order of `columns`; and the free ends, the left one first. A
//! strap's rail stays first or last, which says at which of its ends the strap
//! lands. An `in_order`'s items stay as written, as their order is what it
//! says.

use std::collections::BTreeMap;

use crate::document::{
    ColumnsEntry, ContactsOf, Document, Group, InOrderItem, Item, Join, Layout, Of, RowsEntry,
    Side, Strap, StrapJoin,
};

/// Where a scope's labels are written.
#[derive(Default)]
struct Places {
    /// Each column's places in `columns`, by frame, several where columns of
    /// several frames bear the label, each in variants of its own.
    columns: BTreeMap<String, Vec<(usize, usize)>>,
    /// Each row's frame and its place in `rows`; `None` where several rows bear
    /// the label, each in variants of its own, and so stand at several places.
    rows: BTreeMap<String, Option<(usize, usize)>>,
}

/// What a join is to the order.
enum What<'j> {
    /// Contacts, or a row's gate straps (`true`), and the row's name.
    Set(&'j str, bool),
    /// A thing named, a column or a strap's rail.
    Named(&'j str),
    /// A wire's free end.
    Free(Side),
}

fn of_join(join: &Join) -> What<'_> {
    match join {
        Join::Column(c) => What::Named(&c.name),
        Join::Via(via) => What::Named(&via.thing.column.name),
        Join::Contacts(contacts) => What::Set(contacts_of(&contacts.of), false),
        Join::Gate(gate) => What::Set(gate_of(&gate.of), true),
        Join::End(side, _) => What::Free(*side),
    }
}

fn of_strap_join(join: &StrapJoin) -> What<'_> {
    match join {
        StrapJoin::Name(name) => What::Named(&name.name),
        StrapJoin::Via(via) => What::Named(&via.thing.column.name),
        StrapJoin::Contacts(contacts) => What::Set(contacts_of(&contacts.of), false),
        StrapJoin::Gate(gate) => What::Set(gate_of(&gate.of), true),
    }
}

/// The name of the row whose contacts `of` are.
fn contacts_of(of: &ContactsOf) -> &str {
    match of {
        ContactsOf::Whole(row) => &row.name,
        ContactsOf::Half(half) => &half.row.name,
    }
}

/// The name of the row whose gate straps `of` are.
fn gate_of(of: &Of) -> &str {
    match of {
        Of::Row(row) => &row.name,
        Of::Half(half) => &half.row.name,
    }
}

/// Puts the joins of every wire and strap of `document` in their order.
pub(crate) fn order_joins(document: &mut Document) {
    layout(&mut document.layout);
    for subcell in &mut document.subcells {
        layout(&mut subcell.layout);
    }
}

fn layout(layout: &mut Layout) {
    let mut places = Places::default();
    for (f, frame) in layout.frames.iter().enumerate() {
        for (at, entry) in frame.thing.columns.iter().enumerate() {
            if let ColumnsEntry::Column(column) = entry
                && let Some(label) = &column.label
            {
                let found = places.columns.entry(label.value.clone()).or_default();
                found.push((f, at));
            }
        }
        for (at, entry) in frame.thing.rows.iter().enumerate() {
            let label = match entry {
                RowsEntry::Row(row) => &row.label,
                RowsEntry::Resistors(row) => &row.label,
                RowsEntry::Capacitors(row) => &row.label,
                RowsEntry::CapacitorUnits(row) => &row.label,
                RowsEntry::Diodes(row) => &row.label,
                RowsEntry::Cells(row) => &row.label,
                RowsEntry::Rail(_) | RowsEntry::Track(_) => &None,
            };
            if let Some(label) = label {
                (places.rows.entry(label.value.clone()))
                    .and_modify(|place| *place = None)
                    .or_insert(Some((f, at)));
            }
        }
    }
    for (f, frame) in layout.frames.iter_mut().enumerate() {
        for entry in &mut frame.thing.rows {
            let tracks: Vec<_> = match entry {
                RowsEntry::Track(track) => vec![track],
                RowsEntry::Row(r) => r.thing.above.iter_mut().chain(&mut r.thing.below).collect(),
                RowsEntry::Cells(c) => c.thing.above.iter_mut().chain(&mut c.thing.below).collect(),
                _ => Vec::new(),
            };
            for wire in tracks.into_iter().flat_map(|t| &mut t.thing.wires) {
                list(&mut wire.thing.joins, Some(f), &places, of_join);
            }
        }
        straps(&mut frame.thing.straps, Some(f), &places);
    }
    straps(&mut layout.straps, None, &places);
}

fn straps(straps: &mut [Strap], frame: Option<usize>, places: &Places) {
    for strap in straps {
        list(&mut strap.joins, frame, places, of_strap_join);
    }
}

impl Places {
    /// The place of a column that a list of frame `frame`'s names: the first
    /// that its own frame writes, else the first written.
    fn column(&self, frame: Option<usize>, name: &str) -> Option<(usize, usize)> {
        let found = self.columns.get(name)?;
        let own = found.iter().find(|&&(f, _)| Some(f) == frame);
        own.or(found.first()).copied()
    }

    /// The place of a row's contacts, or its gate straps, among those of a list
    /// of frame `frame`'s, whose rows each have one place (`known`), else as
    /// written.
    fn set(
        &self,
        known: bool,
        frame: Option<usize>,
        row: &str,
        gate: bool,
    ) -> (bool, usize, usize, bool) {
        match self.rows.get(row).copied().flatten().filter(|_| known) {
            Some((f, at)) => (Some(f) != frame, f, at, gate),
            None => Default::default(),
        }
    }

    /// Whether each row whose contacts or gate straps `joins` take has one place.
    fn known<'j>(&self, joins: impl Iterator<Item = What<'j>>) -> bool {
        { joins }.all(|join| match join {
            What::Set(row, _) => matches!(self.rows.get(row), Some(Some(_))),
            What::Named(_) | What::Free(_) => true,
        })
    }
}

/// Puts the items of a plain list of frame `frame`'s, a wire's or a strap's, in
/// their order, and the joins of each `among` in it, wherever it stands.
fn list<J>(
    items: &mut Vec<Item<J>>,
    frame: Option<usize>,
    places: &Places,
    what: impl Fn(&J) -> What<'_>,
) {
    for item in items.iter_mut() {
        match item {
            Item::One(_) => {}
            Item::Among(group) => among(group, frame, places, &what),
            Item::InOrder(list) => {
                for item in &mut list.items {
                    if let InOrderItem::Among(group) = item {
                        among(group, frame, places, &what);
                    }
                }
            }
        }
    }
    // A named thing that is no column is a strap's rail, or nothing's name,
    // which stays at its end of the list; one between other joins is refused
    // (`checks/drawable.rs`), so that list stays as written.
    let last = items.len().saturating_sub(1);
    let between = (items.iter().enumerate()).any(|(at, item)| match item {
        Item::One(join) if at > 0 && at < last => {
            matches!(what(join), What::Named(name) if !places.columns.contains_key(name))
        }
        _ => false,
    });
    if between {
        return;
    }
    let known = places.known(items.iter().filter_map(|item| match item {
        Item::One(join) => Some(what(join)),
        Item::Among(_) | Item::InOrder(_) => None,
    }));
    let none = Default::default();
    let start = Default::default();
    let key = |at: usize, item: &Item<J>| match item {
        Item::One(join) => match what(join) {
            What::Set(row, gate) => (1, start, places.set(known, frame, row, gate)),
            What::Named(name) => match places.column(frame, name) {
                Some(place) => (3, place, none),
                None if at == 0 => (0, start, none),
                None => (6, start, none),
            },
            What::Free(Side::Left) => (4, start, none),
            What::Free(Side::Right) => (5, start, none),
        },
        Item::Among(_) | Item::InOrder(_) => (2, start, none),
    };
    let mut keyed: Vec<_> = (items.drain(..).enumerate())
        .map(|(at, item)| (key(at, &item), item))
        .collect();
    keyed.sort_by_key(|(key, _)| *key);
    items.extend(keyed.into_iter().map(|(_, item)| item));
}

/// Puts the joins of `group` in their order: its contacts and gate straps, then
/// its columns.
fn among<J>(
    group: &mut Group<J>,
    frame: Option<usize>,
    places: &Places,
    what: impl Fn(&J) -> What<'_>,
) {
    let known = places.known(group.joins.iter().map(&what));
    let none = Default::default();
    let start = Default::default();
    group.joins.sort_by_key(|join| match what(join) {
        What::Set(row, gate) => (0, start, places.set(known, frame, row, gate)),
        What::Named(name) => {
            let place = places.column(frame, name);
            (1, place.unwrap_or((usize::MAX, 0)), none)
        }
        What::Free(_) => (2, start, none),
    });
}
