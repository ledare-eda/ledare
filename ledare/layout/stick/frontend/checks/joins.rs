// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checks of what joins what: each wire's, rail's, column's and strap's
//! joins, their nets, the rows that they may name, and their order, which
//! agrees with `columns` ([`Checker::order`]).

use std::collections::BTreeSet;

use crate::document::Span;
use crate::order::Place;
use crate::variant::*;

use super::index::{Index, X};
use super::{Checker, all_straps};

/// Where a join stands left to right, as its order reads it.
#[derive(Clone, Copy, Debug)]
enum JoinAt {
    /// A column, at its place.
    Column(Place),
    /// Contacts or gate straps of a band, or a rail's end: within its ends.
    Band {
        band: Id,
        left: Place,
        right: Place,
        rail: bool,
    },
    /// Something whose place the order doesn't read: a `free_end`.
    Free,
}

impl<'a> Checker<'a> {
    /// The bands that a wire or a rail on `line` may name: a row's own track
    /// its row and the nearest row beyond it on its side; a track in `rows`,
    /// or a rail, the nearest band above and below, with only tracks between.
    fn nameable(&self, line: Id) -> BTreeSet<Id> {
        let mut found = BTreeSet::new();
        let Some((f, at)) = self.ix.height(line) else {
            return found;
        };
        let lines = &self.ix.lines[f];
        let nearest = |from: usize, up: bool| -> Option<Id> {
            let mut i = from as isize;
            loop {
                i += if up { -1 } else { 1 };
                let id = *lines.get(usize::try_from(i).ok()?)?;
                match &self.v.thing(id).def {
                    Def::Track(_) => continue,
                    Def::Row(_)
                    | Def::Resistors(_)
                    | Def::Capacitors(_)
                    | Def::CapacitorUnits(_)
                    | Def::Diodes(_)
                    | Def::Cells(_) => {
                        return Some(id);
                    }
                    _ => return None,
                }
            }
        };
        let row = match &self.v.thing(line).def {
            Def::Track(track) => track.row,
            _ => None,
        };
        match row {
            Some((row, side)) => {
                found.insert(row);
                let (_, row_at) = self.ix.line[&row];
                found.extend(nearest(row_at, side == Side::Up));
            }
            None => {
                found.extend(nearest(at, true));
                found.extend(nearest(at, false));
            }
        }
        found
    }

    /// Whether `net`'s terminals of `band` are a row of capacitor units'
    /// feet, the ends of its units' legs, its terminals b.
    fn feet(&self, band: Id, net: &str) -> bool {
        matches!(&self.v.thing(band).def, Def::CapacitorUnits(u) if u.feet_of(net))
    }

    /// Checks that a wire on `track` may take `net`'s feet of `band`, a row
    /// of capacitor units: a wire of a track in the channel on the row's
    /// legs' side, the nearest band beyond the track towards the row being
    /// the row, with only tracks between (stick_format.md, "Passive rows").
    /// It is the one wire of a passive row's own frame that takes the row's
    /// terminals: each foot leaves by a stub on the plates' metal to a via
    /// beyond the row's bound, on the track's side, which an order holds
    /// there, as a script's stub is held; so a track on the other side, a
    /// row's own, or one of another frame, which stands at the terminals'
    /// height or beyond the row's other side, is refused.
    fn feet_track(&mut self, track: Id, band: Id, net: &str, range: Span) {
        let Def::CapacitorUnits(units) = &self.v.thing(band).def else {
            return;
        };
        let down = units.legs == Side::Down;
        let in_rows = matches!(&self.v.thing(track).def, Def::Track(t) if t.row.is_none());
        let here = self.ix.height(track);
        let there = self.ix.height(band);
        let found = match (in_rows, here, there) {
            (true, Some((f, at)), Some((g, _))) if f == g => {
                let lines = &self.ix.lines[f];
                // The nearest band towards the row: above the track where
                // the legs leave down, below it where they leave up.
                let mut i = at as isize;
                loop {
                    i += if down { -1 } else { 1 };
                    let Some(&id) = usize::try_from(i).ok().and_then(|k| lines.get(k)) else {
                        break None;
                    };
                    if matches!(self.v.thing(id).def, Def::Track(_)) {
                        continue;
                    }
                    break Some(id);
                }
            }
            _ => None,
        };
        if found == Some(band) {
            return;
        }
        let (side, beyond) = if down {
            ("down", "below it")
        } else {
            ("up", "above it")
        };
        self.fail(
            range,
            format!(
                "{} takes {}'s feet of {net:?}, but stands {}: a row of capacitor units' feet are \
                 taken by a wire of a track in `rows` in the channel on the row's legs' side, \
                 its legs leaving {side}, so {beyond} with only tracks between, where each foot's \
                 stub reaches a via beyond the row's bound",
                self.name(track),
                self.name(band),
                match (in_rows, here, there) {
                    (_, Some((f, _)), Some((g, _))) if f != g => "in another frame",
                    (false, ..) => "over a row as a row's own track",
                    (true, Some((_, at)), Some((_, row))) if (at < row) == down => {
                        "on the row's other side"
                    }
                    _ => "beyond another band, not in the row's channel",
                }
            ),
        );
    }

