// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the checks read of a variant's written order ([`Index`]): each
//! frame's lines, columns and row ends, what joins each column, the layers
//! that each net has metal on, and the pairs that the order binds.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};

use crate::document::Span;
use crate::facts::Facts;
use crate::order::{self, Bounds, Extent, Kind, Order, Place};
use crate::variant::*;

use super::all_straps;
use super::vertical_order::VerticalOrder;

#[cfg(test)]
#[path = "index_tests.rs"]
mod tests;

/// A place left to right: a frame's index, then an index in its `columns`.
pub(crate) type X = (usize, usize);

/// What the checks read of the variant's written order.
pub(crate) struct Index<'v> {
    pub variant: &'v Variant,
    /// Each frame's lines, top to bottom: its bands and tracks, a row's own
    /// tracks around it.
    pub lines: Vec<Vec<Id>>,
    /// Each line's frame and its place in that frame's lines.
    pub line: BTreeMap<Id, (usize, usize)>,
    /// Each frame's bands, top to bottom.
    pub bands: Vec<Vec<Id>>,
    /// Each column's place.
    pub column: BTreeMap<Id, X>,
    /// Each band's ends: the places of its `left_end` and its `right_end`.
    pub ends: BTreeMap<Id, (X, X)>,
    /// What joins each column: the line where, the via, and the layer of
    /// what it joins there (a wire's, m1 for a rail, a strap's).
    pub landings: BTreeMap<Id, Vec<(Id, Id, String)>>,
    /// Column vias in an `among` with contacts of a `Def::Cells` row on the
    /// column's own layer: in expansion such a landing can become a flush
    /// cell-pin node (with no orderable metal of its own) or continue an
    /// upright rail pin (splitting the column into separate runs).
    pub flush_cell_vias: BTreeSet<Id>,
    /// Column vias in an `among` with contacts of a `Def::Cells` row on any layer:
    /// in expansion such a landing stands at the placed pin's y-range within
    /// the row of cells (flush `Pin`, `Via.at(Pin)`, or `Via.on` between pins).
    pub cells_pin_vias: BTreeSet<Id>,
    /// Column vias in an `among` with contacts or gate straps, on one of which
    /// the column may stand: its via there starts at the contact's metal, not
    /// at the wire's or the strap's. Whether that is a transistor row's, the
    /// lowest metal; a passive row's or a cell's pin's, the front end doesn't
    /// know.
    pub on_contacts: BTreeMap<Id, bool>,
    /// Each column's height in its frame's lines, top and bottom, an edge
    /// that it reaches past every line; the full frame span `(-1, len)` for
    /// one whose landings are all in other frames, whose heights the text
    /// doesn't relate to this frame's lines; `None` for one with no landings
    /// and no `to` edges.
    pub span: BTreeMap<Id, (isize, isize)>,
    /// The layers that each net has metal on, as written: its wires',
    /// columns' and straps', m1 for its rails, at each of its columns'
    /// landings every layer from the one that it lands on to its own, and
    /// at a row's or a passive row's contacts every layer from m1 to the
    /// wire's or the strap's. Of a landing on a row of cells' pins, only
    /// the wire's or the strap's own layer: the pins are the children's,
    /// on layers that the front end doesn't know, so the via stack from a
    /// pin is in [`Index::maybe`] and not here.
    pub layers: BTreeMap<String, BTreeSet<String>>,
    /// The layers that each net may have metal on: its `layers`, and of
    /// each landing on a row of cells' pins every layer from m1 to the
    /// wire's or the strap's, as the via from a pin, on a layer that the
    /// front end doesn't know, rises to the route and never falls to it
    /// (the expansion refuses a pin above its route's layer: `pinned`). A verdict
    /// that these and `layers` settle alike is the front end's; one that
    /// they don't, a pin's layer decides.
    pub maybe: BTreeMap<String, BTreeSet<String>>,
    /// The PDK's metals, bottom up.
    pub metals: Vec<String>,
    /// The pairs that the written order binds of a column and a band whose
    /// height it reaches, but one that it is unordered against, and where
    /// `columns` puts it: [`Bound::End`]'s, which [`bound`] gives the
    /// `Variant`.
    pub end_pairs: Vec<(Id, Id, Against)>,
    /// The pairs of columns that the written order binds, frame by frame
    /// in the order of `columns`: two columns of one frame whose metal on
    /// one layer overlaps in height, the first written left of the second,
    /// and those layers, [`Bound::Columns`]'s.
    pub column_pairs: Vec<(Id, Id, Vec<String>)>,
    /// The order of the variant's places, from its bound relations
    /// ([`order`]).
    pub order: Order,
    /// Columns with at least one landing in a frame other than their declaring
    /// frame (either foreign-only or mixed own-and-foreign).
    pub(super) has_foreign: BTreeSet<Id>,
    /// Foreign-only columns (no landings in their declaring frame and at least
    /// one landing in another frame): `Some(lf)` if every landing lies in one
    /// single foreign frame `lf`, or `None` if landings span two or more
    /// foreign frames. Absent when the column has an own-frame landing or no
    /// landings at all.
    pub(super) foreign_only: BTreeMap<Id, Option<usize>>,
    /// The authored vertical partial order across frames (`top_to_bottom`, run
    /// membership, frame lines, and cell edges), built lazily on the first
    /// cross-frame height query so single-frame diagrams pay nothing for it.
    pub(super) vertical: OnceCell<VerticalOrder>,
    /// Groups of rails in different frames held at one height by `align_axes`
    /// or inter-frame rail straps (`Variant::aligned_rail_groups`).
    pub aligned_groups: Vec<AlignedRails>,
    /// Map from each aligned rail `Id` to its index in `aligned_groups`.
    pub aligned_rails: BTreeMap<Id, usize>,
}

