// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The joins of a scope's layout that make vias, each a slot that a pin's
//! `cuts` is written on: a wire's, a rail's or a strap's, in one fixed
//! order, so that the joins of a scope and of its derived source, which
//! prints it alone (stick_format.md, "Subcells"), stand at the same places
//! of the order, as reading a printed document gives it back but for its
//! text ranges.

use stick_frontend::{
    Item, Join, Labelled, Layout, Rail, RailJoin, RowsEntry, Span, Strap, StrapJoin, Track, Via,
    types,
};

/// A pin's or a join's own `cuts`.
pub type Cuts = stick_frontend::Formula<Option<types::Cuts>>;

/// A join of a wire, a rail or a strap.
pub enum Slot<'a> {
    /// A wire's.
    Wire(&'a mut Join),
    /// A rail's.
    Rail(&'a mut RailJoin),
    /// A strap's.
    Strap(&'a mut StrapJoin),
}

impl Slot<'_> {
    /// Where the text writes it: a bare column's name, or the whole join,
    /// its label included.
    pub fn range(&self) -> Span {
        match self {
            Slot::Wire(join) => match join {
                Join::Column(column) => column.range,
                Join::Via(via) => via.range,
                Join::Contacts(contacts) => contacts.range,
                Join::Gate(gate) => gate.range,
                Join::End(range) => *range,
            },
            Slot::Rail(join) => match join {
                RailJoin::Column(column) => column.range,
                RailJoin::Via(via) => via.range,
                RailJoin::Contacts(contacts) => contacts.range,
                RailJoin::Gate(gate) => gate.range,
            },
            Slot::Strap(join) => match join {
                StrapJoin::Name(name) => name.range,
                StrapJoin::Via(via) => via.range,
                StrapJoin::Contacts(contacts) => contacts.range,
                StrapJoin::Gate(gate) => gate.range,
            },
        }
    }

    /// Whether a run pins it, or takes a pin of its form out of it: a join
    /// that makes vias, but a part of a set (`inner`, `outer`), whose own
    /// `cuts` states its part's vias alone, which the choices report gives no
    /// text for, so that a run never writes one there and a `cuts` there under
    /// the switch is the designer's; and no end, which makes no via.
    pub fn pinnable(&self) -> bool {
        match self {
            Slot::Wire(join) => match join {
                Join::Contacts(contacts) => contacts.parts.is_empty(),
                Join::Gate(gate) => gate.parts.is_empty(),
                Join::End(_) => false,
                Join::Column(_) | Join::Via(_) => true,
            },
            Slot::Rail(join) => match join {
                RailJoin::Contacts(contacts) => contacts.parts.is_empty(),
                RailJoin::Gate(gate) => gate.parts.is_empty(),
                RailJoin::Column(_) | RailJoin::Via(_) => true,
            },
            Slot::Strap(join) => match join {
                StrapJoin::Contacts(contacts) => contacts.parts.is_empty(),
                StrapJoin::Gate(gate) => gate.parts.is_empty(),
                StrapJoin::Name(_) | StrapJoin::Via(_) => true,
            },
        }
    }

    /// Its own `cuts`, where it writes one.
    pub fn cuts(&self) -> Option<&Cuts> {
        match self {
            Slot::Wire(join) => match join {
                Join::Via(via) => via.thing.cuts.as_ref(),
                Join::Contacts(contacts) => contacts.cuts.as_ref(),
                Join::Gate(gate) => gate.cuts.as_ref(),
                Join::Column(_) | Join::End(_) => None,
            },
            Slot::Rail(join) => match join {
                RailJoin::Via(via) => via.thing.cuts.as_ref(),
                RailJoin::Contacts(contacts) => contacts.cuts.as_ref(),
                RailJoin::Gate(gate) => gate.cuts.as_ref(),
                RailJoin::Column(_) => None,
            },
            Slot::Strap(join) => match join {
                StrapJoin::Via(via) => via.thing.cuts.as_ref(),
                StrapJoin::Contacts(contacts) => contacts.cuts.as_ref(),
                StrapJoin::Gate(gate) => gate.cuts.as_ref(),
                StrapJoin::Name(_) => None,
            },
        }
    }

    /// Writes `cuts` as its own, or none: a bare column, or a strap's
    /// landing on a rail, becomes `via(<label>, cuts = ...)`, and a `via`
    /// without a label or a `cuts` becomes its bare name again, as the
    /// reader reads one and the formatter writes it (stick_format.md,
    /// "Formatting"). An end takes none.
    pub fn set_cuts(&mut self, cuts: Option<Cuts>) {
        match self {
            Slot::Wire(join) => match join {
                Join::Column(column) => {
                    if cuts.is_some() {
                        **join = Join::Via(via(column.clone(), column.range, cuts));
                    }
                }
                Join::Via(found) => {
                    found.thing.cuts = cuts;
                    if found.label.is_none() && found.thing.cuts.is_none() {
                        **join = Join::Column(found.thing.column.clone());
                    }
                }
                Join::Contacts(contacts) => contacts.cuts = cuts,
                Join::Gate(gate) => gate.cuts = cuts,
                Join::End(_) => {}
            },
            Slot::Rail(join) => match join {
                RailJoin::Column(column) => {
                    if cuts.is_some() {
                        **join = RailJoin::Via(via(column.clone(), column.range, cuts));
                    }
                }
                RailJoin::Via(found) => {
                    found.thing.cuts = cuts;
                    if found.label.is_none() && found.thing.cuts.is_none() {
                        **join = RailJoin::Column(found.thing.column.clone());
                    }
                }
                RailJoin::Contacts(contacts) => contacts.cuts = cuts,
                RailJoin::Gate(gate) => gate.cuts = cuts,
            },
            Slot::Strap(join) => match join {
                StrapJoin::Name(name) => {
                    if cuts.is_some() {
                        **join = StrapJoin::Via(via(name.clone(), name.range, cuts));
                    }
                }
                StrapJoin::Via(found) => {
                    found.thing.cuts = cuts;
                    if found.label.is_none() && found.thing.cuts.is_none() {
                        **join = StrapJoin::Name(found.thing.column.clone());
                    }
                }
                StrapJoin::Contacts(contacts) => contacts.cuts = cuts,
                StrapJoin::Gate(gate) => gate.cuts = cuts,
            },
        }
    }
}

/// `via(column, cuts = ...)` without a label, where the text wrote the bare
/// column at `range`.
fn via<K>(column: stick_frontend::Ref<K>, range: Span, cuts: Option<Cuts>) -> Labelled<Via<K>> {
    Labelled {
        label: None,
        thing: Via {
            column,
            cuts,
            range,
        },
        range,
    }
}

/// Each join of `layout`'s wires, rails and straps, in a fixed order: each
/// frame's rows in their order, a row's or a row of cells' tracks above it
/// and then below it, a passive row's body, each track's wires and each
/// wire's joins in their written order, then the frame's straps; then the
/// layout's straps.
pub fn slots(layout: &mut Layout) -> Vec<Slot<'_>> {
    let mut found = Vec::new();
    for frame in &mut layout.frames {
        let frame = &mut frame.thing;
        for entry in &mut frame.rows {
            match entry {
                RowsEntry::Row(row) => {
                    let row = &mut row.thing;
                    tracks(&mut row.above, &mut found);
                    tracks(&mut row.below, &mut found);
                }
                RowsEntry::Cells(cells) => {
                    let cells = &mut cells.thing;
                    tracks(&mut cells.above, &mut found);
                    tracks(&mut cells.below, &mut found);
                }
                RowsEntry::Resistors(resistors) => {
                    rail(&mut resistors.thing.body.thing, &mut found);
                }
                RowsEntry::Diodes(diodes) => rail(&mut diodes.thing.body.thing, &mut found),
                RowsEntry::Capacitors(_) | RowsEntry::CapacitorUnits(_) => {}
                RowsEntry::Rail(found_rail) => rail(&mut found_rail.thing, &mut found),
                RowsEntry::Track(track) => self::track(&mut track.thing, &mut found),
            }
        }
        straps(&mut frame.straps, &mut found);
    }
    straps(&mut layout.straps, &mut found);
    found
}

fn tracks<'a>(list: &'a mut [Labelled<Track>], found: &mut Vec<Slot<'a>>) {
    for track in list {
        self::track(&mut track.thing, found);
    }
}

fn track<'a>(track: &'a mut Track, found: &mut Vec<Slot<'a>>) {
    for wire in &mut track.wires {
        for item in &mut wire.thing.joins {
            match item {
                Item::One(join) => found.push(Slot::Wire(join)),
                Item::Group(group) => found.extend(group.joins.iter_mut().map(Slot::Wire)),
            }
        }
    }
}

fn rail<'a>(rail: &'a mut Rail, found: &mut Vec<Slot<'a>>) {
    found.extend(rail.joins.iter_mut().map(Slot::Rail));
}

fn straps<'a>(list: &'a mut [Strap], found: &mut Vec<Slot<'a>>) {
    for strap in list {
        for item in &mut strap.joins {
            match item {
                Item::One(join) => found.push(Slot::Strap(join)),
                Item::Group(group) => found.extend(group.joins.iter_mut().map(Slot::Strap)),
            }
        }
    }
}