    /// Refuses `what`, which takes `net`'s feet of `band`, a row of
    /// capacitor units, by other than a wire of a track in its channel: a
    /// strap stands at its terminals' height, within the row's bound, a
    /// rail joins on m1, and a column `centred_on` them rises from a via on one,
    /// each where the plates' space keeps metal off (stick_format.md,
    /// "Passive rows").
    fn feet_elsewhere(&mut self, band: Id, net: &str, what: &str, range: Span) {
        self.fail(
            range,
            format!(
                "{what} takes {}'s feet of {net:?}, which a wire of a track in the channel on the \
                 row's legs' side alone takes: a foot leaves by a stub on the plates' metal to a \
                 via beyond the row's bound, which the channel's track holds, where a strap \
                 stands at its terminals' height, within the bound, and a via on a foot within \
                 the plate's space of its own plate",
                self.name(band)
            ),
        );
    }

    /// Checks that a wire or a rail on `line` may name `band`'s contacts or
    /// gate straps: a row that `nameable` gives, or a passive row of a
    /// neighbouring frame, for a wire. A row of cells is named as a row of
    /// transistors is, its own tracks lying over it, by a wire alone: a
    /// rail's joins are the rows' contacts on m1, which a cell's pins
    /// needn't be.
    fn names_row(&mut self, line: Id, band: Id, wire: bool, range: Span) {
        if !wire && matches!(self.v.thing(band).def, Def::Cells(_)) {
            self.fail(
                range,
                format!(
                    "{} names {}, a row of cells: a rail joins a row of transistors' contacts \
                     on m1, and a cell's pins are joined by a wire on a track or by a strap",
                    self.name(line),
                    self.name(band)
                ),
            );
            return;
        }
        let here = self.ix.height(line).map(|(f, _)| f);
        let there = self.ix.height(band).map(|(f, _)| f);
        let passive = matches!(
            self.v.thing(band).def,
            Def::Resistors(_) | Def::Capacitors(_) | Def::CapacitorUnits(_) | Def::Diodes(_)
        );
        // A passive row has no tracks of its own: straps join its terminals
        // in its frame, and a wire lists them only from a neighbouring frame
        // (stick_format.md, "Passive rows").
        if passive {
            if let (Some(a), Some(b)) = (here, there)
                && a.abs_diff(b) == 1
            {
                return;
            }
            self.fail(
                range,
                format!(
                    "{} names {}, a passive row of {}: straps join a passive row's terminals, \
                     and a wire lists them only from a neighbouring frame",
                    self.name(line),
                    self.name(band),
                    if here == there {
                        "its own frame"
                    } else {
                        "a frame that isn't its neighbour"
                    }
                ),
            );
            return;
        }
        if self.nameable(line).contains(&band) {
            return;
        }
        let what = if wire {
            "a wire on it may name its row, the nearest row beyond it on its side, or for a \
             track in `rows` the nearest row above or below it, with only tracks between, and \
             a passive row of a neighbouring frame"
        } else {
            "a rail's contacts and gate straps are of the nearest row above or below it, with \
             only tracks between"
        };
        self.fail(
            range,
            format!(
                "{} names {}, which {} can't: {what}",
                self.name(line),
                self.name(band),
                self.name(line)
            ),
        );
    }

    /// Where `band`'s ends stand, as a place of contacts or a rail's end.
    fn band_place(&self, band: Id, rail: bool) -> JoinAt {
        match self.ix.ends_places(band) {
            Some((left, right)) => JoinAt::Band {
                band,
                left,
                right,
                rail,
            },
            None => JoinAt::Free,
        }
    }