/// What a join of a wire or a strap is to where it runs ([`Index::extent_of`]).
pub(super) enum Listed {
    /// A column, by its via.
    Column(Id),
    /// Contacts or gate straps of a band, by their join's range.
    Set(Id, Span),
    /// Something at a place: the end of a rail that a strap lands on.
    At(Place),
    /// A rail that a strap lands on at no end, which the checks refuse.
    Within(Place, Place),
    /// Something whose place the order doesn't read: a free end.
    Nowhere,
}

impl<'v> Index<'v> {
    pub(crate) fn new(variant: &'v Variant, facts: &Facts) -> Index<'v> {
        let aligned_groups = variant.aligned_rail_groups();
        let mut aligned_rails = BTreeMap::new();
        for (gi, g) in aligned_groups.iter().enumerate() {
            for &r in &g.rails {
                aligned_rails.insert(r, gi);
            }
        }
        let mut index = Index {
            variant,
            lines: Vec::new(),
            line: BTreeMap::new(),
            bands: Vec::new(),
            column: BTreeMap::new(),
            ends: BTreeMap::new(),
            landings: BTreeMap::new(),
            flush_cell_vias: BTreeSet::new(),
            cells_pin_vias: BTreeSet::new(),
            on_contacts: BTreeMap::new(),
            span: BTreeMap::new(),
            layers: BTreeMap::new(),
            maybe: BTreeMap::new(),
            metals: facts.pdk.metals.clone(),
            end_pairs: Vec::new(),
            column_pairs: Vec::new(),
            order: Order::new(&BTreeMap::new(), &[], &[], BTreeSet::new()),
            has_foreign: BTreeSet::new(),
            foreign_only: BTreeMap::new(),
            vertical: OnceCell::new(),
            aligned_groups,
            aligned_rails,
        };
        for (f, &frame) in variant.frames.iter().enumerate() {
            let frame = variant.frame(frame);
            let mut lines = Vec::new();
            let mut bands = Vec::new();
            for &id in &frame.rows {
                match &variant.thing(id).def {
                    Def::Row(Row { above, below, .. }) | Def::Cells(Cells { above, below, .. }) => {
                        lines.extend(above);
                        lines.push(id);
                        lines.extend(below);
                        bands.push(id);
                    }
                    Def::Track(_) => lines.push(id),
                    _ => {
                        lines.push(id);
                        bands.push(id);
                    }
                }
            }
            for (at, &id) in lines.iter().enumerate() {
                index.line.insert(id, (f, at));
            }
            index.lines.push(lines);
            index.bands.push(bands);
            let mut lefts = BTreeMap::new();
            for (at, entry) in frame.columns.iter().enumerate() {
                match entry {
                    ColumnsEntry::Column(id) => {
                        index.column.insert(*id, (f, at));
                    }
                    ColumnsEntry::LeftEnd(bands) => {
                        for band in bands {
                            lefts.insert(*band, (f, at));
                        }
                    }
                    ColumnsEntry::RightEnd(bands) => {
                        for band in bands {
                            if let Some(&left) = lefts.get(band) {
                                index.ends.insert(*band, (left, (f, at)));
                            }
                        }
                    }
                }
            }
        }
        // What joins each column, and the layers of each net.
        for (id, thing) in variant.things.iter().enumerate() {
            let id = Id(id as u32);
            match &thing.def {
                Def::Wire(wire) => {
                    index.metal(&wire.net, &wire.layer);
                    for item in &wire.joins {
                        if let Item::Group(joins) = item
                            && joins.iter().any(|j| match j {
                                Join::Contacts(c) => index.cells(c.of),
                                Join::Gate(g) => index.cells(g.of),
                                _ => false,
                            })
                        {
                            for join in joins {
                                if let Join::Via(via) = join
                                    && variant.column(variant.via(*via).column).layer == wire.layer
                                {
                                    index.flush_cell_vias.insert(*via);
                                }
                            }
                        }
                    }
                    for item in &wire.joins {
                        let Item::Group(joins) = item else {
                            continue;
                        };
                        let bands = joins.iter().filter_map(|j| match j {
                            Join::Contacts(c) => Some(c.of.band),
                            Join::Gate(g) => Some(g.of.band),
                            _ => None,
                        });
                        let vias = joins.iter().filter_map(|j| match j {
                            Join::Via(via) => Some(*via),
                            _ => None,
                        });
                        index.stands_on(bands.collect(), &wire.layer, vias);
                    }
                    for join in wire.joins.iter().flat_map(Item::joins) {
                        match join {
                            Join::Via(via) => {
                                index.land(variant.via(*via).column, wire.track, *via, &wire.layer);
                            }
                            // Contacts and gate straps land through every
                            // layer from m1 to the wire's; a cell's pin
                            // through layers that its child knows.
                            Join::Contacts(c) if index.cells(c.of) => {
                                index.pinned(&wire.net, &wire.layer);
                            }
                            Join::Contacts(_) | Join::Gate(_) => {
                                for layer in index.between("m1", &wire.layer) {
                                    index.metal(&wire.net, &layer);
                                }
                            }
                            Join::End(..) => {}
                        }
                    }
                }
                Def::Rail(rail) => {
                    index.metal(&rail.net, "m1");
                    for join in &rail.joins {
                        if let RailJoin::Via(via) = join {
                            index.land(variant.via(*via).column, id, *via, "m1");
                        }
                    }
                }
                Def::Column(column) => index.metal(&column.net, &column.layer),
                _ => {}
            }
        }
        for strap in all_straps(variant) {
            index.metal(&strap.net, &strap.layer);
            for item in &strap.joins {
                if let Item::Group(joins) = item
                    && joins.iter().any(|j| match j {
                        StrapJoin::Contacts(c) => index.cells(c.of),
                        StrapJoin::Gate(g) => index.cells(g.of),
                        _ => false,
                    })
                {
                    for join in joins {
                        if let StrapJoin::Via(via) = join {
                            index.cells_pin_vias.insert(*via);
                            if variant.column(variant.via(*via).column).layer == strap.layer {
                                index.flush_cell_vias.insert(*via);
                            }
                        }
                    }
                }
            }
            for item in &strap.joins {
                let Item::Group(joins) = item else {
                    continue;
                };
                let bands = joins.iter().filter_map(|j| match j {
                    StrapJoin::Contacts(c) => Some(c.of.band),
                    StrapJoin::Gate(g) => Some(g.of.band),
                    _ => None,
                });
                let vias = joins.iter().filter_map(|j| match j {
                    StrapJoin::Via(via) => Some(*via),
                    _ => None,
                });
                index.stands_on(bands.collect(), &strap.layer, vias);
            }
            let joins = || strap.joins.iter().flat_map(Item::joins);
            if joins().any(|j| matches!(j, StrapJoin::Contacts(c) if index.cells(c.of))) {
                index.pinned(&strap.net, &strap.layer);
            }
            if joins().any(|j| match j {
                StrapJoin::Contacts(c) => !index.cells(c.of),
                StrapJoin::Gate(_) => true,
                _ => false,
            }) {
                for layer in index.between("m1", &strap.layer) {
                    index.metal(&strap.net, &layer);
                }
            }
            if let Some(line) = index.strap_line(strap) {
                for join in strap.joins.iter().flat_map(Item::joins) {
                    if let StrapJoin::Via(via) = join {
                        index.land(variant.via(*via).column, line, *via, &strap.layer);
                    }
                }
            }
        }
        let columns: Vec<Id> = index.column.keys().copied().collect();
        for &id in &columns {
            let (f, _) = index.column[&id];
            let mut foreign: Option<Option<usize>> = None;
            let mut has_own = false;
            for (line, ..) in index.landings.get(&id).into_iter().flatten() {
                let Some(&(lf, _)) = index.line.get(line) else {
                    continue;
                };
                if lf == f {
                    has_own = true;
                    continue;
                }
                foreign = match foreign {
                    None => Some(Some(lf)),
                    Some(Some(prev)) if prev == lf => Some(Some(lf)),
                    _ => Some(None),
                };
            }
            if let Some(kind) = foreign {
                index.has_foreign.insert(id);
                if !has_own {
                    index.foreign_only.insert(id, kind);
                }
            }
        }
        for id in columns {
            let (f, _) = index.column[&id];
            let span = if index.foreign_only_frame(id).is_some() {
                // Landings are all in other frames, whose heights the text
                // doesn't relate to frame `f`'s lines: the column may stand
                // at any height of frame `f`.
                Some((-1, index.lines[f].len() as isize))
            } else {
                index.span_in_frame(id, f)
            };
            if let Some(span) = span {
                index.span.insert(id, span);
            }
        }
        // Each column against each band of its frame whose height it
        // reaches, but one that it is unordered against: frame by frame,
        // in the order of `columns`, each column's bands top to bottom.
        let mut end_pairs = Vec::new();
        let mut released = BTreeSet::new();
        let written: Vec<Id> = variant
            .frames
            .iter()
            .flat_map(|&f| variant.frame(f).columns.iter())
            .filter_map(|entry| match entry {
                ColumnsEntry::Column(id) => Some(*id),
                _ => None,
            })
            .collect();
        for column in written {
            let Some(&at) = index.column.get(&column) else {
                continue;
            };
            let unordered = &variant.column(column).unordered;
            for &band in unordered {
                released.insert((column, band));
            }
            for &band in &index.bands[at.0] {
                if unordered.contains(&band) {
                    continue;
                }
                let Some(&(left, right)) = index.ends.get(&band) else {
                    continue;
                };
                if !index.reaches_line(column, band) {
                    continue;
                }
                let against = if at < left {
                    Against::Left
                } else if at > right {
                    Against::Right
                } else {
                    Against::Within
                };
                end_pairs.push((column, band, against));
            }
        }
        // Each two columns of a frame whose metal overlaps in height.
        let mut column_pairs = Vec::new();
        for &frame in &variant.frames {
            let columns: Vec<Id> = variant
                .frame(frame)
                .columns
                .iter()
                .filter_map(|entry| match entry {
                    ColumnsEntry::Column(id) => Some(*id),
                    _ => None,
                })
                .collect();
            for (i, &left) in columns.iter().enumerate() {
                for &right in &columns[i + 1..] {
                    let layers = index.columns_overlap(left, right, None);
                    if !layers.is_empty() {
                        column_pairs.push((left, right, layers));
                    }
                }
            }
        }
        let ordered: Vec<(Id, Id)> = column_pairs
            .iter()
            .filter(|(l, r, _)| !index.cells_pin_only_overlap(*l, *r))
            .map(|(l, r, _)| (*l, *r))
            .collect();
        index.order = Order::new(&index.ends, &ordered, &end_pairs, released);
        index.column_pairs = column_pairs;
        index.end_pairs = end_pairs;
        index
    }

    /// Whether `of` is a row of cells', or a half of one, whose contacts
    /// are its instances' ports.
    pub(super) fn cells(&self, of: Of) -> bool {
        matches!(self.variant.thing(of.band).def, Def::Cells(_))
    }

    fn metal(&mut self, net: &str, layer: &str) {
        self.layers
            .entry(net.to_string())
            .or_default()
            .insert(layer.to_string());
        self.maybe
            .entry(net.to_string())
            .or_default()
            .insert(layer.to_string());
    }

    /// Records a landing of `net`'s route on `layer` on a row of cells'
    /// pins: the route's layer for certain, and every layer below it to m1
    /// maybe, as the via from a pin rises to the route: the expansion lands
    /// a wire or a strap on a pin by a via up from it, or on it on the
    /// route's own layer, and refuses a pin above its route's layer (its
    /// `run/nodes.rs`, and its `joins.rs`'s `strap_end`), which this relies on.
    /// Were the expansion to land a route on a pin above it, by a via down, the
    /// layers above the route would be maybe too, the route's layers would
    /// no longer settle a `width`'s checks ([`Checker::routed`]), and that
    /// change would have to add a check of a net's and its partner's widths
    /// on the placed pins' layers, which no later stage makes.
    fn pinned(&mut self, net: &str, layer: &str) {
        self.metal(net, layer);
        for below in self.between("m1", layer) {
            self.maybe.entry(net.to_string()).or_default().insert(below);
        }
    }

    /// Records that `via` joins `column` to what stands on `line`, on
    /// `from`, and that the column's net has metal on each layer between.
    fn land(&mut self, column: Id, line: Id, via: Id, from: &str) {
        let c = self.variant.column(column);
        for layer in self.between(from, &c.layer) {
            self.metal(&c.net, &layer);
        }
        self.landings
            .entry(column)
            .or_default()
            .push((line, via, from.to_string()));
    }

    /// Records those of `vias`, in an `among` with contacts or gate straps of
    /// `bands` on a run of `layer`, whose columns may stand on one of them
    /// ([`Index::on_contacts`]): a column that its `centred_on` places, and one
    /// on the run's own layer, as the expansion finds them.
    fn stands_on(&mut self, bands: Vec<Id>, layer: &str, vias: impl Iterator<Item = Id>) {
        if bands.is_empty() {
            return;
        }
        let transistors =
            (bands.iter()).all(|&band| matches!(self.variant.thing(band).def, Def::Row(_)));
        for via in vias {
            let column = self.variant.column(self.variant.via(via).column);
            if column.centred_on.is_some() || column.layer == layer {
                self.on_contacts.insert(via, transistors);
            }
        }
    }

    /// The layers that a via between `a` and `b` has metal on: the metals
    /// from the lower to the higher, both ends included; the two alone where
    /// either is no metal of the PDK's.
    pub(crate) fn between(&self, a: &str, b: &str) -> Vec<String> {
        let at = |l: &str| self.metals.iter().position(|m| m == l);
        match (at(a), at(b)) {
            (Some(x), Some(y)) => self.metals[x.min(y)..=x.max(y)].to_vec(),
            _ => {
                let mut both = vec![a.to_string(), b.to_string()];
                both.dedup();
                both
            }
        }
    }

    /// Whether the text shows that a list on `layers`, every layer where
    /// `None`, holds nothing between its neighbours `a` and `b`: the layers
    /// that each has metal on, bottom up, where none is of both. `None`
    /// where one may be, or where the two are vias of one column, which a
    /// `top_to_bottom` orders on it whatever its layers. Of a thing that
    /// stands on a cell's pin, whose metal the front end doesn't know, the
    /// expansion judges it, on the metal that it makes.
    pub(crate) fn empty_step(
        &self,
        across: bool,
        a: Id,
        b: Id,
        layers: Option<&[String]>,
    ) -> Option<(Vec<String>, Vec<String>)> {
        if let (Def::Via(x), Def::Via(y)) = (&self.variant.thing(a).def, &self.variant.thing(b).def)
            && x.column == y.column
            && !across
        {
            return None;
        }
        let (la, lb) = (self.most_layers(a)?, self.most_layers(b)?);
        let both = la
            .iter()
            .any(|l| lb.contains(l) && layers.is_none_or(|named| named.contains(l)));
        let bottom_up = |found: BTreeSet<String>| -> Vec<String> {
            let mut found: Vec<String> = found.into_iter().collect();
            found.sort_by_key(|l| self.metals.iter().position(|m| m == l));
            found
        };
        (!both).then(|| (bottom_up(la), bottom_up(lb)))
    }

    /// Every layer that the expansion may give `id`, a column, a track, a
    /// wire or a via, metal on: of a wire, its own, those of its columns' vias,
    /// and each below it where it takes contacts or gate straps; of a column among a transistor row's contacts,
    /// each from the lowest up, as it may rise from one of them. `None` where a
    /// cell's pin or a passive row's contact may add to them.
    fn most_layers(&self, id: Id) -> Option<BTreeSet<String>> {
        match &self.variant.thing(id).def {
            Def::Via(via) => {
                let landings = self.landings.get(&via.column);
                let landings = || landings.into_iter().flatten();
                let line = landings().find_map(|&(line, at, _)| (at == id).then_some(line))?;
                let here = landings()
                    .filter(|&&(at, landed, _)| landed == id || self.same_station_height(at, line));
                self.landed_layers(self.variant.column(via.column), here)
            }
            Def::Column(c) => {
                let mut layers: BTreeSet<String> = [c.layer.clone()].into();
                let landings = self.landings.get(&id).into_iter().flatten();
                layers.extend(self.landed_layers(c, landings)?);
                Some(layers)
            }
            Def::Wire(wire) => {
                let mut layers: BTreeSet<String> = [wire.layer.clone()].into();
                for join in wire.joins.iter().flat_map(Item::joins) {
                    match join {
                        // With what else the via joins, another wire of the
                        // track or a contact that the column rises from.
                        Join::Via(via) => layers.extend(self.most_layers(*via)?),
                        Join::Contacts(_) | Join::Gate(_) => {
                            layers.extend(self.between(self.metals.first()?, &wire.layer));
                        }
                        Join::End(..) => {}
                    }
                }
                Some(layers)
            }
            Def::Track(track) => {
                let mut layers = BTreeSet::new();
                for &wire in &track.wires {
                    layers.extend(self.most_layers(wire)?);
                }
                Some(layers)
            }
            _ => None,
        }
    }

    /// Every layer that `column` may have metal on at `landings`, of its own
    /// ([`Index::most_layers`]).
    fn landed_layers<'i>(
        &self,
        column: &Column,
        landings: impl Iterator<Item = &'i (Id, Id, String)>,
    ) -> Option<BTreeSet<String>> {
        let mut layers = BTreeSet::new();
        for (_, via, from) in landings {
            match self.on_contacts.get(via) {
                Some(true) => layers.extend(self.between(self.metals.first()?, &column.layer)),
                Some(false) => return None,
                None => {}
            }
            layers.extend(self.between(from, &column.layer));
        }
        Some(layers)
    }