    /// Checks that the order of joins that a text states, items of one join or
    /// an `among`'s, each with where it stands and its range, agrees with
    /// `columns`: the items' columns in their order, those of one `among` in
    /// any; a column after a band's contacts
    /// right of its left end, before them left of its right end, among them
    /// within their ends; a rail's end beyond the columns before and after
    /// it. A column against a band that it is unordered against is judged
    /// by the bound relations alone ([`Order`]), and refused only where
    /// every placement that they allow breaks the join's order.
    fn order(&mut self, what: &str, items: &[Vec<(JoinAt, Span)>]) {
        // The last of the columns of the items before.
        let mut before: Option<X> = None;
        for (i, item) in items.iter().enumerate() {
            let columns = item.iter().filter_map(|&(place, range)| match place {
                JoinAt::Column(x) => Some((x.at, range)),
                _ => None,
            });
            for (at, range) in columns.clone() {
                if before.is_some_and(|before| before >= at) {
                    self.fail(
                        range,
                        format!(
                            "this column stands before, or is, the one written before it in \
                             {what}, where they are written in the order of `columns`"
                        ),
                    );
                }
            }
            before = columns.map(|(at, _)| at).chain(before).max();
            // Within an `among`: each column among the contacts and gate
            // straps, all their bands' taken together, which fails only
            // where it stands at or left of every band's left end, or at or
            // right of every band's right end.
            let bands: Vec<(Id, Place, Place)> = item
                .iter()
                .filter_map(|&(place, _)| match place {
                    JoinAt::Band {
                        band, left, right, ..
                    } => Some((band, left, right)),
                    _ => None,
                })
                .collect();
            if !bands.is_empty() {
                let o = &self.ix.order;
                for &(place, range) in item {
                    let JoinAt::Column(x) = place else {
                        continue;
                    };
                    let left_of_all = bands.iter().all(|&(_, l, _)| o.not_after(x, l));
                    let right_of_all = bands.iter().all(|&(_, _, r)| o.not_after(r, x));
                    if left_of_all || right_of_all {
                        let names: Vec<String> = bands.iter().map(|b| self.name(b.0)).collect();
                        self.fail(
                            range,
                            format!(
                                "this column is in an `among` with contacts or gate straps of {}, \
                                 but `columns` doesn't stand it within their ends",
                                names.join(" and ")
                            ),
                        );
                    }
                }
            }
            for later in &items[i + 1..] {
                for &(a, _) in item {
                    for &(b, range) in later {
                        self.before(what, a, b, range);
                    }
                }
            }
        }
    }

    /// Checks that `b`, written after `a`, may stand right of it, refused
    /// where the order puts it at or left of where it must stand right of
    /// ([`Order::not_after`]).
    fn before(&mut self, what: &str, a: JoinAt, b: JoinAt, range: Span) {
        let o = &self.ix.order;
        let problem = match (a, b) {
            (JoinAt::Column(_), JoinAt::Column(_)) | (JoinAt::Free, _) | (_, JoinAt::Free) => None,
            (JoinAt::Column(x), JoinAt::Band { band, left, right, rail }) => {
                let fails = if rail { o.not_after(left, x) } else { o.not_after(right, x) };
                fails.then(|| {
                    if rail {
                        format!("a column written before {} stands right of its left end", self.name(band))
                    } else {
                        format!(
                            "a column written before {}'s contacts or gate straps stands right of its right end",
                            self.name(band)
                        )
                    }
                })
            }
            (JoinAt::Band { band, left, right, rail }, JoinAt::Column(x)) => {
                let fails = if rail { o.not_after(x, right) } else { o.not_after(x, left) };
                fails.then(|| {
                    if rail {
                        format!(
                            "this column, written after {}, stands left of its right end",
                            self.name(band)
                        )
                    } else {
                        format!(
                            "this column, written after {}'s contacts or gate straps, stands left \
                             of its left end",
                            self.name(band)
                        )
                    }
                })
            }
            (
                JoinAt::Band { band: x, right: xr, rail: true, .. },
                JoinAt::Band { band: y, left: yl, rail: true, .. },
            ) => o.not_after(yl, xr).then(|| {
                format!(
                    "{} is written after {}, but its left end doesn't stand right of {}'s right end",
                    self.name(y),
                    self.name(x),
                    self.name(x)
                )
            }),
            _ => None,
        };
        if let Some(problem) = problem {
            self.fail(range, format!("{problem}, against the order of {what}"));
        }
    }

    /// Checks that contacts and gate straps that stand next to each other in an
    /// `in_order` are in the canonical order: the wire's frame's first, the
    /// upper row first, `contacts` before `gate`.
    fn canonical(&mut self, frame: Option<usize>, runs: &[Vec<(Of, bool, Span)>]) {
        for run in runs {
            let key = |of: Of, gate: bool| {
                let (f, at) = self.ix.height(of.band).unwrap_or((usize::MAX, 0));
                (Some(f) != frame, f, at, gate)
            };
            for pair in run.windows(2) {
                let (a, ag, _) = pair[0];
                let (b, bg, range) = pair[1];
                if key(a, ag) > key(b, bg) {
                    self.fail(
                        range,
                        "contacts and gate straps next to each other in an `in_order` are \
                         written this frame's before another frame's, the upper row first, \
                         `contacts` before `gate`",
                    );
                }
            }
        }
    }

    pub(super) fn wire(&mut self, id: Id, wire: &Wire) {
        let what = format!("{}'s joins", self.name(id));
        let mut valid_contacts: Vec<&Contacts> = Vec::new();
        for join in wire.joins.iter().flat_map(Item::joins) {
            match join {
                Join::Via(via) => {
                    let column = self.v.via(*via).column;
                    self.same_net(&wire.net, column, self.v.thing(*via).range, "a wire");
                }
                Join::Contacts(c) => {
                    if self.set(c.of, &c.net, false, c.pins.as_ref(), c.range) {
                        valid_contacts.push(c);
                    }
                    if self.feet(c.of.band, &c.net) {
                        self.feet_track(wire.track, c.of.band, &c.net, c.range);
                    } else {
                        self.names_row(wire.track, c.of.band, true, c.range);
                    }
                }
                Join::Gate(g) => {
                    self.set(g.of, &g.net, true, None, g.range);
                    if self.feet(g.of.band, &g.net) {
                        self.feet_track(wire.track, g.of.band, &g.net, g.range);
                    } else {
                        self.names_row(wire.track, g.of.band, true, g.range);
                    }
                }
                Join::End(side, range) => {
                    let (edge, word) = match side {
                        Half::Left => (Edge::Left, "left"),
                        Half::Right => (Edge::Right, "right"),
                    };
                    if wire.to.contains(&edge) {
                        self.fail(
                            *range,
                            format!(
                                "the wire runs on to the cell's {word} edge by its `to`, so its \
                                 {word} end isn't free: write the one or the other"
                            ),
                        );
                    }
                }
            }
        }
        let place = |c: &Checker, join: &Join| match join {
            Join::Via(via) => c.column_at(*via),
            Join::Contacts(s) => (c.band_place(s.of.band, false), s.range),
            Join::Gate(s) => (c.band_place(s.of.band, false), s.range),
            Join::End(_, range) => (JoinAt::Free, *range),
        };
        let set = |join: &Join| match join {
            Join::Contacts(c) => Some((c.of, false, c.range)),
            Join::Gate(g) => Some((g.of, true, g.range)),
            _ => None,
        };
        self.stated(&what, &wire.stated, place);
        self.once(&what, &wire.joins, |join| match join {
            Join::Via(via) => Some(*via),
            _ => None,
        });
        // Sets that stand next to each other in an `in_order` say nothing of
        // each other, so they are written in the order in which the reader puts
        // a plain list's and an `among`'s.
        let mut runs: Vec<Vec<(Of, bool, Span)>> = Vec::new();
        for list in &wire.stated {
            runs.push(Vec::new());
            for (joins, &among) in list.items.iter().zip(&list.among) {
                match joins.iter().map(set).collect::<Option<Vec<_>>>() {
                    Some(sets) if !among => runs.last_mut().expect("a run").extend(sets),
                    _ => runs.push(Vec::new()),
                }
            }
        }
        let frame = self.ix.height(wire.track).map(|(f, _)| f);
        self.canonical(frame, &runs);
        self.covered(wire, &valid_contacts);
    }

    /// Where the column of `via` stands, and the join's place in the text.
    fn column_at(&self, via: Id) -> (JoinAt, Span) {
        let at = match self.ix.column_place(self.v.via(via).column) {
            Some(x) => JoinAt::Column(x),
            None => JoinAt::Free,
        };
        (at, self.v.thing(via).range)
    }