    /// The line that a strap stands on, side by side: its first rail's, or
    /// the row of its first contacts or gate straps; `None` for a strap of
    /// columns alone.
    pub(crate) fn strap_line(&self, strap: &Strap) -> Option<Id> {
        let joins: Vec<&StrapJoin> = strap.joins.iter().flat_map(Item::joins).collect();
        joins
            .iter()
            .find_map(|j| match j {
                StrapJoin::Rail(Landing { rail, .. }) => Some(*rail),
                _ => None,
            })
            .or_else(|| {
                joins.iter().find_map(|j| match j {
                    StrapJoin::Contacts(c) => Some(c.of.band),
                    StrapJoin::Gate(g) => Some(g.of.band),
                    _ => None,
                })
            })
    }

    /// Whether a strap joins things one above the other: contacts and gate
    /// straps alone, of two bands or more.
    pub(crate) fn vertical(strap: &Strap) -> bool {
        let mut bands = BTreeSet::new();
        for join in strap.joins.iter().flat_map(Item::joins) {
            match join {
                StrapJoin::Contacts(c) => bands.insert(c.of.band),
                StrapJoin::Gate(g) => bands.insert(g.of.band),
                _ => return false,
            };
        }
        bands.len() > 1
    }

    /// The frame and place of a line.
    pub(crate) fn height(&self, line: Id) -> Option<(usize, usize)> {
        self.line.get(&line).copied()
    }

    /// Each wire of track `x` and wire of track `y` on one layer, of
    /// `layers` where it names them, and the layer: where the written order
    /// binds two tracks of a frame top to bottom, on each layer where both
    /// have metal (stick_format.md, "What the order binds").
    pub(crate) fn sharing(&self, x: Id, y: Id, layers: Option<&[String]>) -> Vec<(Id, Id, String)> {
        let theirs = &self.variant.track(y).wires;
        let mut found = Vec::new();
        for &w1 in &self.variant.track(x).wires {
            let l1 = &self.variant.wire(w1).layer;
            if !layers.is_none_or(|l| l.contains(l1)) {
                continue;
            }
            for &w2 in theirs {
                if self.variant.wire(w2).layer == *l1 {
                    found.push((w1, w2, l1.clone()));
                }
            }
        }
        found
    }

    /// Where the written order puts a wire of frame `frame` (`extent`): its
    /// columns, its contacts and gate straps within their bands' ends and on
    /// their side of the columns written around them, and the edges in its
    /// `to`.
    pub(super) fn wire_extent(&self, wire: &Wire, frame: usize) -> Extent {
        let edge = |edge: Edge, at: usize, kind: Kind| {
            wire.to.contains(&edge).then_some(Place {
                at: (frame, at),
                kind,
            })
        };
        self.extent_of(
            &wire.joins,
            &wire.sides,
            |_, join| match join {
                Join::Via(via) => Listed::Column(*via),
                Join::Contacts(c) => Listed::Set(c.of.band, c.range),
                Join::Gate(g) => Listed::Set(g.of.band, g.range),
                Join::End(..) => Listed::Nowhere,
            },
            (
                edge(Edge::Left, 0, Kind::LeftEdge),
                edge(Edge::Right, usize::MAX, Kind::RightEdge),
            ),
        )
    }