    /// Checks what `stated`, of `what`'s joins, says: that each list holds
    /// contacts or gate straps and a column, and says something of them, and that
    /// it agrees with `columns` ([`Checker::order`]), each join standing where
    /// `place` says.
    fn stated<J>(
        &mut self,
        what: &str,
        stated: &[Stated<J>],
        place: impl Fn(&Checker, &J) -> (JoinAt, Span),
    ) {
        for list in stated {
            let items: Vec<Vec<(JoinAt, Span)>> = (list.items.iter())
                .map(|joins| joins.iter().map(|join| place(self, join)).collect())
                .collect();
            let holds = |joins: &[(JoinAt, Span)]| {
                let column = joins.iter().any(|(at, _)| matches!(at, JoinAt::Column(_)));
                column
                    && joins
                        .iter()
                        .any(|(at, _)| matches!(at, JoinAt::Band { .. }))
            };
            let mut among = items.iter().zip(&list.among).filter(|(_, among)| **among);
            if among.any(|(joins, _)| !holds(joins)) {
                self.fail(
                    list.range,
                    "an `among` holds contacts or gate straps, and a column that stands among \
                     them",
                );
            } else if !holds(&items.concat()) {
                self.fail(
                    list.range,
                    "an `in_order` holds contacts or gate straps, and a column on a side of them",
                );
            }
            self.order(what, &items);
        }
    }

    /// Checks that `items`, `what`'s joins, list no column twice, each column
    /// that a join is by its via.
    fn once<J>(&mut self, what: &str, items: &[Item<J>], column: impl Fn(&J) -> Option<Id>) {
        let mut seen: BTreeSet<Id> = BTreeSet::new();
        let mut vias: Vec<Id> = items
            .iter()
            .flat_map(Item::joins)
            .filter_map(column)
            .collect();
        vias.sort_by_key(|&via| self.v.thing(via).range.start);
        for via in vias {
            let column = self.v.via(via).column;
            if !seen.insert(column) {
                let message = format!("{what} list {} twice", self.name(column));
                self.fail(self.v.thing(via).range, message);
            }
        }
    }

    pub(super) fn rail(&mut self, id: Id, rail: &Rail) {
        let mut seen_column = false;
        for join in &rail.joins {
            match join {
                RailJoin::Via(via) => {
                    let column = self.v.via(*via).column;
                    let range = self.v.thing(*via).range;
                    self.same_net(&rail.net, column, range, "a rail");
                    seen_column = true;
                }
                RailJoin::Contacts(c) => {
                    if seen_column {
                        self.fail(
                            c.range,
                            "a rail's `contacts` and `gate` are written first, then its columns",
                        );
                    }
                    self.set(c.of, &c.net, false, None, c.range);
                    if self.feet(c.of.band, &c.net) {
                        self.feet_elsewhere(c.of.band, &c.net, "a rail", c.range);
                    } else {
                        self.names_row(id, c.of.band, false, c.range);
                    }
                }
                RailJoin::Gate(g) => {
                    if seen_column {
                        self.fail(
                            g.range,
                            "a rail's `contacts` and `gate` are written first, then its columns",
                        );
                    }
                    self.set(g.of, &g.net, true, None, g.range);
                    self.names_row(id, g.of.band, false, g.range);
                }
            }
        }
        let mut last: Option<X> = None;
        for join in &rail.joins {
            if let RailJoin::Via(via) = join
                && let Some(&x) = self.ix.column.get(&self.v.via(*via).column)
            {
                if last.is_some_and(|l| l >= x) {
                    self.fail(
                        self.v.thing(*via).range,
                        "a rail's columns are written in the order of `columns`",
                    );
                }
                last = Some(x);
            }
        }
    }