    /// The extent of a wire or a strap whose joins are held as `items` and
    /// `sides` say, each what `listed` says at its item's place among them, and
    /// which runs on to the edges `edges`, its left one and its right one: each
    /// set between its band's ends, and right of what is held left of it, left of
    /// what is held right of it.
    pub(super) fn extent_of<J>(
        &self,
        items: &[Item<J>],
        sides: &BTreeMap<Id, Sides>,
        listed: impl Fn(usize, &J) -> Listed,
        edges: (Option<Place>, Option<Place>),
    ) -> Extent {
        let column = |via: Id| self.column_place(self.variant.via(via).column);
        // What stands alone among the items, by its item: each of the others is
        // held on one side of it.
        let alone: Vec<(usize, Place)> = (items.iter().enumerate())
            .filter_map(|(i, item)| match item {
                Item::One(join) => match listed(i, join) {
                    Listed::Column(via) => Some((i, column(via)?)),
                    Listed::At(place) => Some((i, place)),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        // The columns held on a side of the set of `range`, of those that aren't.
        let held = |range: Span, side: fn(&Sides) -> &Vec<Span>| {
            (sides.iter())
                .filter(move |(_, s)| side(s).contains(&range))
                .filter_map(|(&via, _)| column(via))
        };
        let mut stops: Vec<Bounds> = Vec::new();
        let mut sets: Vec<Bounds> = Vec::new();
        let at = |place: Place| Bounds {
            lows: vec![place],
            highs: vec![place],
        };
        stops.extend(edges.0.map(at));
        for (i, item) in items.iter().enumerate() {
            for join in item.joins() {
                match listed(i, join) {
                    Listed::Column(via) => stops.extend(column(via).map(at)),
                    Listed::At(place) => stops.push(at(place)),
                    Listed::Within(l, r) => stops.push(Bounds {
                        lows: vec![l],
                        highs: vec![r],
                    }),
                    Listed::Set(band, range) => {
                        let Some((l, r)) = self.ends_places(band) else {
                            continue;
                        };
                        let before = alone.iter().filter(|(k, _)| *k < i).map(|(_, p)| *p);
                        let after = alone.iter().filter(|(k, _)| *k > i).map(|(_, p)| *p);
                        let set = Bounds {
                            lows: (std::iter::once(l).chain(edges.0).chain(before))
                                .chain(held(range, |s| &s.left_of))
                                .collect(),
                            highs: (std::iter::once(r).chain(after).chain(edges.1))
                                .chain(held(range, |s| &s.right_of))
                                .collect(),
                        };
                        sets.push(set.clone());
                        stops.push(set);
                    }
                    Listed::Nowhere => {}
                }
            }
        }
        stops.extend(edges.1.map(at));
        Extent { joins: stops, sets }
    }

    /// Where column `column` stands, as a place of the [`Order`].
    pub(crate) fn column_place(&self, column: Id) -> Option<Place> {
        self.column.get(&column).map(|&at| Place {
            at,
            kind: Kind::Column(column),
        })
    }

    /// Where `band`'s ends stand, as places of the [`Order`].
    pub(crate) fn ends_places(&self, band: Id) -> Option<(Place, Place)> {
        self.ends.get(&band).map(|&(l, r)| {
            (
                Place {
                    at: l,
                    kind: Kind::Left(band),
                },
                Place {
                    at: r,
                    kind: Kind::Right(band),
                },
            )
        })
    }

    /// Where the written order puts wire `id` ([`Index::wire_extent`]);
    /// `None` for a wire whose track stands in no frame's lines.
    pub(crate) fn extent(&self, id: Id) -> Option<Extent> {
        let wire = self.variant.wire(id);
        let &(frame, _) = self.line.get(&wire.track)?;
        Some(self.wire_extent(wire, frame))
    }

    /// Each wire of track `x` and wire of track `y` that pass each other on
    /// one layer, and the layer: the stretches that the two certainly run
    /// overlap, more than at one place ([`order::overlap`]). Where one of
    /// them has no certain stretch, whether they pass needs the placed rows.
    pub(crate) fn passing(&self, x: Id, y: Id) -> Vec<(Id, Id, String)> {
        let mut found = Vec::new();
        for (w1, w2, layer) in self.sharing(x, y, None) {
            if let (Some(a), Some(b)) = (self.extent(w1), self.extent(w2))
                && order::overlap(&self.order, &a, &b)
            {
                found.push((w1, w2, layer));
            }
        }
        found
    }

    /// The layer index of `layer` among the PDK's metals, bottom up.
    pub(crate) fn level(facts: &Facts, layer: &str) -> Option<usize> {
        facts.pdk.metals.iter().position(|m| m == layer)
    }
}

/// The pairs that the written order binds in `variant` ([`Bound`]), as the
/// checks of `left_to_right` and `top_to_bottom` judge them: of each frame, each two of
/// its columns whose metal overlaps in height on one layer, each two of its
/// tracks, a row's own among them, on each layer where both have wires, and
/// each column against each band whose height it reaches but those that its
/// `unordered` names, against which `columns` orders it on neither side.
pub(crate) fn bound(variant: &Variant, facts: &Facts) -> Vec<Bound> {
    let ix = Index::new(variant, facts);
    let mut found = Vec::new();
    for f in 0..variant.frames.len() {
        for (left, right, layers) in &ix.column_pairs {
            if ix.column[left].0 == f {
                found.push(Bound::Columns {
                    left: *left,
                    right: *right,
                    layers: layers.clone(),
                });
            }
        }
        let tracks: Vec<Id> = ix.lines[f]
            .iter()
            .copied()
            .filter(|&line| matches!(variant.thing(line).def, Def::Track(_)))
            .collect();
        for (i, &upper) in tracks.iter().enumerate() {
            for &lower in &tracks[i + 1..] {
                let wires = ix.sharing(upper, lower, None);
                if !wires.is_empty() {
                    found.push(Bound::Tracks {
                        upper,
                        lower,
                        wires,
                    });
                }
            }
        }
        for &(column, band, against) in &ix.end_pairs {
            if ix.column[&column].0 == f {
                found.push(Bound::End {
                    column,
                    band,
                    against,
                });
            }
        }
    }
    found
}