    pub(super) fn column(&mut self, id: Id, column: &Column) {
        if let Some(over) = &column.centred_on {
            self.contact_set(over);
            if self.feet(over.of.band, &over.net) {
                self.feet_elsewhere(
                    over.of.band,
                    &over.net,
                    "a column's `centred_on`",
                    over.range,
                );
            }
            if over.net != column.net {
                self.fail(
                    over.range,
                    format!(
                        "{} is on {:?}, and stands over contacts of {:?}: `centred_on` names the \
                         column's own net's contacts",
                        self.name(id),
                        column.net,
                        over.net
                    ),
                );
            }
        }
        if let Some(width) = column.width {
            let range = self.v.thing(id).range;
            let least = self.facts.pdk.min_widths.get(&column.layer).copied();
            if width <= 0 {
                self.fail(
                    range,
                    format!(
                        "{} is {width} nm wide: a column's width is more than 0 nm",
                        self.name(id)
                    ),
                );
            } else if let Some(least) = least.filter(|&least| width < least) {
                self.fail(
                    range,
                    format!(
                        "{} is {width} nm wide, under {}'s least width, {least} nm",
                        self.name(id),
                        column.layer
                    ),
                );
            }
            // As the lowering refuses a `width` statement's (widths.rs): a
            // wire centred on its points is a whole even number of grid
            // steps wide, and the drawing would round any other width out,
            // past the room that the lowering keeps for it.
            // In i128, as twice the grid may pass 64 bits.
            let grid = self.facts.pdk.grid;
            let twice = 2 * i128::from(grid);
            if width > 0 && grid > 0 && i128::from(width) % twice != 0 {
                self.fail(
                    range,
                    format!(
                        "{} is {width} nm wide: a column's width is a multiple of {twice} nm, \
                         twice the PDK's {grid} nm grid, as a column centred on its points is drawn",
                        self.name(id)
                    ),
                );
            }
        }
        self.unordered(id, column);
    }

    /// Checks a column's `unordered` (stick_format.md, "Row ends"): each
    /// band is one that `columns` orders it against, as it reaches the band's
    /// height or a wire lists it plainly with the band's contacts or gate
    /// straps, as against any other there is nothing to free, and no rail that
    /// the column joins, one that lists it or that a strap joins to it, as its
    /// side of that rail's end is how the two join, by a landing within the
    /// rail's ends or by the rail's metal taken on beyond one. `resolve`
    /// refuses a band of another frame.
    fn unordered(&mut self, id: Id, column: &Column) {
        let range = self.v.thing(id).range;
        for &band in &column.unordered {
            if !self.ix.reaches_line(id, band) && !self.listed_with(id, band) {
                self.fail(
                    range,
                    format!(
                        "{} is unordered against {}, whose height it doesn't reach and whose \
                         contacts no wire lists plainly with it, which says nothing: `columns` \
                         orders a column only against the bands that it passes or stands among, \
                         and those whose contacts a wire lists plainly with it",
                        self.name(id),
                        self.name(band)
                    ),
                );
                continue;
            }
            let Def::Rail(rail) = &self.v.thing(band).def else {
                continue;
            };
            let via_of = |join: &StrapJoin| matches!(join, StrapJoin::Via(via) if self.v.via(*via).column == id);
            let lists = rail
                .joins
                .iter()
                .any(|j| matches!(j, RailJoin::Via(via) if self.v.via(*via).column == id));
            let strapped = all_straps(self.v).any(|strap| {
                let joins = || strap.joins.iter().flat_map(Item::joins);
                joins().any(|j| matches!(j, StrapJoin::Rail(Landing { rail, .. }) if *rail == band))
                    && joins().any(via_of)
            });
            if lists || strapped {
                self.fail(
                    range,
                    format!(
                        "{} is unordered against {}, a rail that it joins: its side of the rail's \
                         end is how the two join, by a landing within its ends or by its metal \
                         taken on beyond one, which `columns` says",
                        self.name(id),
                        self.name(band)
                    ),
                );
            }
        }
    }

    /// Whether a wire lists `column` plainly, with contacts or gate straps of
    /// `band`, so that `columns` gives its side of them. A column that a strap
    /// lists with them reaches the band.
    fn listed_with(&self, column: Id, band: Id) -> bool {
        let lists = |j: &Join| matches!(j, Join::Via(v) if self.v.via(*v).column == column);
        let takes = |j: &Join| match j {
            Join::Contacts(c) => c.of.band == band,
            Join::Gate(g) => g.of.band == band,
            _ => false,
        };
        self.v.things.iter().any(|thing| {
            let Def::Wire(wire) = &thing.def else {
                return false;
            };
            let joins = || wire.joins.iter().flat_map(Item::joins);
            let mut stated = wire.stated.iter().flat_map(|s| s.items.iter().flatten());
            joins().any(takes) && joins().any(lists) && !stated.any(lists)
        })
    }

    /// Checks a strap's `width`, as a column's is, on no diode, whose m1
    /// stands on its contacts' and gate straps' windows: more than 0 nm, no less
    /// than the least width of the layer that its pieces stand on, a
    /// multiple of twice the PDK's grid, and the width of a `width`
    /// statement that sizes its net on that layer where one does, as the
    /// lowering holds a segment's own width to its net's (widths.rs).
    fn strap_width(&mut self, strap: &Strap) {
        let Some(width) = strap.width else { return };
        if strap.is_diode() {
            self.fail(
                strap.range,
                format!(
                    "this strap is a diode, {width} nm wide: its pieces are m1 on its row's \
                     contacts and gate straps, which hold no metal wider than their windows, so a \
                     diode takes no width"
                ),
            );
            return;
        }
        let layer = strap.pieces_layer().to_string();
        let least = self.facts.pdk.min_widths.get(&layer).copied();
        let grid = self.facts.pdk.grid;
        let twice = 2 * i128::from(grid);
        if width <= 0 {
            self.fail(
                strap.range,
                format!("this strap is {width} nm wide: a strap's width is more than 0 nm"),
            );
            return;
        }
        if let Some(least) = least.filter(|&least| width < least) {
            self.fail(
                strap.range,
                format!(
                    "this strap is {width} nm wide, under {layer}'s least width, {least} nm, on \
                     which its pieces stand"
                ),
            );
        }
        if grid > 0 && i128::from(width) % twice != 0 {
            self.fail(
                strap.range,
                format!(
                    "this strap is {width} nm wide: a strap's width is a multiple of {twice} nm, \
                     twice the PDK's {grid} nm grid, as a wire centred on its points is drawn"
                ),
            );
        }
        // A `width` statement sizes the metals from m2 up.
        let routed = self.facts.pdk.metals.iter().skip(1).any(|m| *m == layer);
        let stated = self
            .v
            .statements
            .iter()
            .find_map(|statement| match &statement.kind {
                StatementKind::Width {
                    nets,
                    value,
                    layers,
                } if routed
                    && nets.contains(&strap.net)
                    && layers.as_ref().is_none_or(|l| l.contains(&layer)) =>
                {
                    Some(*value)
                }
                _ => None,
            });
        if let Some(stated) = stated.filter(|&stated| stated != width) {
            self.fail(
                strap.range,
                format!(
                    "this strap is {width} nm wide, where a `min_width` statement sizes {:?}'s \
                     every wire on {layer} {stated} nm wide: a net's wires on a layer that a \
                     `min_width` sizes are one width, so leave the strap's `min_width` out, or \
                     the net's on {layer}",
                    strap.net
                ),
            );
        }
    }

    pub(super) fn strap(&mut self, strap: &Strap) {
        self.strap_width(strap);
        let what = "the strap's joins";
        let mut valid_contacts: Vec<&Contacts> = Vec::new();
        for join in strap.joins.iter().flat_map(Item::joins) {
            match join {
                StrapJoin::Rail(Landing { rail, .. }) => {
                    let net = self.v.rail(*rail).net.clone();
                    if net != strap.net {
                        self.fail(
                            strap.range,
                            format!(
                                "the strap on {:?} names {}, a rail on {net:?}: a strap's joins \
                                 are of its own net",
                                strap.net,
                                self.name(*rail)
                            ),
                        );
                    }
                }
                StrapJoin::Via(via) => {
                    let column = self.v.via(*via).column;
                    self.same_net(&strap.net, column, self.v.thing(*via).range, "a strap");
                }
                StrapJoin::Contacts(c) => {
                    if self.set(c.of, &c.net, false, c.pins.as_ref(), c.range) {
                        valid_contacts.push(c);
                    }
                    if self.feet(c.of.band, &c.net) {
                        self.feet_elsewhere(c.of.band, &c.net, "a strap", c.range);
                    }
                }
                StrapJoin::Gate(g) => {
                    self.set(g.of, &g.net, true, None, g.range);
                }
            }
        }
        self.disjoint_pins(&valid_contacts, "this strap");
        self.stated(what, &strap.stated, |c, join| match join {
            StrapJoin::Rail(Landing { rail, range, .. }) => (c.band_place(*rail, true), *range),
            StrapJoin::Via(via) => c.column_at(*via),
            StrapJoin::Contacts(s) => (c.band_place(s.of.band, false), s.range),
            StrapJoin::Gate(s) => (c.band_place(s.of.band, false), s.range),
        });
        if Index::vertical(strap) {
            // Upper first, `contacts` before `gate` within one row.
            let mut last: Option<((usize, usize), bool)> = None;
            for join in strap.joins.iter().flat_map(Item::joins) {
                let (of, gate, range) = match join {
                    StrapJoin::Contacts(c) => (c.of, false, c.range),
                    StrapJoin::Gate(g) => (g.of, true, g.range),
                    _ => continue,
                };
                let key = (self.ix.height(of.band).unwrap_or_default(), gate);
                if last.is_some_and(|l| l > key) {
                    self.fail(
                        range,
                        "a strap between things one above the other is written upper first, and \
                         `contacts` before `gate` within one row",
                    );
                }
                last = Some(key);
            }
            return;
        }
        self.once(what, &strap.joins, |join| match join {
            StrapJoin::Via(via) => Some(*via),
            _ => None,
        });
        for join in strap.stated.iter().flat_map(|s| s.items.iter().flatten()) {
            if let StrapJoin::Rail(Landing { range, .. }) = join {
                self.fail(
                    *range,
                    "a rail inside an `among` or an `in_order`: the strap lands on its end, so it \
                     is written first or last among the strap's own joins",
                );
            }
        }
        // A rail stands at the strap's end where it is written, so that the
        // columns stand beyond it.
        let mut ends: Vec<Vec<(JoinAt, Span)>> = vec![Vec::new()];
        for join in strap.joins.iter().flat_map(Item::joins) {
            match join {
                StrapJoin::Rail(Landing { rail, .. }) => {
                    ends.push(vec![(self.band_place(*rail, true), strap.range)]);
                    ends.push(Vec::new());
                }
                StrapJoin::Via(via) => {
                    let at = self.column_at(*via);
                    ends.last_mut().expect("a list").push(at);
                }
                StrapJoin::Contacts(_) | StrapJoin::Gate(_) => {}
            }
        }
        ends.retain(|joins| !joins.is_empty());
        self.order(what, &ends);
    }

    fn same_net(&mut self, net: &str, column: Id, range: Span, what: &str) {
        let theirs = &self.v.column(column).net;
        if theirs != net {
            self.fail(
                range,
                format!(
                    "{} is on {theirs:?}, where {what} on {net:?} lists only columns of its own net",
                    self.name(column)
                ),
            );
        }
    }

    /// Whether `other` is joined to `id`: a column listed by a wire or a
    /// rail, a track one of whose wires lists a column, a rail that lists
    /// it or a strap that joins both.
    pub(super) fn joined(&self, id: Id, other: Id) -> bool {
        let (column, line) = match (&self.v.thing(id).def, &self.v.thing(other).def) {
            (Def::Column(_), _) => (id, other),
            (_, Def::Column(_)) => (other, id),
            _ => return false,
        };
        let landed = self
            .ix
            .landings
            .get(&column)
            .is_some_and(|l| l.iter().any(|(at, ..)| *at == line));
        if landed {
            return true;
        }
        match &self.v.thing(id).def {
            Def::Wire(wire) => wire
                .joins
                .iter()
                .flat_map(Item::joins)
                .any(|j| matches!(j, Join::Via(v) if self.v.via(*v).column == column)),
            _ => false,
        }
    }

    /// Checks `continues = True` on `contacts(...)` joins across wires and straps:
    /// refuses cut options (`cuts = ...`), non-cell rows, and `inner`/`outer` parts.
    pub(super) fn continues_joins(&mut self) {
        let mut errors: Vec<(Span, &'static str)> = Vec::new();
        let mut check_contacts = |c: &Contacts| {
            if !c.continues {
                return;
            }
            if c.cuts.is_some() {
                errors.push((
                    c.range,
                    "`contacts(..., continues = True)` cannot specify `cuts`: a continuation \
                     extends the offered strip directly on its own layer without a via",
                ));
            }
            if !self.ix.cells(c.of) {
                errors.push((
                    c.range,
                    "`contacts(..., continues = True)` applies only to contacts on a `cells(...)` \
                     row",
                ));
            }
            if !c.parts.is_empty() {
                errors.push((
                    c.range,
                    "`contacts(..., continues = True)` cannot be wrapped in `inner`/`outer`",
                ));
            }
        };
        for thing in &self.v.things {
            if let Def::Wire(wire) = &thing.def {
                for join in wire.joins.iter().flat_map(Item::joins) {
                    if let Join::Contacts(c) = join {
                        check_contacts(c);
                    }
                }
            }
        }
        for strap in all_straps(self.v) {
            for join in strap.joins.iter().flat_map(Item::joins) {
                if let StrapJoin::Contacts(c) = join {
                    check_contacts(c);
                }
            }
        }
        for (range, msg) in errors {
            self.fail(range, msg);
        }
    }
}
